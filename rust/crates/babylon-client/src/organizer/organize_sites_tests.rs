//! Where to organize (ADR360): the board opens the workplaces of the county where we may organize,
//! with what we know of each; the known view shows the forecast of a call only where we have
//! investigated or have members, the full view everywhere; its cards draft an investigation or a
//! contact at the workplace picked, and an act at a workplace the view does not list is refused.
use super::super::super::{
    tests, ActionButton, KnownWorkplacesRequested, OrganizerAction, TextPart,
};
use crate::class_graph::read;
use crate::dossier;
use crate::glance::named::support as names_there;
use crate::glance::named::Names;
use crate::navigation::{support, GodMode, Perspective, Place};
use crate::observer::ObserverSession;
use crate::organizer::{
    organize_cards, organize_sites, organizing_demand, presentation, strike_sites, workspace,
    workspace_copy, OrganizerClient, OrganizerInspector, OurCounty, OurHomes,
};
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_persistence::runtime_session::{
    OrganizerAllocation, OrganizerChoice, OrganizerPreview, OrganizerStrikeNotice, OrganizerView,
    PeopleThere, RuntimeSessionRequest,
};
use babylon_practice_contract::{
    OrganizationContract, OrganizationMemberId, OrganizerCountyWorkplace, OrganizerInquiry,
    OrganizerInvestigatedWorkplace, OrganizerLearnerNotice, OrganizerMeetingNotice,
    OrganizerOrganizingDemand, OrganizerOutcome, OrganizerPartnerResponse, OrganizerPayCut,
    OrganizerPayCuts, OrganizerReceipt, OrganizerRefusal, OrganizerSliceNotice,
    OrganizerStrikeAskForecast, OrganizerStrikeCall, OrganizerStrikeForecast, OrganizerStrikeTerms,
};
use bevy::prelude::*;
use std::collections::BTreeMap;

const SITES: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::OrganizeSites);

/// Our workplace, where we reinforce instead of organizing at another site.
const HOME: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x11; 32],
    unit_id: [12; 32],
};

/// A workplace of the county we have investigated.
const THERE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x33; 32],
    unit_id: [12; 32],
};

/// A workplace of the county we have not investigated.
const BESIDE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x66; 32],
    unit_id: [12; 32],
};

/// A workplace the campaign did not capture.
const NOWHERE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x77; 32],
    unit_id: [12; 32],
};

fn county() -> Vec<OrganizerCountyWorkplace> {
    vec![
        OrganizerCountyWorkplace {
            workplace: THERE,
            label: "Wayne County: business_services (3)".into(),
        },
        OrganizerCountyWorkplace {
            workplace: BESIDE,
            label: "Wayne County: energy_utilities (5)".into(),
        },
    ]
}

/// One ask's forecast: whether it wins and after how many periods; the rest of the forecast is not
/// read here.
fn ask(asked_steps: u16, wins_after: Option<u32>) -> OrganizerStrikeAskForecast {
    OrganizerStrikeAskForecast {
        asked_steps,
        year_of_ask_micros: 0,
        periods_needed: wins_after,
        struck_without_fund: 0,
        struck_with_fund: 0,
        deciders: Vec::new(),
        periods: Vec::new(),
        wins_after,
    }
}

/// The world's forecast at a workplace: W of $1,000 a period, L of `lost` dollars, and a four-step
/// ask that wins after `wins_after` periods of the call, if it wins.
fn forecast(
    workplace: OrganizerStrikeTerms,
    lost: i128,
    wins_after: Option<u32>,
) -> OrganizerStrikeForecast {
    OrganizerStrikeForecast {
        workplace,
        rate_micros_per_hour: 25_000_000,
        hours: 40,
        strikers_pay_micros: 1_000_000_000,
        lost_profit_micros: lost * 1_000_000,
        lost_usual_profit_micros: lost * 1_000_000,
        finished_goods_bps: None,
        unstruck_periods: 13,
        employer_count_micros: 0,
        asks: vec![ask(1, None), ask(4, wins_after)],
    }
}

/// The admitted fixture at its live period 3, with the county's workplaces, THERE investigated in
/// period 2, and the world's forecast at both.
fn fixture(county: Vec<OrganizerCountyWorkplace>) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.strike = Some(OrganizerStrikeNotice {
            call: None,
            pay: None,
            fund: None,
        });
        view.workplace_label = "Wayne County Food".into();
        view.county_workplaces = county;
        view.investigated_workplaces = vec![OrganizerInvestigatedWorkplace {
            workplace: THERE,
            period: 2,
        }];
        view.county_forecast = vec![forecast(THERE, 1_130, Some(2)), forecast(BESIDE, 550, None)];
    }
    app.update();
    app.update();
    app
}

