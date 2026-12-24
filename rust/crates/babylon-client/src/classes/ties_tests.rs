use std::collections::BTreeMap;

use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::money_journal::{FlowAmounts, FlowRow};
use babylon_persistence::observer_reader::CountyBooks;
use babylon_persistence::production_observation::{ProductionFreight, ProductionSite};
use uuid::Uuid;

use super::{BothWays, Gate, Ties, DRAWN};

use crate::classes::ties;
use crate::observer::ObserverSession;
use crate::observer_io::tests as fixture;

fn at(key: &str) -> EconomicLocation {
    key.parse().expect("a location")
}

const fn ways(out: u128, into: u128) -> BothWays {
    BothWays { out, into }
}

fn row(key: Option<&str>, inflow: &str, outflow: &str, internal: &str) -> FlowRow {
    FlowRow {
        key: key.map(str::to_owned),
        label: None,
        rank: Some(1),
        groups: 1,
        current: FlowAmounts {
            inflow_micros: inflow.into(),
            outflow_micros: outflow.into(),
            internal_micros: internal.into(),
            net_micros: "0".into(),
        },
        comparison: None,
        net_change_micros: None,
    }
}

fn web(gates: Vec<Gate>) -> Ties {
    let place = CountyGeoid::try_from("26163").expect("a county");
    Ties {
        place,
        books: CountyBooks::default(),
        people: Vec::new(),
        inside: 0,
        gates,
    }
}

#[test]
fn what_another_place_took_in_went_out_of_here_and_payments_at_home_are_no_gate() {
    let rows = [
        row(Some("county:26125"), "300", "200", "0"),
        row(Some("county:26163"), "0", "0", "900"),
        row(Some("foreign:canada"), "0", "7", "0"),
        row(None, "50", "0", "0"),
        row(Some("county:06037"), "0", "0", "0"),
    ];
    let (inside, crossed) = ties::money(&rows, at("county:26163")).expect("the money");
    assert_eq!(inside, 900);
    assert_eq!(
        crossed,
        BTreeMap::from([
            (None, ways(50, 0)),
            (Some(at("county:26125")), ways(300, 200)),
            (Some(at("foreign:canada")), ways(0, 7)),
        ])
    );
}

#[test]
fn a_row_of_no_known_place_or_amount_is_refused_and_not_left_out() {
    let home = at("county:26163");
    assert_eq!(
        ties::money(&[row(Some("Detroit"), "1", "0", "0")], home),
        None
    );
    assert_eq!(ties::money(&[row(None, "1.5", "0", "0")], home), None);
}

#[test]
fn a_gate_holds_both_kinds_of_tie_and_the_most_money_comes_first() {
    let [oakland, canada, cook] = ["county:26125", "foreign:canada", "county:17031"].map(at);
    let found = ties::gates(
        &BTreeMap::from([(Some(canada), ways(1, 1)), (Some(oakland), ways(5, 0))]),
        &BTreeMap::from([(oakland, ways(0, 3)), (cook, ways(9, 9))]),
    );
    assert_eq!(
        found,
        [
            Gate {
                end: Some(oakland),
                money: ways(5, 0),
                goods: ways(0, 3),
            },
            Gate {
                end: Some(canada),
                money: ways(1, 1),
                goods: ways(0, 0),
            },
            Gate {
                end: Some(cook),
                money: ways(0, 0),
                goods: ways(9, 9),
            },
        ]
    );
}

#[test]
fn the_plate_draws_the_heaviest_and_lists_the_rest() {
    let gate = |money| Gate {
        end: None,
        money: ways(money, 0),
        goods: ways(0, 0),
    };
    let drawn = web((0..12)
        .map(|at| gate(if at < 10 { 9 } else { 5 }))
        .collect());
    assert_eq!((drawn.drawn().len(), drawn.listed().len()), (DRAWN, 2));
    assert_eq!(drawn.drawn_part(), Some(90));
    assert_eq!(web(Vec::new()).drawn_part(), None);
    assert_eq!(web(vec![gate(3)]).listed(), []);
}

fn site(id: &str, location: &str) -> ProductionSite {
    ProductionSite {
        id: id.into(),
        location: at(location),
        name: id.into(),
        industry_code: None,
        observed_employment: None,
        roles: Vec::new(),
        sector_code: None,
        function: String::new(),
        processes: Vec::new(),
        inventory: Vec::new(),
    }
}

fn lot(from: &str, to: &str, dispatched: u64, grams: u64) -> ProductionFreight {
    ProductionFreight {
        id: format!("{from}-{to}-{dispatched}"),
        route_id: "route".into(),
        source_site_id: from.into(),
        destination_site_id: to.into(),
        good_id: "good".into(),
        unit_id: "unit".into(),
        good: "steel".into(),
        unit: "kg".into(),
        quantity: 1,
        dispatch_period: dispatched,
        arrival_period: dispatched + 2,
        current_stage_index: 0,
        grams_per_unit: grams,
        mass_grams: grams,
    }
}

#[test]
fn goods_count_when_they_leave_and_only_where_they_cross_a_border_of_here() {
    let session = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(7)));
    let mut production = fixture::snapshot_with_event(&session, "arrival", 2)
        .production
        .expect("the fixture's economy");
    production.sites = vec![
        site("press", "county:26163"),
        site("mill", "county:26163"),
        site("mine", "foreign:canada"),
        site("shop", "county:26125"),
    ];
    production.freight = vec![
        lot("mine", "press", 2, 500),
        lot("mine", "mill", 2, 70),
        lot("press", "shop", 2, 30),
        lot("press", "mill", 2, 9_000),
        lot("mine", "shop", 2, 9_000),
        lot("mine", "press", 1, 9_000),
    ];
    assert_eq!(
        ties::goods(&production, 2, at("county:26163")),
        BTreeMap::from([
            (at("county:26125"), ways(30, 0)),
            (at("foreign:canada"), ways(0, 570)),
        ])
    );
}
