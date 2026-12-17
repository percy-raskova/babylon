//! Where the national game's equipment advances come from (PER-417): an account of each close's machine orders.
//!
//! A buyer advances half an order's price when it orders (PER-379), so the advances outstanding at a register
//! are half the price of the machines on order and not yet delivered. This account reads, for the opening and
//! each close, the orders behind that figure by the period they were placed in, what each close's purchase
//! decisions asked for and what bound them, what wore out, what the makers sent and what they paid back. It
//! asserts only that the advances it reads are the ones the balance sheets count.
//!
//! `cargo test -p babylon-persistence --test national_equipment_orders -- --ignored --nocapture`
//! (`EQUIPMENT_ORDER_PERIODS` sets the closes; three by default.)
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    equipment_advance_order_id, equipment_purchase_order_id, AccountClaimKind, AdjustmentReceipt,
    CircuitAccounting, MaterialCatalog, MaterialCircuitState, OrderId, OutboundOrderId,
};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_tick::material_world::{self, MaterialTickReceipts};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeMap;
use uuid::Uuid;

/// Micro-dollars in a billion dollars.
const BILLION: f64 = 1e15;

fn billions(micros: i128) -> String {
    #[allow(
        clippy::cast_precision_loss,
        reason = "a printed figure to two decimals of a billion"
    )]
    let value = micros as f64 / BILLION;
    format!("${value:.2}B")
}

/// The period each equipment order was placed in, for the periods up to `last`.
fn placed_in(catalog: &MaterialCatalog, last: u64) -> BTreeMap<OrderId, u64> {
    let mut periods = BTreeMap::new();
    if let Some(content) = catalog.equipment_content() {
        for policy in &content.investment_policies {
            for period in 0..=last {
                periods.insert(
                    equipment_purchase_order_id(period, policy.process_id),
                    period,
                );
            }
        }
    }
    periods
}

#[derive(Default)]
struct Placed {
    orders: usize,
    units: u64,
    in_transit: u64,
    money: i128,
}

/// The advances outstanding at a register, by the period their orders were placed in; returns their sum.
fn outstanding(label: &str, catalog: &MaterialCatalog, state: &MaterialCircuitState) -> i128 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the game keeps monetary books");
    };
    let periods = placed_in(catalog, state.period);
    let mut by_period = BTreeMap::<u64, Placed>::new();
    for order in &state.orders {
        let Ok(record) =
            economy
                .book
                .purchase(OutboundOrderId::Delivery(equipment_advance_order_id(
                    order.order_id,
                )))
        else {
            continue;
        };
        let period = periods
            .get(&order.order_id)
            .copied()
            .expect("an advance belongs to an equipment order");
        let units = order
            .ordered
            .saturating_sub(order.delivered)
            .saturating_sub(order.lost);
        let row = by_period.entry(period).or_default();
        row.orders += 1;
        row.units += units;
        row.in_transit += order.shipped.saturating_sub(order.delivered);
        row.money += record.unit_price.micro_units() * i128::from(units);
    }
    let total: i128 = by_period.values().map(|row| row.money).sum();
    println!(
        "{label} (period {}): advances outstanding {}",
        state.period,
        billions(total)
    );
    for (period, row) in &by_period {
        println!(
            "  placed in period {period}: {} orders, {} machines not delivered ({} on the way), {}",
            row.orders,
            row.units,
            row.in_transit,
            billions(row.money)
        );
    }
    total
}