/// The app showing only what the player knows.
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
    organize_sites::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        view_shown,
        god_mode,
    )
}

fn known(app: &App) -> String {
    reading(app, Perspective::PlayerKnowledge, GodMode::Off)
}

/// The words of the board's cards.
fn cards(app: &App) -> String {
    organize_cards::shown(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .expect("the county has workplaces")
    .words()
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

fn investigate(workplace: OrganizerStrikeTerms) -> OrganizerChoice {
    OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(workplace))
}

fn organize(workplace: OrganizerStrikeTerms) -> OrganizerChoice {
    OrganizerChoice::OrganizeAt { workplace }
}

/// BESIDE's forecast, which the known view keeps until the workplace is investigated.
const BESIDE_LOSS: &str = "the employer loses $0.55 for each $1 of pay the strikers give up";

#[test]
fn a_request_for_the_workplaces_opens_the_ones_we_know_and_says_so_where_there_are_none() {
    for (county, expected) in [
        (
            county(),
            Place::Organizer(OrganizerInspector::OrganizeSites),
        ),
        (Vec::new(), Place::PRODUCTION),
    ] {
        let mut app = as_player(fixture(county));
        support::show(&mut app, Place::MAP);
        app.world_mut().trigger(KnownWorkplacesRequested);
        app.update();
        assert_eq!(support::position(&app).place(), Some(expected));
        assert_eq!(support::refusals(&app), 0);
    }
}

#[test]
fn the_board_opens_where_to_organize_with_what_we_know_of_each_workplace_of_the_county() {
    let mut app = as_player(fixture(county()));
    assert_eq!(button_display(&mut app, SITES), Some(Display::Flex));
    act(&mut app, SITES);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::OrganizeSites
    );
    assert_eq!(
        painted(&mut app, |part| matches!(part, TextPart::InspectorTitle)),
        "Where to organize"
    );
    let body = painted(&mut app, |part| matches!(part, TextPart::InspectorBody));
    assert_eq!(
        body,
        known(&app),
        "the player's view paints the known reading"
    );
    assert!(body.starts_with("WHAT WE KNOW · period 3\n"), "{body}");
    assert_lines(
        &body,
        &[
            "Wayne County: business_services (3)",
            "Our members there · none yet",
            "Investigated · in period 2",
            "The strikers' pay at today's rate · $1,000 a period: 40 hours on the rolls at $25.00 an hour",
            "The employer's loss · $1,130 a period with everyone paid there out; the employer loses $1.13 for each $1 of pay the strikers give up",
            "Its finished goods on hand · none. It makes nothing it can hold, so a stoppage costs it from the first period.",
            "Ask 2.5% (1 step) · LOSES",
            "Ask 10% (4 steps) · WINS after 2 periods",
        ],
    );
    assert_eq!(
        cards(&app),
        "A strike could win at Wayne County: business_services (3). Organize there, and we can call it.\nInvestigating takes 12 of our organizer-hours, and organizing takes 8.\nbusiness_services (3): Can win 10% more pay.\nenergy_utilities (5): We haven't looked into it, so we'd ask for no raise there."
    );
    assert!(
        !body.contains("energy_utilities"),
        "the known view keeps the forecast of a workplace we have not investigated: {body}"
    );
}

#[test]
fn our_workplace_has_a_reading_even_when_idle_and_no_county_actions() {
    let mut app = as_player(fixture(county()));
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.investigated_workplaces.clear();
    }
    assert!(!cards(&app).contains("Wayne County Food"));
    assert!(!known(&app).contains("Nobody was employed"));
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .people_there = vec![PeopleThere {
        workplace: HOME,
        at_work: 0,
        left_out: 0,
        met: 81,
        came_over: 0,
    }];
    for text in [cards(&app), known(&app)] {
        assert!(text.contains("Our workplace · Wayne County Food"), "{text}");
        assert!(
            text.contains("Nobody was employed here at the last close."),
            "{text}"
        );
        assert!(
            text.contains("We met 81 people there in the last year."),
            "{text}"
        );
        assert!(!text.contains("misses nobody"), "{text}");
        assert!(!text.contains(BESIDE_LOSS), "{text}");
    }
    act(&mut app, SITES);
    let body = painted(&mut app, |part| matches!(part, TextPart::InspectorBody));
    assert!(
        body.contains("Nobody was employed here at the last close."),
        "{body}"
    );
    let shown = organize_cards::shown_acts(app.world_mut());
    assert_eq!(shown.len(), 4, "{shown:?}");
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    for choice in [organize(HOME), investigate(HOME)] {
        assert!(!shown.contains(&choice));
        assert_eq!(
            organize_sites::refusal(view, choice),
            Some(OrganizerRefusal::NotACountyWorkplace)
        );
    }
}

