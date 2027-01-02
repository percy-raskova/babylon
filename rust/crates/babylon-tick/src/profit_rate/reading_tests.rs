//! The reading's identities on hand-made edges and books, and one idle period of the doubled world.

use super::{Flow, PeriodRecords, ProfitRateError, ProfitRateReading};
use crate::profit_rate::recipe_hours::Holders;
use crate::profit_rate::SiteKind;
use babylon_circuit_worlds::{doubled, Kind, Place, Workplace, World};
use babylon_material_circuit::{
    EquipmentCohortId, FinalDemandPrincipalId, GoodId, InstallationId, MaterialCircuitState,
    ProcessId, SiteId, UnitId,
};
use babylon_recorded_labor::{
    Book, Carry, Frame, LaborBasis, LaborDisposition, LaborEdge, LaborNode, LaborReceiptFamily,
    PeriodView, Position, ReceiptRef, ReceiptView,
};
use std::collections::BTreeMap;

const HOUR: u128 = 1_000_000;

fn site(byte: u8) -> SiteId {
    SiteId::from_bytes([byte; 32])
}

fn process(byte: u8) -> ProcessId {
    ProcessId::from_bytes([byte; 32])
}

fn stock(at: u8, good: u8) -> LaborNode {
    LaborNode::site(
        site(at),
        GoodId::from_bytes([good; 32]),
        UnitId::from_bytes([9; 32]),
    )
}

fn work(at: u8) -> LaborNode {
    LaborNode::work(site(at), UnitId::from_bytes([8; 32]))
}

fn edge(
    source: LaborNode,
    destination: LaborNode,
    hours: u128,
    family: LaborReceiptFamily,
) -> LaborEdge {
    LaborEdge {
        source,
        destination,
        quantity: 1,
        basis: LaborBasis {
            recorded_micro_hours: hours,
            unknown_opening: false,
        },
        receipt: ReceiptRef::new(family, 0),
    }
}

/// Site 1 runs process 11; site 2 runs process 12 and maintains process 11; site 3 is a merchant.
fn process_sites() -> BTreeMap<ProcessId, SiteId> {
    BTreeMap::from([(process(11), site(1)), (process(12), site(2))])
}

#[test]
fn the_edges_give_living_labour_handling_and_constant_capital_by_site() {
    use LaborReceiptFamily::{Handling, Installation, Maintenance, Production};
    let make = LaborNode::process(process(11));
    let upkeep = LaborNode::maintenance(process(11));
    let edges = [
        edge(work(1), make, 10 * HOUR, Production),
        edge(work(2), upkeep, 2 * HOUR, Maintenance),
        edge(
            work(1),
            LaborNode::installation(InstallationId::from_bytes([7; 32])),
            HOUR,
            Installation,
        ),
        edge(work(3), stock(4, 1), 3 * HOUR, Handling),
        edge(stock(1, 1), make, 5 * HOUR, Production),
        edge(
            LaborNode::equipment(EquipmentCohortId::from_bytes([6; 32])),
            make,
            HOUR,
            Production,
        ),
        edge(upkeep, make, 2 * HOUR, Maintenance),
        // An output, the spare parts into maintenance and a machine into an installation are no flow of c.
        edge(make, stock(1, 2), 18 * HOUR, Production),
        edge(stock(2, 5), upkeep, 4 * HOUR, Maintenance),
        edge(
            stock(1, 3),
            LaborNode::installation(InstallationId::from_bytes([7; 32])),
            40 * HOUR,
            Installation,
        ),
    ];
    let read = super::flows(&edges, &process_sites()).expect("every edge reads");
    assert_eq!(
        read[&site(1)],
        Flow {
            living: 11 * HOUR,
            handling: 0,
            constant: 8 * HOUR
        }
    );
    assert_eq!(
        read[&site(2)],
        Flow {
            living: 2 * HOUR,
            handling: 0,
            constant: 0
        }
    );
    assert_eq!(
        read[&site(3)],
        Flow {
            living: 0,
            handling: 3 * HOUR,
            constant: 0
        }
    );
    let total_work: u128 = read.values().map(|f| f.living + f.handling).sum();
    assert_eq!(total_work, 16 * HOUR, "every hour worked is read once");
}

