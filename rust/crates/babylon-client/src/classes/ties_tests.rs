use std::collections::BTreeMap;

use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::money_journal::{
    MoneyPurpose, MoneyReferenceKind, PaymentSide, PlacePayment,
};
use babylon_persistence::observer_reader::CountyBooks;
use babylon_persistence::production_observation::{ProductionFreight, ProductionSite};
use uuid::Uuid;

use super::{BothWays, Gate, People, Ties, Use, DRAWN};

use crate::classes::ties;
use crate::observer::ObserverSession;
use crate::observer_io::tests as fixture;

fn at(key: &str) -> EconomicLocation {
    key.parse().expect("a location")
}

const fn ways(out: u128, into: u128) -> BothWays {
    BothWays { out, into }
}

const fn paid(
    side: PaymentSide,
    end: Option<EconomicLocation>,
    purpose: MoneyPurpose,
    amount: u128,
) -> PlacePayment {
    PlacePayment {
        side,
        end,
        purpose,
        reference: None,
        trade: None,
        amount_micros: amount,
    }
}

fn service(side: PaymentSide, end: &str, trade: &str, amount: u128) -> PlacePayment {
    PlacePayment {
        reference: Some(MoneyReferenceKind::Service),
        trade: Some(trade.into()),
        ..paid(
            side,
            Some(at(end)),
            MoneyPurpose::DeliverySettlement,
            amount,
        )
    }
}

const fn gate(end: Option<EconomicLocation>, money: BothWays, goods: BothWays) -> Gate {
    Gate {
        end,
        money,
        uses: Vec::new(),
        goods,
    }
}

fn web(gates: Vec<Gate>) -> Ties {
    let place = CountyGeoid::try_from("26163").expect("a county");
    Ties {
        place,
        books: CountyBooks::default(),
        people: People::Awaited,
        inside: 0,
        gates,
    }
}

#[test]
fn money_is_told_by_its_other_end_and_by_what_it_was_for_and_payments_at_home_are_no_gate() {
    let canada = Some(at("foreign:canada"));
    let (inside, crossed) = ties::money(&[
        paid(PaymentSide::Inside, None, MoneyPurpose::WagePayment, 900),
        service(PaymentSide::In, "foreign:canada", "Business services", 40),
        service(PaymentSide::In, "foreign:canada", "Food", 2),
        paid(
            PaymentSide::Out,
            canada,
            MoneyPurpose::DeliverySettlement,
            7,
        ),
        paid(PaymentSide::In, canada, MoneyPurpose::DeliverySettlement, 1),
        paid(
            PaymentSide::Out,
            None,
            MoneyPurpose::OwnershipDistribution,
            5,
        ),
    ]);
    assert_eq!(inside, 900);
    let services = |trade: &str| Use::Services(Some(trade.into()));
    assert_eq!(
        crossed,
        BTreeMap::from([
            (None, BTreeMap::from([(Use::Profits, ways(5, 0))])),
            (
                canada,
                BTreeMap::from([
                    (services("Business services"), ways(0, 40)),
                    (services("Food"), ways(0, 2)),
                    (Use::Goods, ways(7, 1)),
                ])
            ),
        ])
    );
    let gates = ties::gates(crossed, &BTreeMap::new());
    assert_eq!(gates[0].money, ways(7, 43));
    assert_eq!(gates[0].uses[0].0, services("Business services"));
    assert_eq!(gates[0].mostly(|ways| ways.into), Some(("services", true)));
    assert_eq!(
        gates[0].mostly(|ways| ways.out),
        Some(("goods that arrived", true))
    );
}

#[test]
fn a_use_is_named_only_where_it_takes_most_of_the_money() {
    let end = Some(at("county:11001"));
    let mixed = |taxes, rent| {
        let (_, crossed) = ties::money(&[
            paid(PaymentSide::Out, end, MoneyPurpose::Tax, taxes),
            paid(PaymentSide::Out, end, MoneyPurpose::Rent, rent),
        ]);
        ties::gates(crossed, &BTreeMap::new())[0].mostly(|ways| ways.out)
    };
    assert_eq!(mixed(95, 5), Some(("taxes", true)));
    assert_eq!(mixed(60, 40), Some(("taxes", false)));
    assert_eq!(mixed(50, 50), None);
}

#[test]
fn a_gate_holds_both_kinds_of_tie_and_the_most_money_comes_first() {
    let [oakland, canada, cook] = ["county:26125", "foreign:canada", "county:17031"].map(at);
    let taxed = |ways| BTreeMap::from([(Use::Taxes, ways)]);
    let found = ties::gates(
        BTreeMap::from([
            (Some(canada), taxed(ways(1, 1))),
            (Some(oakland), taxed(ways(5, 0))),
        ]),
        &BTreeMap::from([(oakland, ways(0, 3)), (cook, ways(9, 9))]),
    );
    assert_eq!(
        found,
        [
            Gate {
                uses: vec![(Use::Taxes, ways(5, 0))],
                ..gate(Some(oakland), ways(5, 0), ways(0, 3))
            },
            Gate {
                uses: vec![(Use::Taxes, ways(1, 1))],
                ..gate(Some(canada), ways(1, 1), ways(0, 0))
            },
            gate(Some(cook), ways(0, 0), ways(9, 9)),
        ]
    );
}

#[test]
fn the_plate_draws_the_heaviest_and_lists_the_rest() {
    let gate = |money| gate(None, ways(money, 0), ways(0, 0));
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