#[test]
fn each_card_says_whom_the_transfer_misses_there_and_whom_we_met() {
    let there = |workplace, at_work, left_out, met, came_over| PeopleThere {
        workplace,
        at_work,
        left_out,
        met,
        came_over,
    };
    let mut app = as_player(fixture(county()));
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .people_there = vec![
        there(HOME, 72_000, 20_000, 0, 70),
        there(THERE, 69_600, 19_500, 3_200, 1_008),
        there(BESIDE, 2_340, 0, 1, 0),
    ];
    let text = cards(&app);
    for line in [
        "Largest group left out of the benefits of imperialism · 20,000 at Wayne County Food.",
        "20,000 of the 72,000 people there are left out of the benefits of imperialism.",
        "70 of the people left out have come over.",
        "19,500 of the 69,600 people there are left out of the benefits of imperialism.",
        "We met 3,200 people there in the last year. 1,008 of the people left out have come over.",
        "2,340 people work here, and nobody on a wage is left out of the benefits of imperialism.",
        "We met 1 person there in the last year.",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    let known = known(&app);
    assert_lines(
        &known,
        &[
            "19,500 of the 69,600 people there are left out of the benefits of imperialism.",
            "We met 3,200 people there in the last year. 1,008 of the people left out have come over.",
        ],
    );
}

#[test]
fn one_person_left_out_is_spoken_of_as_one() {
    let there = |at_work, left_out| {
        organize_sites::left_out(&PeopleThere {
            workplace: THERE,
            at_work,
            left_out,
            met: 0,
            came_over: 0,
        })
    };
    assert_eq!(
        there(28, 1),
        "1 of the 28 people there is left out of the benefits of imperialism."
    );
    assert_eq!(
        there(1, 0),
        "1 person works here, and nobody on a wage is left out of the benefits of imperialism."
    );
}

#[test]
fn where_the_transfer_misses_nobody_the_board_names_no_workplace_for_it() {
    let mut app = as_player(fixture(county()));
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .people_there = vec![PeopleThere {
        workplace: THERE,
        at_work: 40,
        left_out: 0,
        met: 0,
        came_over: 0,
    }];
    let text = cards(&app);
    assert!(!text.contains("Largest group missed"), "{text}");
    assert!(!text.contains("We met"), "{text}");
}

#[test]
fn the_workplaces_we_do_not_know_are_listed_by_what_their_books_show() {
    let mut app = fixture(county());
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.investigated_workplaces.clear();
        view.county_forecast = vec![forecast(THERE, 550, None), forecast(BESIDE, 1_130, Some(2))];
    }
    let place = |label: &str, text: &str| text.find(label).expect("the workplace is listed");
    let text = cards(&app);
    assert!(
        place("\nenergy_utilities (5)", &text) < place("\nbusiness_services (3)", &text),
        "{text}"
    );
    assert!(
        text.starts_with(
            "Look into Wayne County: energy_utilities (5) next.\nBy its books it takes the most for each dollar of pay, so a strike would cost it the most. Whether one would win, we only learn by looking.\n"
        ),
        "{text}"
    );
    assert_eq!(
        known(&app),
        "A place's figures stand here once we've looked into it or have members there."
    );
    assert!(
        !text.contains("$1,130") && !text.contains("win 10%"),
        "the order gives no figure of a call away: {text}"
    );
    let view = app
        .world()
        .resource::<OrganizerClient>()
        .view
        .clone()
        .expect("fixture status");
    assert_eq!(
        organize_sites::first_to_investigate(&view).as_deref(),
        Some("Wayne County: energy_utilities (5)")
    );
}

