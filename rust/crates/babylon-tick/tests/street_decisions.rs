//! ADR490 probe on a small world. The BSL fixture and the first six tests
//! come from #1471 b414cd60. The national campaign does not load this file.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_material_circuit::street::{Book, Group, Kind, Terms};
use babylon_material_circuit::{AccountId, FinalDemandPrincipalId, SiteId};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;

const RULE: &str = include_str!("fixtures/street.bsl");
const GOES_SHORT: &str = "household/goes-short";
const SPENDING: &str = "household/street-spending";
const FIELDS: &str = "(defvocabulary NodeType (HOUSEHOLD))
  (deffield household/needs-cost int extensive)
  (deffield household/savings int extensive)
  (deffield household/rent-paid int extensive)
  (deffield household/paid int extensive)
  (deffield household/unearned int extensive)
  (deffield household/looking int extensive)
  (deffield household/workforce int extensive)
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

#[derive(Deserialize)]
struct Fixture {
    street: Figures,
}

#[derive(Deserialize)]
struct Figures {
    runners: String,
    supplier: String,
    sellers_bps: u64,
    runners_bps: u64,
    selling_bps: u64,
    taken_bps: u64,
    shops_bps: u64,
}

const MICROS: i128 = 1_000_000;

fn decision(id: u8, changed: &[(&str, u64)]) -> Group {
    let graph = group(changed);
    let dollars = |field| {
        let amount = graph.node_attribute(NodeId(0), field).unwrap_or(0.0);
        assert!(amount.is_finite() && amount >= 0.0);
        format!("{:.0}", amount.floor())
            .parse::<i128>()
            .expect("whole dollars")
            * MICROS
    };
    Group {
        principal: FinalDemandPrincipalId::from_bytes([id; 32]),
        homes: 1,
        short: dollars(GOES_SHORT),
        spends: dollars(SPENDING),
        jailed: 0,
        spent: 0,
        earned: 0,
        took: 0,
        robbed: 0,
    }
}

#[test]
fn the_rules_set_next_periods_sales_and_theft_until_relief_closes_the_gap() {
    let row = toml::from_str::<Fixture>(include_str!("fixtures/street.toml"))
        .expect("ADR490")
        .street;
    assert_eq!(row.runners, "earning-owner");
    assert_eq!(row.supplier, "foreign:mexico");
    let owner = decision(2, &[]);
    let worker = |relief| {
        decision(
            1,
            &[("household/looking", 20), ("household/unearned", relief)],
        )
    };
    let supplier = FinalDemandPrincipalId::from_bytes([3; 32]);
    let shop = SiteId::from_bytes([4; 32]);
    let mut opening = Book {
        terms: Terms {
            sellers_bps: row.sellers_bps,
            runners_bps: row.runners_bps,
            selling_bps: row.selling_bps,
            taken_bps: row.taken_bps,
            shops_bps: row.shops_bps,
        },
        groups: vec![worker(100), owner],
        runners: owner.principal,
        supplier,
        shops: vec![(shop, 1)],
        to_runners: 0,
        to_supplier: 0,
        from_shops: 0,
    };
    let sellers = AccountId::Household(opening.groups[0].principal);
    let buyers = AccountId::Household(owner.principal);
    let outside = AccountId::Household(supplier);
    let cash = BTreeMap::from([
        (sellers, 3000 * MICROS),
        (buyers, 3000 * MICROS),
        (outside, 0),
        (AccountId::Site(shop), 100 * MICROS),
    ]);
    let balance = |id| cash.get(&id).copied();
    let (closed, payments) = opening.plan(balance).expect("street plan");
    let short = closed.groups[0];
    assert_eq!((short.short, short.earned), (300 * MICROS, 30 * MICROS));
    assert_eq!(
        (closed.to_runners, closed.to_supplier),
        (15 * MICROS, 15 * MICROS)
    );
    assert_eq!((short.took, closed.from_shops), (67_500_000, 6_750_000));
    assert_eq!(payments[&(Kind::Sale, buyers, sellers)], 15 * MICROS);
    assert_eq!(payments[&(Kind::Theft, buyers, sellers)], 30_375_000);
    let mut after = cash.clone();
    for ((_, from, to), amount) in payments {
        *after.get_mut(&from).expect("payer") -= amount;
        *after.get_mut(&to).expect("payee") += amount;
    }
    assert_eq!(after[&outside], closed.to_supplier);
    assert!(after.values().all(|n| *n >= 0));
    assert_eq!(after.values().sum::<i128>(), cash.values().sum::<i128>());
    opening.groups[0] = worker(400);
    let (quiet, payments) = opening.plan(balance).expect("relief");
    assert_eq!(quiet.groups[0].short, 0);
    assert!(payments.is_empty());
}
