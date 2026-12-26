//! Hunger when work stops after turn 43 (ADR393). Run the period's rules and read the close.

use crate::organizer_aid_fixture::{self as fixture, Candidate};
use crate::support::{self as country, Additions, Session};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_circuit_worlds::{ids, Good, Household, Kind, Place, Workplace};
use babylon_material_circuit::{
    AdjustmentReceipt, CommonHarvestOrder, PeriodOrders, WithheldOrder,
};
use babylon_tick::material_world::{self, MaterialTickReceipts, MaterialWorldRegister};

const RULES: &str = include_str!("../../../../../content/scenarios/national/hunger.bsl");
const STRUCTURE: &str =
    include_str!("../../../../../content/scenarios/national/structure-companies-class.bscn");

fn open() -> Session {
    let fields = STRUCTURE
        .lines()
        .filter(|line| line.trim_start().starts_with("(deffield household/"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut live = country::open(
        &Additions {
            fields: &fields,
            rules: RULES,
            ..Additions::default()
        },
        country::resident_organizer(),
    )
    .with_food(Good::Food.good_id());
    live.continue_past_final_period()
        .expect("continue the small country");
    live
}

const FARM: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Farm,
};
const CLINIC: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Clinic,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Control,
    Clinic,
    Farm,
    FarmWithHarvest,
}

/// Both towns share the same location for a common harvest (ADR441).
fn county_food() -> u64 {
    Household::ALL
        .into_iter()
        .map(Household::opening_persons)
        .sum()
}

/// Stop work for six periods. In the last case also give the county a common
/// harvest of one unit per resident per period through the end of the run.
fn prepare(live: &Session, period: u64, case: Case) -> Candidate {
    let mut orders = PeriodOrders::none(period);
    if case != Case::Control && period <= 49 {
        let site = if case == Case::Clinic { CLINIC } else { FARM };
        for home in Workplace::ALL
            .into_iter()
            .filter(|home| home.place == site.place)
        {
            orders.withheld.push(WithheldOrder {
                member_id: site.pair_member_id(home),
                share_bps: 10_000,
            });
        }
        orders.withheld.sort_by_key(|row| row.member_id);
    }
    if case == Case::FarmWithHarvest {
        orders.common_harvests.push(CommonHarvestOrder {
            location: ids::location().expect("the county"),
            good_id: Good::Food.good_id(),
            unit_id: ids::goods_unit(),
            quantity: county_food(),
            hours: county_food(),
        });
    }
    if orders.is_empty() {
        return fixture::prepare(live, None);
    }
    let actions = babylon_practice_contract::organizer_action_batch(
        live.material()
            .organizer_config()
            .expect("organizer config"),
        live.material().organizer_state().expect("organizer state"),
        None,
        live.graph_session().session_identity().clone(),
    )
    .expect("an empty batch");
    live.prepare_advance_with_orders(&actions, None, Some(&orders))
        .unwrap_or_else(|error| panic!("period {period}: {error:?}"))
}

fn close(live: &mut Session, next: Candidate) -> MaterialTickReceipts {
    let receipts = material_world::decode_material_receipts(next.material().receipt_bytes())
        .expect("the period's receipts decode");
    fixture::commit(live, &mut CollectingSink::default(), next);
    receipts
}

fn food_short(receipts: &MaterialTickReceipts, home: Household) -> u64 {
    receipts
        .household_consumption
        .iter()
        .find(|row| row.principal_id == home.principal() && row.good_id == Good::Food.good_id())
        .expect("a food receipt for the household")
        .unmet_quantity
}

/// No background deaths in this country. Reconcile each starvation with
/// the lifecycle, including the first close after a household has died out.
fn starved(receipts: &MaterialTickReceipts) -> u64 {
    assert_eq!(receipts.household_lifecycle.len(), Household::ALL.len());
    let mut total = 0;
    for life in &receipts.household_lifecycle {
        let hunger: u64 = receipts
            .adjustments
            .iter()
            .filter_map(|row| match row {
                AdjustmentReceipt::Starvation(row) if row.principal_id == life.principal_id => {
                    Some(row.deaths.persons().expect("deaths from hunger"))
                }
                _ => None,
            })
            .sum();
        assert_eq!(life.deaths.persons().expect("deaths"), hunger);
        assert_eq!(
            life.opening.persons().expect("opening"),
            life.closing.persons().expect("closing") + hunger
        );
        total += hunger;
    }
    total
}

fn fed(receipts: &MaterialTickReceipts) {
    for home in Household::ALL {
        assert_eq!(food_short(receipts, home), 0, "food for {home:?}");
    }
    assert_eq!(starved(receipts), 0);
}