#[test]
fn the_headline_says_so_when_no_strike_we_could_call_would_win() {
    let mut app = fixture(county());
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.county_forecast = vec![forecast(THERE, 550, None), forecast(BESIDE, 1_130, Some(2))];
        view.strike_forecast = vec![forecast(THERE, 550, None)];
    }
    let text = cards(&app);
    assert!(
        text.starts_with(
            "No strike we know of would win now. Look into Wayne County: energy_utilities (5) next.\n"
        ),
        "{text}"
    );
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .strike_forecast = vec![forecast(THERE, 1_130, Some(2))];
    let text = cards(&app);
    assert!(
        text.starts_with("Look into Wayne County: energy_utilities (5) next.\n"),
        "one that wins is not told as none: {text}"
    );
}

#[test]
fn a_cut_in_pay_heads_the_list_under_the_place_the_headline_names() {
    let mut app = fixture(county());
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.people_there = vec![PeopleThere {
            workplace: THERE,
            at_work: 40,
            left_out: 12,
            met: 0,
            came_over: 0,
        }];
        let view = client.view.as_mut().expect("fixture status");
        view.investigated_workplaces.clear();
        view.county_forecast = vec![forecast(THERE, 550, None), forecast(BESIDE, 1_130, Some(2))];
        view.pay_cuts = Some(OrganizerPayCuts {
            county: vec![OrganizerPayCut {
                workplace: THERE,
                old_rate_micros_per_hour: 20_000_000,
                new_rate_micros_per_hour: 19_500_000,
                opening_rate_micros_per_hour: 20_000_000,
                workers: 40,
            }],
            ..OrganizerPayCuts::default()
        });
    }
    let text = cards(&app);
    let place = |label: &str| text.find(label).expect("the workplace is listed");
    assert!(
        place("\nenergy_utilities (5)") < place("\nbusiness_services (3)"),
        "the card that the headline names is the first, with its controls in sight: {text}"
    );
    assert!(
        place("\nbusiness_services (3)")
            < place("12 of the 40 people there are left out of the benefits of imperialism."),
        "the count stays with its workplace when the cards move: {text}"
    );
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    let listed: Vec<_> = organize_sites::places(view, &client.people_there)
        .into_iter()
        .map(|place| place.workplace)
        .collect();
    assert_eq!(
        listed,
        [THERE, BESIDE],
        "the workplace that cut pay heads the list"
    );
    assert_eq!(
        organize_sites::first_to_investigate(view).as_deref(),
        Some("Wayne County: energy_utilities (5)")
    );
}

#[test]
fn the_full_view_shows_the_forecast_at_every_workplace() {
    let app = fixture(county());
    let full = reading(&app, Perspective::FullObserver, GodMode::On);
    assert!(full.contains(BESIDE_LOSS), "{full}");
    assert!(full.contains("FULL VIEW"), "{full}");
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
fn where_we_have_members_the_forecast_is_known_without_an_investigation() {
    let mut app = fixture(county());
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        // A slice joined at BESIDE: the forecast there is the call site's own (ADR349 R5).
        view.other_strike_workplaces = vec![BESIDE];
        view.strike_forecast = vec![forecast(BESIDE, 550, None)];
        view.county_forecast = vec![forecast(THERE, 1_130, Some(2))];
        let household = [0x0d; 32];
        view.meeting = Some(OrganizerMeetingNotice {
            items: Vec::new(),
            struggle_hours_per_item: 0,
            hours_available: 0,
            slides: Vec::new(),
            split_threshold: 0,
            member_count: 1,
            detentions: Vec::new(),
            cold: Vec::new(),
            slices: vec![OrganizerSliceNotice {
                member: OrganizationMemberId::derive(1, household),
                household,
                site_id: BESIDE.site_id,
                unit_id: BESIDE.unit_id,
                households: 2,
                joined_period: view.period,
            }],
            left: Vec::new(),
            cadre: Vec::new(),
            learners: Vec::new(),
            can_learn: Vec::new(),
            full_time: Vec::new(),
            can_go_full_time: Vec::new(),
        });
    }
    app.update();
    app.update();
    let name = OrganizationMemberId::derive(1, [0x0d; 32]).party_name();
    assert_lines(
        &painted(&mut app, |part| matches!(part, TextPart::Aftermath)),
        &[&format!(
            "2 HOUSEHOLDS JOINED US. {name} with 1 more at Wayne County: energy_utilities (5)."
        )],
    );
    let body = known(&app);
    assert_lines(&body, &["Our members there · 2 households"]);
    assert!(body.contains(BESIDE_LOSS), "{body}");
    assert!(
        cards(&app)
            .contains("energy_utilities (5): 2 households there are with us. Can't win now. Nobody there would walk out"),
        "{}",
        cards(&app)
    );
}

