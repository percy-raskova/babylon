//! Who goes short, and what is spent on the street (ADR490): `content/scenarios/national/street.bsl` on a small
//! world.
//!
//! The close leaves what each household group was paid, paid out and needs on its node, as `street::Street` does;
//! here the evidence is written by hand and the shipped rules decide.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_tick::street::{GOES_SHORT, SPENDING};
use std::fmt::Write as _;

const RULE: &str = include_str!("../../../../content/scenarios/national/street.bsl");
const FIELDS: &str = "(defvocabulary NodeType (HOUSEHOLD))
  (deffield household/needs-cost int extensive)
  (deffield household/savings int extensive)
  (deffield household/rent-paid int extensive)
  (deffield household/paid int extensive)
  (deffield household/unearned int extensive)
  (deffield household/looking int extensive)
  (deffield household/workforce int extensive)
  (deffield household/shut-out int extensive)
  (deffield household/goes-short real extensive)
  (deffield household/street-spending real extensive)";

/// A group whose needs cost $800 and rent $200, paid $3,000, $100 of it no wage, with a tenth of its 50 workers
/// looking for work, but for the fields given.
fn group(changed: &[(&str, u64)]) -> HypergraphStore {
    let mut row = String::new();
    let usual = [
        ("household/needs-cost", 800),
        ("household/rent-paid", 200),
        ("household/paid", 3_000),
        ("household/unearned", 100),
        ("household/looking", 5),
        ("household/workforce", 50),
    ];
    let known = |name: &str| usual.iter().any(|(field, _)| *field == name);
    for (field, value) in usual {
        let given = changed.iter().find(|(name, _)| *name == field);
        let value = given.map_or(value, |(_, value)| *value);
        write!(row, " ({field} {value})").expect("a string takes text");
    }
    for (field, value) in changed.iter().filter(|(name, _)| !known(name)) {
        write!(row, " ({field} {value})").expect("a string takes text");
    }
    ticked(&row)
}

fn ticked(row: &str) -> HypergraphStore {
    let world =
        format!("(scenario vitality/street-rule {FIELDS} (node home NodeType/HOUSEHOLD{row}))");
    let mut graph = HypergraphStore::new();
    babylon_tick::run_once_into(&world, RULE, &mut graph, &mut CollectingSink::default())
        .expect("the world loads and ticks");
    graph
}

/// The dollars its people lack; none where the rule wrote nothing.
fn short(changed: &[(&str, u64)]) -> Option<f64> {
    group(changed).node_attribute(NodeId(0), GOES_SHORT).ok()
}

#[test]
fn a_group_whose_pay_and_relief_cover_everyone_does_not_go_short() {
    // A tenth of $1,000 is what those looking for work need, and the $100 that is no wage covers it.
    assert_eq!(short(&[]), None);
}

#[test]
fn people_without_work_lack_what_relief_does_not_cover() {
    let jobless = ("household/looking", 20);
    assert_eq!(short(&[jobless]), Some(300.0));
    assert_eq!(
        short(&[jobless, ("household/unearned", 250)]),
        Some(150.0),
        "every dollar of relief is a dollar less"
    );
    assert_eq!(short(&[jobless, ("household/unearned", 400)]), None);
}

/// People shut out of the labour market stand outside the workforce, and no wage reaches them either.
#[test]
fn people_shut_out_of_work_lack_as_those_who_look_for_it_do() {
    // Ten beside fifty workers, five of them looking: a quarter of $1,000 is theirs to find, and $100 is no wage.
    let shut_out = ("household/shut-out", 10);
    assert_eq!(short(&[shut_out]), Some(150.0));
    assert_eq!(
        short(&[shut_out, ("household/looking", 0)]),
        Some(1_000.0 / 6.0 - 100.0),
        "also where nobody looks for work"
    );
    assert_eq!(short(&[shut_out, ("household/unearned", 250)]), None);
    let nobody_works = [("household/workforce", 0), ("household/looking", 0)];
    assert_eq!(
        short(&[shut_out, nobody_works[0], nobody_works[1]]),
        Some(900.0)
    );
}

#[test]
fn a_group_that_nobody_pays_enough_lacks_the_rest() {
    let retired = [("household/workforce", 0), ("household/looking", 0)];
    let paid = |dollars| [retired[0], retired[1], ("household/paid", dollars)];
    assert_eq!(short(&paid(700)), Some(300.0));
    assert_eq!(short(&paid(1_000)), None);
}

#[test]
fn what_the_group_has_put_by_hides_nobody() {
    let jobless = ("household/looking", 20);
    assert_eq!(
        short(&[jobless, ("household/savings", 90_000)]),
        Some(300.0)
    );
}

/// What people lacked ends when they no longer do, and a household outside the street economy stays unwritten.
#[test]
fn going_short_ends_with_the_lack() {
    assert_eq!(short(&[(GOES_SHORT, 250)]), Some(0.0));
    let outside = ticked(" (household/needs-cost 800)");
    for field in [GOES_SHORT, SPENDING] {
        assert!(outside.node_attribute(NodeId(0), field).is_err(), "{field}");
    }
}

#[test]
fn a_group_spends_a_hundredth_of_its_pay() {
    let spent = |changed: &[(&str, u64)]| group(changed).node_attribute(NodeId(0), SPENDING);
    assert_eq!(spent(&[]), Ok(30.0));
    assert_eq!(spent(&[("household/paid", 0), (SPENDING, 30)]), Ok(0.0));
}
