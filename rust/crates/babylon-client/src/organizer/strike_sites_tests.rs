//! Where to strike (ADR349): the board opens the forecast of a call at each workplace where our
//! members work, its rows draft a call at the workplace picked, a workplace with no member of
//! ours is refused, the full view adds the inputs and rules, and a forecast the view does not
//! carry is not known and never zero.
use super::super::super::{tests, ActionButton, OrganizerAction, TextPart};
use crate::navigation::{support, GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::organizer::{
    presentation, strike_sites, workspace, OrganizerClient, OrganizerInspector,
};
use babylon_persistence::runtime_session::{OrganizerChoice, OrganizerStrikeNotice};
use babylon_practice_contract::{
    OrganizerRefusal, OrganizerStrikeAskForecast, OrganizerStrikeCall, OrganizerStrikeForecast,
    OrganizerStrikeTerms,
};
use bevy::prelude::*;

const SITES: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::StrikeSites);

/// Our own workplace's terms, as the forecast names them.
const OWN: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [11; 32],
    unit_id: [12; 32],
};

/// Another workplace where the roster holds a slice.
const ELSEWHERE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x15; 32],
    unit_id: [12; 32],
};

/// A workplace where no member of ours works.
const NOWHERE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x77; 32],
    unit_id: [12; 32],
};

fn ask(
    asked_steps: u16,
    periods_needed: Option<u32>,
    out: (u32, u32),
    wins_after: Option<u32>,
) -> OrganizerStrikeAskForecast {
    OrganizerStrikeAskForecast {
        asked_steps,
        year_of_ask_micros: i128::from(asked_steps) * 1_040_000_000,
        periods_needed,
        out_without_fund: out.0,
        out_with_fund: out.1,
        wins_after,
    }
}

/// The food plant: the employer loses $380 a period of stoppage against $1,000 of strikers' pay,
/// so no ask wins.
fn losing() -> OrganizerStrikeForecast {
    OrganizerStrikeForecast {
        workplace: OWN,
        rate_micros_per_hour: 25_000_000,
        hours: 40,
        strikers_pay_micros: 1_000_000_000,
        lost_profit_micros: 380_000_000,
        unstruck_periods: 13,
        employer_count_micros: 0,
        asks: vec![
            ask(1, Some(3), (1, 2), None),
            ask(4, Some(11), (2, 4), None),
        ],
    }
}

/// Another workplace: the employer loses $3,000 a period against $1,000 of strikers' pay, so
/// four steps win after the second period out.
fn winning() -> OrganizerStrikeForecast {
    OrganizerStrikeForecast {
        workplace: ELSEWHERE,
        rate_micros_per_hour: 20_000_000,
        hours: 50,
        strikers_pay_micros: 1_000_000_000,
        lost_profit_micros: 3_000_000_000,
        unstruck_periods: 1,
        employer_count_micros: 125_000_000,
        asks: vec![
            ask(1, Some(1), (1, 2), Some(1)),
            ask(4, Some(2), (2, 3), Some(2)),
        ],
    }
}

fn notice(call: Option<OrganizerStrikeCall>) -> OrganizerStrikeNotice {
    OrganizerStrikeNotice {
        call,
        pay: None,
        fund: None,
    }
}

/// The admitted fixture at its live period 3, with `strike` on its view, `elsewhere` as the other
/// workplaces where we may call and `forecast` as the world's forecast.
fn fixture(
    strike: Option<OrganizerStrikeNotice>,
    elsewhere: Vec<OrganizerStrikeTerms>,
    forecast: Vec<OrganizerStrikeForecast>,
) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.strike = strike;
        view.other_strike_workplaces = elsewhere;
        view.strike_forecast = forecast;
    }
    app.update();
    app.update();
    app
}

fn both() -> App {
    fixture(
        Some(notice(None)),
        vec![ELSEWHERE],
        vec![losing(), winning()],
    )
}