/// The names on the page that pick a workplace, each with its words.
fn names_to_press(app: &mut App) -> Vec<(String, Names)> {
    let world = app.world_mut();
    let mut names: Vec<_> = world
        .query::<(&Text, &Names)>()
        .iter(world)
        .map(|(text, names)| (text.0.clone(), names.clone()))
        .collect();
    names.sort_by(|a, b| a.0.cmp(&b.0));
    names
}

#[test]
fn the_name_on_a_card_picks_its_workplace() {
    let mut app = fixture(county());
    act(&mut app, SITES);
    let picks =
        |workplace: OrganizerStrikeTerms| Names::workplace(workplace.site_id, read::wayne());
    assert_eq!(
        names_to_press(&mut app),
        [
            ("business_services (3)".to_owned(), picks(THERE)),
            ("energy_utilities (5)".to_owned(), picks(BESIDE)),
        ]
    );
    assert_eq!(names_there::press_each(&mut app).len(), 2);
}

#[test]
fn the_bar_is_told_what_we_know_of_a_workplace_and_nothing_of_one_we_dont() {
    let mut app = as_player(fixture(county()));
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .people_there = [(HOME, 40), (BESIDE, 3_000)]
        .map(|(workplace, at_work)| PeopleThere {
            workplace,
            at_work,
            left_out: 0,
            met: 0,
            came_over: 0,
        })
        .to_vec();
    let told = |app: &App, workplace: OrganizerStrikeTerms| {
        let client = app.world().resource::<OrganizerClient>();
        let ours = OurCounty::of(client, app.world().resource::<ObserverSession>());
        ours.expect("the live view")
            .workplace(&dossier::hex_bytes(workplace.site_id))
            .map(|known| (known.name, known.at_work, known.pays, known.ours))
    };
    let known = |name: &str, at_work, pays, ours: &str| {
        Some((name.to_owned(), at_work, pays, ours.to_owned()))
    };
    assert_eq!(
        told(&app, THERE),
        known(
            "Wayne County: business_services (3)",
            None,
            Some(25_000_000),
            "looked into in period 2"
        )
    );
    assert_eq!(
        told(&app, BESIDE),
        known(
            "Wayne County: energy_utilities (5)",
            Some(3_000),
            None,
            "not looked into yet"
        )
    );
    assert_eq!(
        told(&app, HOME),
        known("Wayne County Food", Some(40), None, "our workplace")
    );
    assert_eq!(told(&app, NOWHERE), None);
}

#[test]
fn its_cards_draft_an_investigation_or_a_contact_at_the_workplace_picked() {
    let mut app = fixture(county());
    act(&mut app, SITES);
    let shown = organize_cards::shown_acts(app.world_mut());
    assert_eq!(shown.len(), 4, "{shown:?}");
    for workplace in [THERE, BESIDE] {
        assert!(
            shown.contains(&organize(workplace)) && shown.contains(&investigate(workplace)),
            "each listed workplace has both acts: {shown:?}"
        );
    }
    let contact = OrganizerAction::Choose(organize(THERE));
    assert_eq!(button_display(&mut app, contact), Some(Display::Flex));
    act(&mut app, contact);
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(client.choice(), organize(THERE));
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed,
        "drafting the act returns to the board, where it is reviewed like any ruling"
    );
    let view = client.view.as_ref().expect("fixture status");
    let terms = presentation::approach(view, organize(THERE));
    assert!(
        terms.contains("At Wayne County: business_services (3) · the households paid there"),
        "{terms}"
    );
    let question = presentation::approach(view, investigate(BESIDE));
    assert!(
        question.contains("At Wayne County: energy_utilities (5) · our organizer alone"),
        "{question}"
    );
}

/// A contact puts our demand for a raise only where we have looked into the place (ADR363 R1). The plan says so.
#[test]
fn the_plan_to_organize_where_we_have_not_looked_says_we_ask_for_no_raise_there() {
    let plan = |workplace| {
        let mut app = fixture(county());
        act(&mut app, SITES);
        act(&mut app, OrganizerAction::Choose(organize(workplace)));
        let world = app.world();
        let client = world.resource::<OrganizerClient>();
        let session = world.resource::<ObserverSession>();
        let compared = workspace::comparison(client, session).expect("the plan");
        assert_eq!(compared.draft_choice, organize(workplace));
        let view = client.view.as_ref().expect("fixture status");
        workspace_copy::terms(view, &compared.alternatives[0])
    };
    let card = plan(BESIDE);
    assert!(
        card.ends_with("We haven't looked into it, so we'd ask for no raise there, and people have less reason to join. Investigate it first."),
        "{card}"
    );
    let card = plan(THERE);
    assert!(!card.contains("We haven't looked into it"), "{card}");
}

