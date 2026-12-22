//! The Election notice (ADR364; elections and government design G.3): a count that is news pauses
//! play and opens the notice once; the notice opens each seat's count on its rows, names each
//! line's nominee after a primary, and names a row the organization does not know as not known.
use super::super::super::OrganizerAction;
use super::campaign_tests::{self, LIVE};
use crate::navigation::{support, GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::organizer::{election_notice, OrganizerClient, OrganizerInspector};
use babylon_persistence::national_economy::government::CountyGovernmentPage;
use babylon_persistence::runtime_session::RuntimeSessionRequest;
use babylon_practice_contract::OrganizerElectionBook;

fn news_page() -> CountyGovernmentPage {
    campaign_tests::page(
        Some(&campaign_tests::at_the_primary(LIVE)),
        OrganizerElectionBook::default(),
        &campaign_tests::known(),
    )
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
    snapshot.government = Some(news_page());
    session.playing = true;
    client
        .status(request_id, snapshot, &mut session)
        .expect("the status installs");
    assert!(!session.playing, "the count's news pauses play");
    assert_eq!(client.message, election_notice::pause_message(LIVE));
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
    assert!(body.starts_with(election_notice::QUESTION), "{body}");
    for line in [
        "Totals · organization 900900, which holds the body on the larger party's line · 70 votes · us on the larger party's line · 40 votes",
        "Won by organization 900900, which holds the body",
        "Nominees · seat 1 on the larger party's line: organization 900900, which holds the body",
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
