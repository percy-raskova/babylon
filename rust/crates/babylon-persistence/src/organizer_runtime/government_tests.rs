//! The county's government on the organizer's snapshot and on the full view (ADR364; elections and
//! government design F.3 steps 6 and 14): on the captured national campaign, with the Commission's
//! terms given as a fixture, since the shipped world captures none.

use babylon_practice_contract::{
    CountyElectionCalendar, CountyGovernmentTerms, GOVERNMENT_OPENING,
};

use super::{county_review_tests, OrganizerSnapshot};
use crate::economic_catalog::NationalOpponent;
use crate::national_economy::government::{
    self, GovernmentKnowledge, GovernmentReader, Known, NotHeld,
};

/// The incumbents of the fixture's Commission.
const INCUMBENTS: u64 = 900_900;

pub(super) fn terms() -> CountyGovernmentTerms {
    CountyGovernmentTerms {
        county: *b"26163",
        terms: babylon_practice_contract::wayne_county_commission_terms(),
        calendar: CountyElectionCalendar::new(GOVERNMENT_OPENING, 2024, 4)
            .expect("the Commission's calendar"),
        incumbents: INCUMBENTS,
        filing_fee_micros: babylon_practice_contract::MICHIGAN_COUNTY_FILING_FEE_MICROS,
        parties: None,
    }
}

#[test]
fn the_organizers_snapshot_holds_the_government_as_the_organization_knows_it() {
    let session =
        county_review_tests::session("county-government-snapshot", NationalOpponent::CityPd);
    let register = session.material();
    let mut snapshot =
        super::captured_organizer_snapshot(session.catalog(), register, None, session.duration())
            .expect("the organizer's snapshot");
    assert_eq!(snapshot.government, None, "a snapshot alone names no terms");
    super::disclose_government(&mut snapshot, session.catalog(), register, None)
        .expect("a game without the Commission discloses nothing");
    assert_eq!(snapshot.government, None);

    super::disclose_government(&mut snapshot, session.catalog(), register, Some(&terms()))
        .expect("the government discloses");
    let page = snapshot.government.as_ref().expect("the Commission's page");
    let organizer = register.organizer_config().expect("the organizer");
    assert_eq!(page.knowledge, GovernmentKnowledge::KnownOnly);
    assert_eq!(page.organization, Some(organizer.controlled_actor_id));
    assert_eq!(page.body.seats.len(), 15);
    assert_eq!(page.held_by, Some(INCUMBENTS));
    assert_eq!(
        page.ledger,
        Known::NotHeld(NotHeld::CountyLedger),
        "without a seat the county's ledger is refused by name"
    );
    assert!(page
        .law
        .iter()
        .any(|line| line.row.lever == babylon_practice_contract::Lever::LocalLabourPreemption));
    assert_eq!(
        page.campaign,
        register
            .organizer_state()
            .and_then(|state| state.election.clone()),
        "its own election book"
    );

    let wire = serde_json::to_vec(&snapshot).expect("the snapshot serializes");
    let back: OrganizerSnapshot = serde_json::from_slice(&wire).expect("the snapshot reads back");
    assert_eq!(back.government, snapshot.government);
}

#[test]
fn the_full_view_opens_the_countys_ledger_as_its_account_stands() {
    let session = county_review_tests::session("county-government-full", NationalOpponent::CityPd);
    let register = session.material();
    let page = government::read_page(
        session.catalog(),
        register,
        &terms(),
        &GovernmentReader::Full,
    )
    .expect("the page reads")
    .expect("the world has the county's section");
    assert_eq!(page.knowledge, GovernmentKnowledge::Full);
    let ledger = page.ledger.get().expect("god mode holds the ledger");
    let projection = super::county_review::projection(
        session.catalog(),
        register,
        register.organizer_journal().expect("the journal"),
    )
    .expect("the county projects")
    .expect("the county's section");
    assert_eq!(ledger.cash_micros, projection.cash_micros);
    assert_eq!(
        ledger.spending_limit_micros,
        projection.spending_limit_micros
    );
    assert_eq!(ledger.lines, projection.ledger);
    assert_eq!(ledger.debt, projection.debt);
}