#[test]
fn an_act_at_a_workplace_the_view_does_not_list_is_refused() {
    let app = fixture(county());
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    assert_eq!(
        organize_sites::refusal(view, organize(NOWHERE)),
        Some(OrganizerRefusal::NotACountyWorkplace)
    );
    assert_eq!(
        organize_sites::refusal(view, investigate(NOWHERE)),
        Some(OrganizerRefusal::NotACountyWorkplace)
    );
    assert_eq!(organize_sites::refusal(view, organize(THERE)), None);
    assert_eq!(
        organize_sites::refusal(view, OrganizerChoice::Reinforce),
        None,
        "any other act is not this reading's to refuse"
    );
    assert_eq!(
        workspace::strike_refusal(view, organize(THERE)),
        None,
        "an organize-at is no call"
    );

    // A campaign that captured no county offers no reading, and refuses the act.
    let mut app = as_player(fixture(Vec::new()));
    assert_eq!(button_display(&mut app, SITES), Some(Display::None));
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    assert_eq!(
        organize_sites::refusal(view, organize(THERE)),
        Some(OrganizerRefusal::OrganizeAtUnavailable)
    );
}

/// ADR363 R1 (the Director's ruling of 2026-12-15): the reading says where our organizing demand stands, what it
/// asks, the contact that declared it and the last period it counts; where none stands, what would declare one.
#[test]
fn the_reading_names_the_organizing_demand_at_each_workplace() {
    let mut app = fixture(county());
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.organizing_demands = vec![OrganizerOrganizingDemand {
            workplace: THERE,
            period: 2,
        }];
    }
    app.update();
    assert!(
        cards(&app).contains("We're asking for 2.5% more pay there."),
        "{}",
        cards(&app)
    );
    let full = reading(&app, Perspective::FullObserver, GodMode::On);
    assert_lines(
        &known(&as_player(app)),
        &["Our demand there · a rise of 2.5% (1 step) for those who join, since our contact of period 2. It counts in a household's weighing of joining through period 15, or until we put a call there; a new contact there renews it."],
    );
    assert_lines(
        &full,
        &["Our demand there · none. A contact declares one only at a workplace we have investigated in an earlier period."],
    );
    assert!(
        full.contains("Our members there give contact hours at their own workplace each period"),
        "the full view says members organize members: {full}"
    );
}

/// A demand whose year has run counts no more, and the reading says a contact would declare it again.
#[test]
fn a_demand_a_year_old_no_longer_counts() {
    let mut app = fixture(county());
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.period = 16;
        view.organizing_demands = vec![OrganizerOrganizingDemand {
            workplace: THERE,
            period: 2,
        }];
    }
    assert_eq!(
        organizing_demand::line(
            app.world()
                .resource::<OrganizerClient>()
                .view
                .as_ref()
                .expect("the view"),
            THERE
        ),
        "Our demand there · none now: the one our contact of period 2 declared counted through period 15. A contact there declares it again."
    );
}

/// A view of period 20 with 12 members at `THERE`, one of them learning, where the organizer last talked in `talked`.
pub(super) fn crew_talked_with_in(talked: u64) -> OrganizerView {
    let mut app = fixture(county());
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    let view = client.view.as_mut().expect("fixture status");
    view.period = 20;
    view.organizing_demands = vec![OrganizerOrganizingDemand {
        workplace: THERE,
        period: talked,
    }];
    let member = |byte: u8| OrganizationMemberId::from_bytes([byte; 32]);
    view.meeting = Some(OrganizerMeetingNotice {
        slices: [(1, 9), (2, 3)]
            .map(|(byte, households)| OrganizerSliceNotice {
                member: member(byte),
                household: [byte; 32],
                site_id: THERE.site_id,
                unit_id: THERE.unit_id,
                households,
                joined_period: 9,
            })
            .to_vec(),
        learners: vec![OrganizerLearnerNotice {
            member: member(2),
            began: 10,
            turns: 10,
            struggle: None,
            last_turn: None,
        }],
        items: Vec::new(),
        struggle_hours_per_item: 2,
        hours_available: 8,
        slides: Vec::new(),
        split_threshold: 3,
        member_count: 12,
        detentions: Vec::new(),
        cold: Vec::new(),
        left: Vec::new(),
        cadre: Vec::new(),
        full_time: Vec::new(),
        can_go_full_time: Vec::new(),
        can_learn: Vec::new(),
    });
    view.clone()
}