/// The app showing only what the player knows. The scene fixture leaves a request in flight
/// once its perspective changes, so only a test that drafts nothing reads it so.
fn as_player(mut app: App) -> App {
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.update();
    app.update();
    app
}

fn act(app: &mut App, action: OrganizerAction) {
    app.world_mut().write_message(action);
    app.update();
    app.update();
}

fn reading(app: &App, view_shown: Perspective, god_mode: GodMode) -> String {
    strike_sites::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        view_shown,
        god_mode,
    )
}

fn known(app: &App) -> String {
    reading(app, Perspective::PlayerKnowledge, GodMode::Off)
}

fn painted(app: &mut App, part: fn(&TextPart) -> bool) -> String {
    let world = app.world_mut();
    world
        .query::<(&TextPart, &Text)>()
        .iter(world)
        .find_map(|(found, text)| part(found).then(|| text.0.clone()))
        .expect("the workspace has the text part")
}

fn button_display(app: &mut App, action: OrganizerAction) -> Option<Display> {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .find_map(|(button, node)| (button.0 == action).then_some(node.display))
}

fn assert_lines(text: &str, lines: &[&str]) {
    for line in lines {
        assert!(
            text.lines().any(|found| found == *line),
            "{line:?} is missing: {text}"
        );
    }
}

fn call(asked_steps: u16, workplace: Option<OrganizerStrikeTerms>) -> OrganizerChoice {
    OrganizerChoice::CallStrike {
        asked_steps,
        workplace,
    }
}

#[test]
fn the_board_opens_where_to_strike_with_the_forecast_at_each_workplace_of_our_members() {
    let mut app = as_player(both());
    assert_eq!(button_display(&mut app, SITES), Some(Display::Flex));
    act(&mut app, SITES);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::StrikeSites
    );
    assert_eq!(
        painted(&mut app, |part| matches!(part, TextPart::InspectorTitle)),
        "Where to strike"
    );
    let body = painted(&mut app, |part| matches!(part, TextPart::InspectorBody));
    assert_eq!(
        body,
        known(&app),
        "the player's view paints the known reading"
    );
    assert!(
        body.starts_with("Where do we call a stoppage, and would it win?\n"),
        "the reading opens with its question: {body}"
    );
    assert_lines(
        &body,
        &[
            "Fixture workplace · our workplace",
            "W, the strikers' pay · $1,000.00 a period: 40 hours on the rolls at $25.00 an hour",
            "L, the employer's loss · $380.00 a period with every waged hour there withheld",
            "L against W · the employer loses $0.38 for each $1 of pay the strikers give up",
            "Ask 2.5% (1 step) · the employer gives way after 3 periods of full stoppage · its households stay out 1 period with no strike pay, 2 periods with our fund · LOSES",
            "Another workplace of our members (site 15151515)",
            "L against W · the employer loses $3.00 for each $1 of pay the strikers give up",
            "Ask 10% (4 steps) · the employer gives way after 2 periods of full stoppage · its households stay out 2 periods with no strike pay, 3 periods with our fund · WINS after 2 periods",
            "5. It looks one year ahead, the year the households and the employer count within.",
        ],
    );
    assert!(
        !body.contains("RULES · FULL VIEW") && !body.contains("Read from ·"),
        "the known view shows the forecast without its inputs: {body}"
    );
}

#[test]
fn the_full_view_adds_what_each_figure_is_read_from_and_the_rules() {
    let app = both();
    let full = reading(&app, Perspective::FullObserver, GodMode::On);
    assert_lines(
        &full,
        &[
            "Read from · the mean profit of 13 unstruck periods; stoppages there have cost the employer $0.00 within the year",
            "Read from · the mean profit of 1 unstruck period; stoppages there have cost the employer $125.00 within the year",
            "Ask 10% (4 steps) · the employer gives way after 2 periods of full stoppage · its households stay out 2 periods with no strike pay, 3 periods with our fund · WINS after 2 periods · a year of the ask: $4,160.00",
            "RULES · FULL VIEW",
        ],
    );
    // The player's own view keeps to what the organization knows, whatever god mode allows.
    assert_eq!(
        reading(&app, Perspective::PlayerKnowledge, GodMode::On),
        known(&app)
    );
    assert_eq!(
        reading(&app, Perspective::FullObserver, GodMode::Off),
        known(&app)
    );
}