#[test]
fn work_posted_anywhere_else_refuses() {
    let sink = LaborNode::sink(LaborDisposition::FinalDemandOutlay);
    let edges = [edge(work(1), sink, HOUR, LaborReceiptFamily::Production)];
    assert_eq!(
        super::flows(&edges, &process_sites()),
        Err(ProfitRateError::UnexpectedWork(sink))
    );
    let edges = [edge(
        stock(1, 1),
        LaborNode::process(process(99)),
        HOUR,
        LaborReceiptFamily::Production,
    )];
    assert_eq!(
        super::flows(&edges, &process_sites()),
        Err(ProfitRateError::UnknownProcess(process(99)))
    );
}

#[test]
fn v_is_shared_out_by_wages_and_none_of_it_is_lost() {
    let wages = BTreeMap::from([(site(1), 300), (site(2), 100)]);
    let (shares, rest) = super::share_out(1_000_001, &wages, 500).expect("shares");
    assert_eq!(shares[&site(1)], 600_000);
    assert_eq!(shares[&site(2)], 200_000);
    assert_eq!(
        rest, 200_001,
        "the share of employers that are not sites, and the rounding"
    );
    assert_eq!(shares.values().sum::<u128>() + rest, 1_000_001);
}

#[test]
fn with_no_wages_no_site_gets_v() {
    let (shares, rest) = super::share_out(7 * HOUR, &BTreeMap::new(), 0).expect("shares");
    assert!(shares.is_empty());
    assert_eq!(rest, 7 * HOUR);
    let (shares, rest) = super::share_out(0, &BTreeMap::from([(site(1), 0)]), 0).expect("shares");
    assert!(shares.is_empty());
    assert_eq!(rest, 0);
}

fn position(quantity: u64, hours: u128) -> Position {
    Position {
        quantity,
        basis: LaborBasis {
            recorded_micro_hours: hours,
            unknown_opening: true,
        },
    }
}

fn holders() -> Holders {
    Holders::of(&doubled::opening_state().expect("the scene's opening"))
}

#[test]
fn capital_advanced_is_the_sites_own_and_not_the_households() {
    let household = LaborNode::household(
        FinalDemandPrincipalId::from_bytes([5; 32]),
        GoodId::from_bytes([1; 32]),
        UnitId::from_bytes([9; 32]),
    );
    let book = Book::from([
        (stock(1, 1), position(10, 20 * HOUR)),
        (stock(1, 2), position(1, HOUR)),
        (LaborNode::maintenance(process(11)), position(3, 6 * HOUR)),
        (household, position(4, 100 * HOUR)),
    ]);
    let read = super::held(&book, &holders(), &process_sites()).expect("held");
    assert_eq!(
        read[&site(1)],
        27 * HOUR,
        "its stock and its process's maintenance"
    );
    assert_eq!(read.len(), 1, "households hold no capital");
}

/// One period of site 1: half its opening stock and 10 hours of work make its output.
fn produce(frame: &mut Frame) {
    let make = LaborNode::process(process(11));
    let receipt = ReceiptRef::new(LaborReceiptFamily::Production, 0);
    let input = frame.take(stock(1, 1), 5).expect("the input");
    let hours = frame.direct(work(1), make, 10, receipt).expect("the work");
    frame
        .credit(stock(1, 2), 5, input.add(hours).expect("adds"))
        .expect("the output");
}

fn share(estimate: &Book, recorded: &Book) -> (u128, u128) {
    let estimate = super::held(estimate, &holders(), &process_sites()).expect("held")[&site(1)];
    let recorded = super::held(recorded, &holders(), &process_sites()).expect("held")[&site(1)];
    (estimate - recorded, estimate)
}