/// A home where nobody is paid joins where it lives, so its slice names no workplace (ADR190).
#[test]
fn each_group_has_its_households_that_joined_at_work_and_through_our_care() {
    let mut view = crew_talked_with_in(19);
    let meeting = view.meeting.as_mut().expect("a meeting");
    let through_care = OrganizerSliceNotice {
        site_id: [0; 32],
        unit_id: [0; 32],
        households: 40,
        ..meeting.slices[0]
    };
    meeting.slices.push(through_care);
    let homes = OurCounty::over(&view, &[], &[]).homes();
    let row = |at_work, through_care| OurHomes {
        at_work,
        through_care,
    };
    let group = |byte: u8| FinalDemandPrincipalId::from_bytes([byte; 32]);
    assert_eq!(
        homes,
        BTreeMap::from([(group(1), row(9, 40)), (group(2), row(3, 0))])
    );
}

/// A crew weighs a year of dues against the raise we organize for, which counts through the thirteenth period after our
/// last contact (ADR363 R1). The home screen says so three periods ahead, and going back there puts it off.
#[test]
fn a_crew_that_is_about_to_leave_is_named_three_periods_ahead() {
    let told =
        |talked| organizing_demand::runs_out(&crew_talked_with_in(talked), OrganizerChoice::Hold);
    assert_eq!(told(7), None, "it has left already");
    assert_eq!(told(11), None, "too early to say");
    let last = told(8).expect("the last chance");
    assert!(last.last_chance);
    assert_eq!(
        last.words,
        format!(
            "All 12 of our members at {} leave in period 22 unless we go back to talk there: this period is the last to go \
             back in. We were last there in period 8, and we haven't won them anything yet. One of them is learning to be \
             cadre.",
            strike_sites::workplace_name(&crew_talked_with_in(8), Some(THERE))
        )
    );
    let ahead = told(10).expect("three periods ahead");
    assert!(!ahead.last_chance);
    assert!(
        ahead.words.contains("leave in period 24") && ahead.words.contains("go back by period 23"),
        "{}",
        ahead.words
    );
}

#[test]
fn a_crew_stays_while_we_go_back_or_strike_or_have_won_there() {
    let view = crew_talked_with_in(8);
    let there = OrganizerChoice::OrganizeAt { workplace: THERE };
    assert_eq!(
        organizing_demand::runs_out(&view, there),
        None,
        "we go back"
    );
    let mut struck = view.clone();
    struck.strike = Some(OrganizerStrikeNotice {
        call: Some(OrganizerStrikeCall {
            asked_steps: 1,
            called_period: 20,
            workplace: Some(THERE),
            line: None,
        }),
        pay: None,
        fund: None,
    });
    assert_eq!(
        organizing_demand::runs_out(&struck, OrganizerChoice::Hold),
        None
    );
    let mut won = view.clone();
    won.won_contracts = vec![OrganizationContract {
        site_id: THERE.site_id,
        unit_id: THERE.unit_id,
        from_period: 12,
        last_period: 69,
        rise_micros_per_hour: 600_000,
        line: None,
    }];
    assert_eq!(
        organizing_demand::runs_out(&won, OrganizerChoice::Hold),
        None
    );
    let mut cadre = view;
    let meeting = cadre.meeting.as_mut().expect("the meeting");
    meeting.slices.clear();
    assert_eq!(
        organizing_demand::runs_out(&cadre, OrganizerChoice::Hold),
        None,
        "nobody of ours works there"
    );
}

