//! Growth out of surplus (ADR463): a business that sold what all its machines made saves for one more before its
//! owner is paid, where a machine earns the least return a year or more; one whose machines earn less lets a share
//! of those that wear out go and pays its owner the rest.

use super::support::{self, Payout, Rules, World};
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CompanyId, CompanyPayoutPolicy, CompanyPortfolioPolicy,
    GrowthTerms, MaterialCatalog, MaterialCircuitTransition, MoneyUse, MoneyUseReceipt,
    ShareMarketTerms,
};

/// A business that lets all its worn machines go or doubles itself in a turn, so one machine shows either.
const TERMS: GrowthTerms = GrowthTerms {
    least_yearly_return_bps: 500,
    most_let_go_bps: 10_000,
    most_added_bps: 10_000,
    usual_use_bps: 8_000,
};

/// Two machines that run a plan of four batches and replace two, a machine at 20 that lasts 150 turns, an income of
/// 100, an owner paid all the earnings, a batch at a wage of 2 and its unit at `price`.
fn selling_at(price: i128, growth: Option<GrowthTerms>) -> World {
    let mut world = World::new(1_000);
    world.installed = 2;
    world.replacement_target = 2;
    world.plan = 4;
    world.grant = 100;
    world.output_price = Some(price);
    world.payout = Some(Payout {
        cap: 10_000,
        floor: 0,
    });
    world.rules = Rules {
        without_ceiling: true,
        fund: true,
        saves: true,
        ahead: true,
        growth,
        ..Rules::default()
    };
    world
}

fn closed(world: &World) -> MaterialCircuitTransition {
    babylon_material_circuit::advance_material_circuit(&world.catalog(), &world.state())
        .expect("the close")
}

fn paid(closed: &MaterialCircuitTransition) -> i128 {
    closed
        .income
        .iter()
        .find(|row| row.account == AccountId::Site(support::buyer()))
        .expect("the buyer's income receipt")
        .distributions_paid
        .micro_units()
}

/// The replaced, added and admitted machines of the close.
fn asked(closed: &MaterialCircuitTransition) -> (u64, u64, u64) {
    let row = &closed.investment[0];
    (
        row.replacement_requested_units,
        row.expansion_requested_units,
        row.admitted_units,
    )
}

/// Owners who ask for more than a machine earns at 3 a unit, which is over 100% a year.
const ASKING: GrowthTerms = GrowthTerms {
    least_yearly_return_bps: 20_000,
    ..TERMS
};

/// What the business did with its money, if the rule judged it.
fn used(closed: &MaterialCircuitTransition) -> Option<MoneyUseReceipt> {
    let mut uses = closed.adjustments.iter().filter_map(|row| match row {
        AdjustmentReceipt::MoneyUse(row) => Some(*row),
        _ => None,
    });
    let first = uses.next();
    assert!(uses.next().is_none(), "one row a process");
    first
}

#[test]
fn a_business_says_what_it_did_with_its_money_and_why() {
    let row = used(&closed(&selling_at(3, Some(TERMS)))).expect("the rule judged it");
    assert_eq!(row.chosen, MoneyUse::Grow);
    assert!(row.machine_yearly_bps >= 500 && row.size_after > row.size_before);
    assert_eq!(row.step_yearly_bps, None, "it has no range to step along");
    let row = used(&closed(&selling_at(3, Some(ASKING)))).expect("the rule judged it");
    assert_eq!(row.chosen, MoneyUse::LetGo);
    assert!((0..20_000).contains(&row.machine_yearly_bps) && row.size_after < row.size_before);
    // One that would lose money: it has all of its machines, and none has worn out yet.
    let row = used(&closed(&selling_at(2, Some(TERMS)))).expect("the rule judged it");
    assert_eq!(row.chosen, MoneyUse::LetGo);
    assert!(row.machine_yearly_bps < 0 && row.size_after == row.size_before);
    let mut idle = selling_at(3, Some(TERMS));
    idle.installed = 10;
    idle.replacement_target = 10;
    let row = used(&closed(&idle)).expect("the rule judged it");
    // A plan of four batches runs two of ten, and three hold the usual spare.
    assert_eq!(row.chosen, MoneyUse::LetIdleGo);
    assert_eq!((row.size_before, row.size_after), (10, 3));
    assert_eq!(used(&closed(&selling_at(3, None))), None);
    let mut unpriced = selling_at(3, Some(TERMS));
    unpriced.output_price = None;
    assert_eq!(used(&closed(&unpriced)), None);
}

#[test]
fn without_the_rule_a_full_business_that_sold_out_adds_nothing() {
    assert_eq!(asked(&closed(&selling_at(3, None))), (0, 0, 0));
}