/// Rebuild a fresh session from the committed sections held by a material tick.
fn restart(next: &Candidate) -> Session {
    let mut live = open();
    let graph = next.graph_report();
    let register = MaterialWorldRegister::decode_external(
        live.catalog(),
        next.material().register().canonical_bytes().to_vec(),
    )
    .expect("the stored world reads back");
    live.restore_full_checkpoint(
        graph.result_stable_graph(),
        graph.material_state_rows(),
        graph.result_registers().canonical_bytes(),
        register,
    )
    .expect("the checkpoint restores");
    live
}

fn clinic_loses_work(receipts: &MaterialTickReceipts) {
    let id = CLINIC.workers().principal();
    let employees = receipts
        .staffing_members
        .iter()
        .filter(|row| row.member.household_id() == id);
    let moved = receipts.adjustments.iter().filter_map(|row| match row {
        AdjustmentReceipt::PlaceMove(row) if row.household_id == id => Some(row.persons),
        _ => None,
    });
    let before: u64 = employees.clone().map(|row| row.opening_employed).sum();
    let after: u64 = employees.map(|row| row.closing_employed).chain(moved).sum();
    assert!(after < before, "clinic jobs fell even after transfers");
    let purchase = receipts
        .household_demand
        .iter()
        .find(|row| row.principal_id == id && row.good_id == Good::Food.good_id())
        .expect("the clinic workers asked for food");
    assert!(purchase.requested_quantity > purchase.admitted_quantity);
    assert_eq!(purchase.admitted_quantity, purchase.fulfilled_quantity);
    assert!(food_short(receipts, CLINIC.workers()) > 0);
    assert_eq!(food_short(receipts, FARM.workers()), 0);
}

fn check_first_deaths(receipts: &MaterialTickReceipts) {
    let order = receipts
        .withheld
        .iter()
        .find(|row| row.member_id == FARM.member_id())
        .expect("the farm still struck");
    assert!(order.rolls_hours > 0);
    assert_eq!(order.withheld_hours, order.rolls_hours);
    let loss = receipts
        .resident_workforce_attrition
        .iter()
        .find(|row| row.member_id == FARM.member_id())
        .expect("farm workers died during the stoppage");
    assert_eq!(loss.opening_employed, loss.employed_removed);
    assert!(receipts.adjustments.iter().any(|row| matches!(row,
        AdjustmentReceipt::Starvation(death) if death.principal_id == FARM.workers().principal()
    )));
}

fn play(mut live: Session, case: Case) {
    let mut deaths = 0;
    for period in 44..=52 {
        let next = prepare(&live, period, case);
        let reopened = (case == Case::Farm && period == 48).then(|| restart(&next));
        let receipts = close(&mut live, next);
        if matches!(case, Case::Farm | Case::Clinic) {
            deaths += starved(&receipts);
        }
        match case {
            Case::Control => fed(&receipts),
            Case::FarmWithHarvest => {
                assert_eq!(
                    receipts
                        .common_harvests
                        .iter()
                        .map(|row| row.quantity)
                        .sum::<u64>(),
                    county_food()
                );
                fed(&receipts);
            }
            Case::Clinic if period == 45 => clinic_loses_work(&receipts),
            Case::Farm if period == 45 => assert!(food_short(&receipts, FARM.workers()) > 0),
            Case::Clinic | Case::Farm => {}
        }
        if let Some(restored) = reopened {
            check_first_deaths(&receipts);
            assert_eq!(
                live.current_world_hash().expect("committed world"),
                restored.current_world_hash().expect("reopened world")
            );
            assert_eq!(
                prepare(&live, 49, case).identity(),
                prepare(&restored, 49, case).identity(),
                "the period after the loss replays"
            );
        }
        if period < 48 {
            assert_eq!(deaths, 0, "no immediate loss in {case:?}");
        }
    }
    println!("{case:?} through turn 52: {deaths} deaths");
    assert_eq!(deaths > 0, case == Case::Farm);
}

#[test]
fn losing_food_after_turn_43_reaches_previously_fed_households() {
    let mut control = open();
    for _ in 1..43 {
        let next = fixture::prepare(&control, None);
        fed(&close(&mut control, next));
    }
    let checkpoint = fixture::prepare(&control, None);
    let cases =
        [Case::Clinic, Case::Farm, Case::FarmWithHarvest].map(|case| (case, restart(&checkpoint)));
    fed(&close(&mut control, checkpoint));
    let initial = control.current_world_hash().expect("committed world");
    play(control, Case::Control);
    for (case, live) in cases {
        assert_eq!(live.current_world_hash().expect("world hash"), initial);
        play(live, case);
    }
}