#[test]
fn an_investigation_that_is_done_leaves_the_plan_and_one_we_plan_again_stays() {
    // (the period of the view we had, the period the investigation was carried out in, whether it stays)
    for (last, investigated, stays) in [(2, 3, false), (2, 2, true), (3, 3, true)] {
        let (mut client, mut session, request, mut snapshot) =
            crate::organizer::tests::status_fixture();
        let RuntimeSessionRequest::OrganizerStatus { request_id, .. } = request else {
            panic!("the fixture asks for the status");
        };
        client.view.as_mut().expect("fixture view").period = last;
        client.draft.as_mut().expect("fixture draft").choice = investigate(THERE);
        snapshot.view.investigated_workplaces = vec![OrganizerInvestigatedWorkplace {
            workplace: THERE,
            period: investigated,
        }];
        client
            .status(request_id, snapshot, &mut session)
            .expect("the status is admitted");
        let plan = if stays {
            investigate(THERE)
        } else {
            OrganizerChoice::Hold
        };
        assert_eq!(client.choice(), plan, "{last} {investigated}");
    }
}

#[test]
fn a_rent_strike_that_is_called_leaves_the_plan_before_it_shows() {
    let call = OrganizerChoice::CallRentStrike { landlord: 7 };
    // (the period of the view we had, the period the call was carried out in, whether it stays)
    for (last, called, stays) in [(2, 3, false), (2, 2, true), (3, 3, true)] {
        let (mut client, mut session, request, mut snapshot) =
            crate::organizer::tests::status_fixture();
        let RuntimeSessionRequest::OrganizerStatus { request_id, .. } = request else {
            panic!("the fixture asks for the status");
        };
        client.view.as_mut().expect("fixture view").period = last;
        client.draft.as_mut().expect("fixture draft").choice = call;
        snapshot.view.receipts = vec![OrganizerReceipt {
            receipt_id: [3; 32],
            commitment_id: Some([4; 32]),
            actor_id: snapshot.view.actor_id,
            period: called,
            choice: call,
            standing_work: false,
            outcome: OrganizerOutcome::RentStrikeCalled,
            hours_spent: 2,
            partner_actor_id: None,
            partner_response: OrganizerPartnerResponse::NotRequested,
            observation_ids: vec![],
            contact_product_id: None,
            time_use: vec![],
        }];
        snapshot.view.total_receipt_count = 1;
        client
            .status(request_id, snapshot, &mut session)
            .expect("the status is admitted");
        let plan = if stays { call } else { OrganizerChoice::Hold };
        assert_eq!(client.choice(), plan, "{last} {called}");
    }
}

#[test]
fn a_plan_to_look_into_a_workplace_names_no_other() {
    let mut app = fixture(county());
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    let ours = client
        .view
        .as_ref()
        .expect("fixture view")
        .workplace_partner_label
        .clone();
    for (choice, with_the_committee) in [
        (investigate(BESIDE), false),
        (OrganizerChoice::Reinforce, true),
    ] {
        client.preview = Some(OrganizerPreview {
            review: None,
            allocation: OrganizerAllocation::None,
            choice,
            current_period: 3,
            resolves_period: 4,
            available_hours: 2,
            required_hours: 2,
            replaces_standing_work: false,
            refusal: None,
            observations: vec![],
        });
        let text = presentation::review(&client, false, false, false);
        assert_eq!(text.contains(&ours), with_the_committee, "{text}");
        assert!(
            text.contains("Cost: 2 of our 2 promised organizer-hours"),
            "{text}"
        );
    }
}

/// The view lists every workplace but our own, so the news of our own said its number.
#[test]
fn the_news_names_our_own_workplace_too() {
    let mut app = fixture(county());
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    let view = client.view.as_mut().expect("fixture status");
    view.other_strike_workplaces = vec![NOWHERE];
    let name = |workplace| organize_sites::workplace_name(view, workplace);
    assert_eq!(name(HOME), "Wayne County Food");
    assert_eq!(name(THERE), "Wayne County: business_services (3)");
    assert_eq!(name(NOWHERE), "A workplace of the county (site 77777777)");
}

#[test]
fn the_plan_and_the_dispatch_name_the_workplace() {
    let app = fixture(county());
    let view = app.world().resource::<OrganizerClient>().view.as_ref();
    assert_eq!(
        presentation::choice_at(view, organize(THERE)),
        "Organize at Wayne County: business_services (3)"
    );
    assert_eq!(
        presentation::choice_at(view, investigate(BESIDE)),
        "Investigate at Wayne County: energy_utilities (5)"
    );
    assert_eq!(
        presentation::choice_at(view, OrganizerChoice::Reinforce),
        "Reinforce workplace contact"
    );
    assert_eq!(
        presentation::choice_at(
            view,
            OrganizerChoice::CallStrike {
                asked_steps: 8,
                workplace: Some(THERE)
            }
        ),
        "Call a stoppage · ask 20% at Wayne County: business_services (3)"
    );
}