/// What one close's purchase decisions asked for and what bound them, and what wore out, was sent and paid back.
fn close(period: u64, opening: &MaterialCircuitState, receipts: &MaterialTickReceipts) {
    let (mut replacement, mut expansion, mut admitted, mut value) = (0_u64, 0_u64, 0_u64, 0_i128);
    let mut bound = BTreeMap::<&str, (usize, u64, u64)>::new();
    for row in &receipts.investment {
        replacement += row.replacement_requested_units;
        expansion += row.expansion_requested_units;
        admitted += row.admitted_units;
        value += i128::from(row.admitted_units) * row.unit_price.micro_units();
        let asked = row.replacement_requested_units + row.expansion_requested_units;
        if asked == 0 {
            continue;
        }
        let price = row.unit_price.micro_units();
        let paid_for = if price > 0 {
            u64::try_from((row.free_cash.micro_units() / price).max(0)).unwrap_or(u64::MAX)
        } else {
            0
        };
        let limit = if row.admitted_units >= asked {
            "bought in full"
        } else if row.admitted_units == paid_for {
            "cut by the buyer's free cash"
        } else {
            "held back by the owners' budget"
        };
        let entry = bound.entry(limit).or_default();
        entry.0 += 1;
        entry.1 += asked;
        entry.2 += row.admitted_units;
    }
    println!(
        "close of period {period}: asked {replacement} machines to replace and {expansion} to expand; ordered {admitted}, worth {} (advance {})",
        billions(value),
        billions(value / 2)
    );
    for (limit, (decisions, asked, ordered)) in &bound {
        println!("  {limit}: {decisions} processes asked {asked}, ordered {ordered}");
    }
    let cohorts: BTreeMap<_, u64> = opening
        .capacity_reservations
        .equipment
        .cohorts
        .iter()
        .map(|cohort| (cohort.id, cohort.units))
        .collect();
    let worn_out: u64 = receipts
        .equipment_wear
        .iter()
        .filter(|row| row.remaining_service_batches == 0 && row.used_batches > 0)
        .map(|row| cohorts.get(&row.cohort_id).copied().unwrap_or(0))
        .sum();
    let (mut funded, mut sent, mut sent_value) = (0_u64, 0_u64, 0_i128);
    let (mut returned, mut returned_value) = (0_u64, 0_i128);
    for adjustment in &receipts.adjustments {
        match adjustment {
            AdjustmentReceipt::DeliveryPayment(row) => {
                funded += row.funded_units;
                sent += row.sent_units;
                sent_value += i128::from(row.sent_units)
                    * (row.unit_price.micro_units() + row.advance_per_unit.micro_units());
            }
            AdjustmentReceipt::AdvanceReturn(row) => {
                returned += row.units;
                returned_value += i128::from(row.units) * row.advance_per_unit.micro_units();
            }
            _ => {}
        }
    }
    println!(
        "  wore out {worn_out} machines; makers were paid for {funded} and sent {sent}, worth {}; paid back the advance on {returned}, {}",
        billions(sent_value),
        billions(returned_value)
    );
}

/// The advances the balance sheets count at a register.
fn claimed(state: &MaterialCircuitState) -> i128 {
    state
        .account_claims()
        .expect("the claims read")
        .iter()
        .filter(|claim| claim.kind == AccountClaimKind::EquipmentAdvance)
        .map(|claim| claim.amount.micro_units())
        .sum()
}

#[test]
#[ignore = "an account of the national game's machine orders; run on demand"]
fn national_equipment_orders() {
    let periods: u64 = std::env::var("EQUIPMENT_ORDER_PERIODS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3);
    let mut live = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1216_b00c)),
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from("national-world").expect("session identity"),
        ReplaySeed::new(319),
    )
    .expect("the foundation")
    .into_session()
    .expect("a typed replay session");
    let catalog = live.catalog().clone();
    let opening = live.material().state().clone();
    assert_eq!(
        outstanding("opening", &catalog, &opening),
        claimed(&opening)
    );
    for period in 1..=periods {
        let before = live.material().clone();
        let actions = babylon_practice_contract::organizer_action_batch(
            before
                .organizer_config()
                .expect("the game has an organizer"),
            before.organizer_state().expect("the current organizer"),
            None,
            live.graph_session().session_identity().clone(),
        )
        .expect("an ordinary organizer period");
        let tick = live.prepare_advance(&actions).expect("a closed period");
        let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
            .expect("the period's stored receipts decode");
        close(period, before.state(), &receipts);
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("the period publishes");
        let after = live.material().state();
        assert_eq!(outstanding("closed", &catalog, after), claimed(after));
    }
}
