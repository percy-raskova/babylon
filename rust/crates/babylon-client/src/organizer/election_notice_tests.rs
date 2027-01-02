//! The Election notice (ADR364; elections and government design G.3): a count that is news pauses
//! play and opens the notice once; the notice opens each seat's count on its rows, names each
//! line's nominee after a primary, and names a row the organization does not know as not known.
use super::super::super::OrganizerAction;
use super::campaign_tests::{self, LIVE};
use crate::navigation::{support, GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::organizer::{election_notice, election_page, OrganizerClient, OrganizerInspector};
use babylon_persistence::national_economy::government::{CountyGovernmentPage, GeneralPage, Known};
use babylon_persistence::runtime_session::RuntimeSessionRequest;
use babylon_practice_contract::{Nominee, OrganizerElectionBook, PartyLine};
use bevy::prelude::App;

fn news_page() -> CountyGovernmentPage {
    campaign_tests::page(
        Some(&campaign_tests::at_the_primary(LIVE)),
        OrganizerElectionBook::default(),
        &campaign_tests::known(),
    )
}

/// Every word of the page's head.
fn head(app: &App) -> String {
    election_page::shown(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .expect("a count is news")
    .words()
}

#[test]
fn a_count_is_new_once_in_the_period_it_is_news() {
    let news = news_page();
    assert!(election_notice::is_new(None, Some(&news), LIVE));
    assert!(
        !election_notice::is_new(Some(&news), Some(&news), LIVE),
        "the page already read held the news"
    );
    let not_yet = campaign_tests::page(
        Some(&campaign_tests::at_the_primary(LIVE + 1)),
        OrganizerElectionBook::default(),
        &campaign_tests::known(),
    );
    assert!(
        !election_notice::is_new(None, Some(&not_yet), LIVE),
        "a count before its news is not news"
    );
}

#[test]
fn a_status_whose_count_is_news_pauses_play_and_says_so() {
    let (mut client, mut session, request, mut snapshot) =
        crate::organizer::tests::status_fixture();
    let RuntimeSessionRequest::OrganizerStatus { request_id, .. } = request else {
        panic!("status request")
    };
    let page = news_page();
    snapshot.government = Some(page.clone());
    session.playing = true;
    client
        .status(request_id, snapshot, &mut session)
        .expect("the status installs");
    assert!(!session.playing, "the count's news pauses play");
    assert_eq!(
        client.message,
        "Play paused: We lost the primary for seat 1."
    );
    assert_eq!(election_notice::pause_message(Some(&page)), client.message);
}

#[test]
fn the_notice_opens_once_on_each_seat_s_rows_and_the_nominees() {
    let mut app = campaign_tests::fixture(Some(news_page()));
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.update();
    app.update();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Election,
        "the news opens the notice"
    );
    let body = election_notice::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        Perspective::PlayerKnowledge,
        GodMode::Off,
    );
    let head = head(&app);
    for told in [
        "We lost the primary for seat 1.",
        "We lost the larger party's primary for seat 1, 40 votes to 70.",
    ] {
        assert!(head.contains(told), "{told:?} is missing: {head}");
    }
    assert!(body.starts_with("The count, row by row"), "{body}");
    for line in [
        "Totals · the incumbents on the larger party's line · 70 votes · us on the larger party's line · 40 votes",
        "Won by the incumbents",
        "Nominees · seat 1 on the larger party's line: the incumbents",
        "  1 row of the district not known: a row of the count is not held: the organization has not contacted this position, nor reached or investigated it at its workplace",
    ] {
        assert!(body.lines().any(|found| found == line), "{line:?} is missing: {body}");
    }
    assert!(
        body.contains("100 households · 10 kept what they have · 30 switched to the slate that reached them · 5 would have voted and had no hour left · 55 stayed home · 65 never reached by any slate"),
        "{body}"
    );
    app.world_mut()
        .write_message(OrganizerAction::CloseInspector);
    app.update();
    app.update();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed,
        "a notice the player closes stays closed"
    );
}

/// The result comes before the tables that explain it.
#[test]
fn the_notice_says_first_whether_we_won_our_seat_and_when_we_take_it() {
    let mut page = news_page();
    let mut contest = page
        .primary
        .take()
        .expect("the fixture's primary")
        .contests
        .remove(0);
    contest.primary = None;
    let ours = page.organization.expect("our organization");
    let Known::Held(totals) = &mut contest.totals else {
        panic!("the totals are public")
    };
    totals.winner = ours;
    for slate in &mut totals.slates {
        slate.votes = if slate.organization == ours { 4_757 } else { 0 };
    }
    page.general = Some(GeneralPage {
        election_year: 2028,
        counted_period: LIVE - 1,
        news_period: LIVE,
        seated_period: LIVE + 1,
        contests: vec![contest],
        unopposed: Known::Held(Vec::new()),
    });
    let head = head(&campaign_tests::fixture(Some(page)));
    for told in [
        "We won seat 1 on the county commission.".to_owned(),
        "1 Ours 4,757\nto 0".into(),
        format!("From period {} we hold 1 of the 15 seats.", LIVE + 1),
    ] {
        assert!(head.contains(&told), "{told:?} is missing: {head}");
    }
}

/// A primary with one slate counts nothing, so the notice itself tells us that we are on the ballot.
#[test]
fn the_notice_says_that_nobody_ran_against_us_in_the_primary() {
    let mut page = news_page();
    let ours = page.organization.expect("our organization");
    let primary = page.primary.as_mut().expect("the fixture's primary");
    primary.contests.clear();
    primary.nominees = Known::Held(vec![Nominee {
        seat: 1,
        line: PartyLine::SmallerParty,
        organization: ours,
    }]);
    let head = head(&campaign_tests::fixture(Some(page)));
    for told in [
        "We're on the ballot for 1 seat.",
        "Nobody ran against us in the smaller party's primary for seat 1.",
        "We stand for seat 1.",
    ] {
        assert!(head.contains(told), "{told:?} is missing: {head}");
    }
}