#[test]
fn a_row_drafts_a_call_at_the_workplace_picked_and_the_card_names_it() {
    let mut app = both();
    act(&mut app, SITES);
    let shown = strike_sites::shown_calls(app.world_mut());
    for workplace in [None, Some(ELSEWHERE)] {
        for steps in [1, 4, babylon_practice_contract::ORGANIZER_MAX_ASKED_STEPS] {
            assert!(shown.contains(&call(steps, workplace)), "{shown:?}");
        }
    }
    let elsewhere = OrganizerAction::Choose(call(4, Some(ELSEWHERE)));
    assert_eq!(button_display(&mut app, elsewhere), Some(Display::Flex));
    act(&mut app, elsewhere);
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(client.choice(), call(4, Some(ELSEWHERE)));
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed,
        "drafting the call returns to the board, where it is reviewed like any ruling"
    );
    let view = client.view.as_ref().expect("fixture status");
    let terms = presentation::approach(view, call(4, Some(ELSEWHERE)));
    assert!(
        terms.contains(
            "Target: Another workplace of our members (site 15151515) · everyone who works there"
        ),
        "{terms}"
    );
    assert!(
        !terms.contains("for your own households"),
        "a call elsewhere is not money to our own households: {terms}"
    );
}

#[test]
fn a_call_at_a_workplace_where_no_member_works_is_refused() {
    let app = both();
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    assert_eq!(
        workspace::strike_refusal(view, call(1, Some(NOWHERE))),
        Some(OrganizerRefusal::StrikeWorkplaceWithoutMembers)
    );
    assert_eq!(
        workspace::strike_refusal(view, call(1, Some(ELSEWHERE))),
        None
    );
    assert_eq!(workspace::strike_refusal(view, call(1, None)), None);

    // One call stands at a time, wherever it stands, and the reading says where it is.
    let app = fixture(
        Some(notice(Some(OrganizerStrikeCall {
            asked_steps: 4,
            called_period: 2,
            workplace: Some(ELSEWHERE),
        }))),
        vec![ELSEWHERE],
        vec![losing(), winning()],
    );
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    assert_eq!(
        workspace::strike_refusal(view, call(1, None)),
        Some(OrganizerRefusal::StrikeAlreadyCalled)
    );
    assert_lines(
        &known(&app),
        &["A call stands at Another workplace of our members (site 15151515) since period 2. Withdraw it before calling anywhere else: one call stands at a time."],
    );
}

#[test]
fn a_forecast_the_view_does_not_carry_is_not_known_and_never_zero() {
    let app = fixture(Some(notice(None)), Vec::new(), Vec::new());
    let body = known(&app);
    assert_lines(
        &body,
        &["The forecast · not known. It is read from the receipts of the period that closed, and the world disclosed none for this period. Before the first close there is none."],
    );
    assert!(!body.contains("$0"), "{body}");

    // A workplace the view lists with no forecast row of its own says so.
    let app = fixture(Some(notice(None)), vec![ELSEWHERE], vec![losing()]);
    assert_lines(
        &known(&app),
        &[
            "Another workplace of our members (site 15151515)",
            "The forecast · not known. The world disclosed none here: nobody there was paid a wage in the period that closed.",
        ],
    );
}

#[test]
fn a_campaign_that_offers_no_call_has_nowhere_to_strike() {
    let mut app = fixture(None, Vec::new(), Vec::new());
    assert_eq!(button_display(&mut app, SITES), Some(Display::None));
    act(&mut app, SITES);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed
    );
    assert_eq!(
        known(&app),
        "This campaign offers no call of a stoppage, so there is nowhere to strike."
    );
    assert_eq!(strike_sites::shown_calls(app.world_mut()), Vec::new());
}