#[test]
fn a_full_business_that_sold_out_adds_machines_where_one_pays_and_its_owner_gets_the_rest() {
    // At 3 a unit a machine earns 2 a turn on 20 and wears 0.13 of it: far over 5% a year.
    let mut world = selling_at(3, Some(TERMS));
    // No cash above its need but the period's income, so the fund is what pays.
    world.cash = 4;
    let closed = closed(&world);
    let (replaced, added, admitted) = asked(&closed);
    assert_eq!(replaced, 0);
    assert!(
        added > 0 && admitted == added,
        "{added} added, {admitted} admitted"
    );
    assert_eq!(paid(&closed), 100 - 20 * i128::from(added));
}

#[test]
fn a_business_nearly_full_saves_for_what_it_adds_though_its_plan_leaves_a_machine_some_room() {
    // Ten machines run twenty batches, and a plan of seventeen takes nine of them.
    let mut world = selling_at(
        3,
        Some(GrowthTerms {
            most_added_bps: 1_000,
            ..TERMS
        }),
    );
    world.installed = 10;
    world.replacement_target = 10;
    world.plan = 17;
    world.cash = 34;
    let closed = closed(&world);
    assert_eq!(asked(&closed), (0, 1, 1));
    assert_eq!(paid(&closed), 80);
}

#[test]
fn a_business_whose_machine_earns_less_than_its_owners_ask_adds_none() {
    // At 2 a unit the wage takes the whole price.
    assert_eq!(asked(&closed(&selling_at(2, Some(TERMS)))), (0, 0, 0));
}

#[test]
fn worn_machines_are_replaced_where_they_pay_and_go_where_they_do_not() {
    let worn = |price| {
        let mut world = selling_at(price, Some(TERMS));
        // One machine ends within two turns.
        world.cohorts = vec![(1, 2), (1, 300)];
        world
    };
    assert_eq!(asked(&closed(&worn(3))).0, 1);
    assert_eq!(asked(&closed(&worn(2))), (0, 0, 0));
}

#[test]
fn no_more_go_than_the_share() {
    let mut world = selling_at(
        3,
        Some(GrowthTerms {
            most_let_go_bps: 0,
            ..ASKING
        }),
    );
    world.cohorts = vec![(1, 2), (1, 300)];
    assert_eq!(asked(&closed(&world)).0, 1);
}

#[test]
fn a_business_whose_next_machine_would_lose_money_replaces_none_whatever_the_share() {
    let mut world = selling_at(
        2,
        Some(GrowthTerms {
            most_let_go_bps: 0,
            ..TERMS
        }),
    );
    world.cohorts = vec![(1, 2), (1, 300)];
    assert_eq!(asked(&closed(&world)), (0, 0, 0));
}

#[test]
fn the_money_of_machines_let_go_goes_back_to_the_owner() {
    // Its two machines, at 20 each, earn less than their owner asks: all go or none does. A year wears out a few dollars of them.
    let pays = |most_let_go_bps, cash| {
        let mut world = selling_at(
            3,
            Some(GrowthTerms {
                most_let_go_bps,
                ..ASKING
            }),
        );
        world.cash = cash;
        paid(&closed(&world))
    };
    assert_eq!(pays(0, 200), 100);
    assert_eq!(pays(10_000, 200), 140);
    // With no more than its need, nothing lies idle, and it keeps what it has for the machines it may want.
    assert_eq!(pays(10_000, 4), 100);
}

#[test]
fn a_business_that_posts_no_price_is_not_judged() {
    let mut world = selling_at(2, Some(TERMS));
    world.output_price = None;
    world.cohorts = vec![(1, 2), (1, 300)];
    assert_eq!(asked(&closed(&world)).0, 1);
}

#[test]
fn a_policy_without_the_fund_refuses_the_terms() {
    let mut world = selling_at(3, Some(TERMS));
    world.rules.fund = false;
    assert!(std::panic::catch_unwind(|| world.catalog()).is_err());
}

#[test]
fn the_size_a_business_means_to_have_is_kept_with_the_state_and_comes_back() {
    let version = |bytes: &[u8]| {
        let at = babylon_material_circuit::MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 1;
        u16::from_be_bytes([bytes[at], bytes[at + 1]])
    };
    let world = selling_at(3, Some(TERMS));
    let catalog = world.catalog();
    let state = closed(&world).state;
    let sizes = &state.capacity_reservations.equipment.sizes;
    assert_eq!(sizes.len(), 1);
    assert_eq!(sizes[0].units, 4, "it doubled from two");
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("it writes");
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
            .expect("it reads"),
        state
    );
    // The size is the last tail: a count, a process and its machines.
    assert_eq!(bytes[bytes.len() - 8..], 4_u64.to_be_bytes());
    let mut without = state.clone();
    without.capacity_reservations.equipment.sizes.clear();
    let plain = babylon_material_circuit::encode_material_circuit_state(&catalog, &without)
        .expect("it writes");
    assert_eq!(version(&bytes), version(&plain) + 25);
    assert_eq!(bytes.len(), plain.len() + 4 + 32 + 8);
    assert!(babylon_material_circuit::decode_material_circuit_state(
        &catalog,
        &bytes[..bytes.len() - 1]
    )
    .is_err());
}

