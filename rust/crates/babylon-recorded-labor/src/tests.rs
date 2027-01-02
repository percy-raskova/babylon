//! Frame-level tests of the fold's carrying: hand-built nodes, no stored records.
use crate::circulation::{Handling, Handoff};
use crate::fold;
use crate::{
    Book, Carry, Frame, Handed, LaborBasis, LaborDisposition, LaborNode, LaborReceiptFamily,
    Position, ReceiptRef, MICROS_PER_HOUR, MICROS_PER_UNIT,
};
use babylon_material_circuit::{
    GoodId, MerchantHandlingReceipt, OrderId, OutboundOrderId, SiteId, TradeTerms, UnitId,
};
use std::collections::BTreeMap;

fn node(site: u8) -> LaborNode {
    LaborNode::site(
        SiteId::from_bytes([site; 32]),
        GoodId::from_bytes([3; 32]),
        UnitId::from_bytes([4; 32]),
    )
}

fn work(site: u8) -> LaborNode {
    LaborNode::work(SiteId::from_bytes([site; 32]), UnitId::from_bytes([5; 32]))
}

fn receipt() -> ReceiptRef {
    ReceiptRef::new(LaborReceiptFamily::Production, 0)
}

/// Two opening units plus one unit of output, taken apart one unit at a time.
fn shares(carry: Carry, opening: u128) -> Vec<u128> {
    let source = node(1);
    let mut frame = Frame::carrying(Book::new(), carry);
    frame
        .credit(
            source,
            2,
            LaborBasis {
                recorded_micro_hours: opening,
                unknown_opening: true,
            },
        )
        .expect("two opening units");
    let output = frame
        .direct(work(1), source, 1, receipt())
        .expect("one hour of output");
    frame.credit(source, 1, output).expect("mixed in");
    (0..3)
        .map(|_| {
            frame
                .take(source, 1)
                .expect("one unit")
                .recorded_micro_hours
        })
        .collect()
}

#[test]
fn opening_units_take_the_same_floor_shares_as_hours() {
    // Hours: 3 units hold 1_000_000. Units: 3 units hold 2 * MICROS_PER_UNIT.
    // Each take is the floor share of what the pool holds; the last unit carries the rest.
    assert_eq!(shares(Carry::Hours, 0), [333_333, 333_333, 333_334]);
    assert_eq!(
        shares(Carry::OpeningUnits, 2 * MICROS_PER_UNIT),
        [666_666, 666_667, 666_667]
    );
    let hours: u128 = shares(Carry::Hours, 0).iter().sum();
    let units: u128 = shares(Carry::OpeningUnits, 2 * MICROS_PER_UNIT)
        .iter()
        .sum();
    assert_eq!((hours, units), (1_000_000, 2_000_000));
}

#[test]
fn direct_work_adds_nothing_to_opening_units() {
    let to = node(1);
    let mut units = Frame::carrying(Book::new(), Carry::OpeningUnits);
    let basis = units.direct(work(1), to, 10, receipt()).expect("posted");
    assert_eq!(basis, LaborBasis::default());
    assert_eq!(units.direct_micro_hours, 0);
    assert_eq!(units.edges.len(), 1);
    assert_eq!(units.edges[0].quantity, 10);
    let mut hours = Frame::new(Book::new());
    let basis = hours.direct(work(1), to, 10, receipt()).expect("posted");
    assert_eq!(basis.recorded_micro_hours, 10_000_000);
    assert_eq!(hours.direct_micro_hours, 10_000_000);
    assert_eq!(hours.edges.len(), 1);
}

#[test]
fn the_opening_book_carries_a_unit_as_a_million() {
    let positions = BTreeMap::from([(node(1), 40_u64)]);
    let expected = |micro| {
        Book::from([(
            node(1),
            Position {
                quantity: 40,
                basis: LaborBasis {
                    recorded_micro_hours: micro,
                    unknown_opening: true,
                },
            },
        )])
    };
    assert_eq!(
        fold::book_of(positions.clone(), Carry::Hours).expect("book"),
        expected(0)
    );
    assert_eq!(
        fold::book_of(positions, Carry::OpeningUnits).expect("book"),
        expected(40_000_000)
    );
}

#[test]
fn a_hand_over_is_recorded_with_its_handling() {
    let (supplier, buyer) = (node(1), node(2));
    let site = SiteId::from_bytes([1; 32]);
    let order = OutboundOrderId::Delivery(OrderId::from_bytes([7; 32]));
    let row = MerchantHandlingReceipt {
        site_id: site,
        order,
        feasible_quantity: 4,
        handled_quantity: 4,
        needed_hours: 4,
        used_hours: 4,
    };
    let mut handling = Handling {
        units: BTreeMap::from([(site, UnitId::from_bytes([5; 32]))]),
        rows: BTreeMap::from([(order, (0, &row))]),
    };
    let mut frame = Frame::new(Book::from([(
        supplier,
        Position {
            quantity: 8,
            basis: LaborBasis {
                recorded_micro_hours: 8_000_000,
                unknown_opening: false,
            },
        },
    )]));
    let reference = ReceiptRef::new(LaborReceiptFamily::LocalTransfers, 0);
    let basis = Handoff {
        order,
        site,
        from: supplier,
        to: buyer,
        receiver: buyer,
        qty: 4,
        reference,
    }
    .debit(&mut frame, &mut handling)
    .expect("handed over");
    assert_eq!(basis.recorded_micro_hours, 8_000_000);
    assert_eq!(
        frame.handed,
        [Handed {
            receipt: reference,
            from: supplier,
            to: buyer,
            quantity: 4,
            basis,
        }]
    );
}