#[test]
fn the_share_resting_on_the_opening_estimate_shrinks_as_the_stock_is_used() {
    let opening = Book::from([(stock(1, 1), position(10, 20 * HOUR))]);
    let mut estimate = Frame::carrying(opening, Carry::Hours);
    let mut recorded = Frame::carrying(Book::from([(stock(1, 1), position(10, 0))]), Carry::Hours);
    let (rest, all) = share(&estimate.book, &recorded.book);
    assert_eq!(
        (rest, all),
        (20 * HOUR, 20 * HOUR),
        "at the opening, all of it"
    );
    produce(&mut estimate);
    produce(&mut recorded);
    let (rest, all) = share(&estimate.book, &recorded.book);
    assert_eq!(
        (rest, all),
        (20 * HOUR, 30 * HOUR),
        "two thirds after one period"
    );
    produce(&mut estimate);
    produce(&mut recorded);
    let (rest, all) = share(&estimate.book, &recorded.book);
    assert_eq!((rest, all), (20 * HOUR, 40 * HOUR), "a half after two");
}

fn idle_view<'a>(
    before: &'a MaterialCircuitState,
    after: &'a MaterialCircuitState,
) -> PeriodView<'a> {
    PeriodView {
        period: before.period,
        before,
        after,
        receipts: ReceiptView {
            aid: &[],
            collections: &[],
            agency: &[],
            installation: &[],
            equipment_wear: &[],
            maintenance: None,
            production: &[],
            adjustments: &[],
            dispatches: &[],
            losses: &[],
            arrivals: &[],
            handling: &[],
            local_fulfillments: &[],
            local_transfers: &[],
            procurement: &[],
            service_outputs: &[],
            service_performance: &[],
            household_services: &[],
            household_wants: &[],
            household_consumption: &[],
            common_harvests: Vec::new(),
        },
    }
}

#[test]
fn an_idle_period_of_the_doubled_world_moves_no_hours() {
    let figures = World::scene().opening_figures();
    let catalog = doubled::catalog(&figures).expect("the scene's catalog");
    let before = doubled::opening_state().expect("the scene's opening");
    let mut reading = ProfitRateReading::open(&catalog, &before).expect("the reading opens");
    assert!(
        reading.opening_estimate() > 0,
        "the opening stock is valued"
    );
    let farm = Workplace {
        place: Place::ALL[0],
        kind: Kind::Farm,
    };
    assert_eq!(reading.kind_of(farm.site_id()), SiteKind::Producing);
    let mut after = before.clone();
    after.period += 1;
    let read = reading
        .close_records(
            &catalog,
            &PeriodRecords {
                view: idle_view(&before, &after),
                money_transfers: &[],
                wage_accruals: &[],
            },
        )
        .expect("an idle period reads");
    assert_eq!(read.period, before.period);
    assert_eq!(
        read.closing_estimate,
        reading.opening_estimate(),
        "nothing used, nothing added"
    );
    assert_eq!(
        read.closing_recorded, 0,
        "the recorded book has no hours yet"
    );
    let mut capital = 0;
    for row in read.sites.values() {
        assert_eq!(row.hours.living, 0);
        assert_eq!(row.hours.constant_used, 0);
        assert_eq!(row.hours.variable, 0);
        assert_eq!(row.hours.surplus(), Some(0));
        assert_eq!(row.hours.rate_of_surplus_value(), None, "no v, no rate");
        assert_eq!(row.hours.capital_advanced_recorded, 0);
        capital += row.hours.capital_advanced;
    }
    assert!(capital > 0, "the sites hold their opening stock");
    assert!(
        capital <= read.closing_estimate,
        "households' stock is no site's capital"
    );
    let mut next = after.clone();
    next.period += 1;
    let again = reading
        .close_records(
            &catalog,
            &PeriodRecords {
                view: idle_view(&after, &next),
                money_transfers: &[],
                wage_accruals: &[],
            },
        )
        .expect("the books carry to the next period");
    assert_eq!(again.closing_estimate, read.closing_estimate);
}