#[test]
fn a_catalog_without_the_terms_is_the_one_of_before_and_refuses_a_state_with_sizes() {
    let without = selling_at(3, None).catalog();
    let with = selling_at(3, Some(TERMS)).catalog();
    assert_ne!(without.catalog_digest(), with.catalog_digest());
    let other = GrowthTerms {
        usual_use_bps: 9_000,
        ..TERMS
    };
    assert_ne!(
        selling_at(3, Some(other)).catalog().catalog_digest(),
        with.catalog_digest()
    );
    let state = closed(&selling_at(3, Some(TERMS))).state;
    assert!(babylon_material_circuit::encode_material_circuit_state(&without, &state).is_err());
}

/// The sizes the businesses mean to have and the share market are both tails of a saved state, and each is read back
/// from its own place.
#[test]
fn a_state_with_sizes_and_a_share_market_reads_back_from_its_bytes() {
    let world = selling_at(3, Some(TERMS));
    let mut definition = world.catalog().into_definition();
    let policy = definition.market_clearing.as_mut();
    policy.expect("the market policy").share_market = Some(ShareMarketTerms {
        loan_rate_ppm: 40_000,
        opening_years: 20,
        trust_in_rise_ppm: 0,
        most_over_profit_ppm: 2_000_000,
        least_of_books_ppm: 100_000,
        opens_at: 1,
        index_members: 100,
        plants_abroad: Vec::new(),
    });
    let catalog = MaterialCatalog::try_new(definition).expect("a catalog with both");
    let state = babylon_material_circuit::advance_material_circuit(&catalog, &world.state())
        .expect("the close")
        .state;
    assert!(state.share_market().is_some());
    assert_ne!(state.capacity_reservations.equipment.sizes, Vec::new());
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("the state's bytes");
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes),
        Ok(state)
    );
}

/// One rule decides who buys machines. If a company's ranking of its workplaces (ADR421) ever comes back beside growth
/// out of surplus, no campaign opens and this fails.
#[test]
fn a_catalog_where_companies_rank_their_workplaces_beside_the_rule_is_refused() {
    let with_ranking = |growth| {
        let mut definition = selling_at(3, growth).catalog().into_definition();
        definition.company_payouts = vec![CompanyPayoutPolicy {
            company: CompanyId::from_bytes([6; 32]),
            earnings_bps: 0,
            claims: vec![(support::owner(), 1)],
        }];
        definition.company_portfolios = Some(CompanyPortfolioPolicy { money_cost_ppm: 0 });
        MaterialCatalog::try_new(definition)
    };
    assert!(with_ranking(None).is_ok());
    assert!(with_ranking(Some(TERMS)).is_err());
}

/// A machine makes two units a turn at a wage of 2 each, posted at 2, so at its posted price it would lose its wear.
/// Four units are on hand, and two shops beside it, in `place`, want four each and have `cash` each.
fn sold_out_in(place: &'static str, cash: i128) -> World {
    let mut world = selling_at(2, Some(TERMS));
    world.output_on_hand = 4;
    world.shops = vec![(cash, 4), (cash, 4)];
    world.place = place;
    world
}

#[test]
fn a_sold_out_workplace_reckons_its_next_machine_at_what_its_buyers_paid_at_home_and_abroad() {
    for place in ["county:26163", "foreign:canada"] {
        // Each shop can pay for two units at the posted price: the market is not short, and a machine loses.
        let plenty = closed(&sold_out_in(place, 4));
        assert!(plenty.market_clearings.is_empty(), "{place}");
        let left = used(&plenty).expect("it is judged");
        assert_eq!(left.chosen, MoneyUse::LetGo, "{place}");
        assert!(left.machine_yearly_bps < 0, "{place}");
        // With 40 each they outbid each other until four units go for 14: a machine earns far over its price.
        let short = closed(&sold_out_in(place, 40));
        assert_eq!(
            short.market_clearings[0].clearing_price,
            support::money(14),
            "{place}"
        );
        let grown = used(&short).expect("it is judged");
        assert_eq!(grown.chosen, MoneyUse::Grow, "{place}");
        assert!(grown.size_after > grown.size_before, "{place}");
    }
}