/// A frame in which site 1 stores 7,586 of every 10,000 hours.
fn mostly_storing() -> Frame {
    Frame::new(Book::new()).storing_as(&[TradeTerms {
        making_bps: Some(7_586),
        sells_a_service: true,
        pay: vec![],
        sites: vec![SiteId::from_bytes([1; 32])],
    }])
}

#[test]
fn hours_that_store_nothing_are_given_and_reach_no_good() {
    let mut frame = mostly_storing();
    let (here, elsewhere) = (node(1), node(2));
    let stored = frame
        .direct(work(1), here, 10_000, receipt())
        .expect("posted");
    let whole = frame
        .direct(work(2), elsewhere, 10_000, receipt())
        .expect("posted");
    assert_eq!(stored.recorded_micro_hours, 7_586 * MICROS_PER_HOUR);
    assert_eq!(whole.recorded_micro_hours, 10_000 * MICROS_PER_HOUR);
    assert_eq!(frame.direct_micro_hours, 20_000 * MICROS_PER_HOUR);
    assert_eq!(frame.released_micro_hours, 2_414 * MICROS_PER_HOUR);
    let sink = LaborNode::sink(LaborDisposition::StoresNothing);
    let edges: Vec<_> = frame
        .edges
        .iter()
        .map(|edge| (edge.source, edge.destination, edge.quantity))
        .collect();
    assert_eq!(
        edges,
        [
            (work(1), here, 7_586),
            (work(1), sink, 2_414),
            (work(2), elsewhere, 10_000),
        ]
    );
}

#[test]
fn hours_that_store_nothing_are_whole_hours_and_never_more_than_their_share() {
    for (hours, lost) in [
        (0, 0),
        (4, 0),
        (5, 1),
        (u64::MAX, 4_453_044_019_393_485_759),
    ] {
        let mut frame = mostly_storing();
        let stored = frame
            .direct(work(1), node(1), hours, receipt())
            .expect("posted");
        assert_eq!(
            frame.released_micro_hours,
            lost * MICROS_PER_HOUR,
            "{hours}"
        );
        assert_eq!(
            stored.recorded_micro_hours,
            (u128::from(hours) - lost) * MICROS_PER_HOUR
        );
    }
}

#[test]
fn hours_that_enter_no_good_end_at_the_workplace_for_each_kind_of_work() {
    for family in [
        LaborReceiptFamily::Production,
        LaborReceiptFamily::Handling,
        LaborReceiptFamily::Maintenance,
        LaborReceiptFamily::Installation,
        LaborReceiptFamily::Aid,
    ] {
        let mut frame = mostly_storing();
        let stored = frame
            .direct(work(1), node(1), 5, ReceiptRef::new(family, 0))
            .expect("the workplace gives five hours");
        let sink = LaborNode::sink(LaborDisposition::StoresNothing);
        assert_eq!(stored.recorded_micro_hours, 4 * MICROS_PER_HOUR);
        assert_eq!(frame.released_micro_hours, MICROS_PER_HOUR);
        assert_eq!(
            crate::loss_place(work(1), sink, family),
            Some(crate::LossPlace::AtSource)
        );
        assert_eq!(crate::loss_place(node(1), sink, family), None);
    }
}

#[test]
fn every_site_of_a_zero_share_trade_releases_all_hours_but_public_provision_keeps_them() {
    let trade = |making_bps, sites: &[u8]| TradeTerms {
        making_bps,
        sells_a_service: false,
        pay: vec![],
        sites: sites
            .iter()
            .map(|id| SiteId::from_bytes([*id; 32]))
            .collect(),
    };
    let mut frame = Frame::new(Book::new()).storing_as(&[
        trade(Some(0), &[1, 2]),
        trade(None, &[3]),
        trade(Some(TradeTerms::WHOLE_BPS), &[4]),
    ]);
    for (site, kept) in [(1, 0), (2, 0), (3, 5), (4, 5)] {
        let stored = frame
            .direct(work(site), node(site), 5, receipt())
            .expect("five hours given");
        assert_eq!(stored.recorded_micro_hours, kept * MICROS_PER_HOUR);
    }
    assert_eq!(frame.direct_micro_hours, 20 * MICROS_PER_HOUR);
    assert_eq!(frame.released_micro_hours, 10 * MICROS_PER_HOUR);
}
