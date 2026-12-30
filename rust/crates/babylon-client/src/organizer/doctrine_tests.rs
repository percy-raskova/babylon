//! The doctrine and State tree reading (PER-403): the board opens it, it draws the four trunks
//! of the doctrine catalog, each node held, open to a declaration or blocked as the view says,
//! it drafts a declaration that is reviewed and confirmed, and it names a node of the State's
//! tree only once City PD has used it on the organization.
use super::super::super::{self as ui, tests, ActionButton, OrganizerAction, TextPart};
use super::organize_sites_tests;
use crate::navigation::{support, GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::organizer::doctrine_table::{Pamphlet, StateSide};
use crate::organizer::next_move::{NextMove, Step};
use crate::organizer::workspace::{self, AGITATE_AT_WORKPLACE};
use crate::organizer::{
    doctrine, doctrine_table, next_move, table_room, tenants, OrganizerClient, OrganizerInspector,
};
use babylon_interface::theme::{InterfaceThemePlugin, PrintedStock, SheetLight};
use babylon_persistence::runtime_session::{
    OrganizerAllocation, OrganizerChoice, OrganizerRefusal, OrganizerStrikeNotice,
    RuntimeSessionRequest,
};
use babylon_practice_contract::{
    DoctrineAdoption, DoctrineLines, DoctrineStudy, OrganizerAgitationNotice,
    OrganizerCountyLandlord, OrganizerCountyWorkplace, OrganizerDoctrineNotice,
    OrganizerInvestigatedWorkplace, OrganizerLandlord, OrganizerOutcome, OrganizerPartnerResponse,
    OrganizerReceipt, OrganizerStateNodeUse, OrganizerStrikeAskForecast, OrganizerStrikeCall,
    OrganizerStrikeForecast, OrganizerStrikeTerms, TreeKind, TreeNodeId, BINDING_MEETINGS,
    CRITICISM_AND_SELF_CRITICISM, DETAIN_KNOWN_ORGANIZERS, DOCTRINE_NOT_OPEN,
    FROM_THE_MASSES_TO_THE_MASSES, LABOUR_ARISTOCRACY_THESIS, OBSERVE_PUBLIC_ACTIVITY,
    SOCIAL_INVESTIGATION, WAGE_DEMANDS, WORKPLACE_COMMITTEES,
};
use bevy::prelude::*;

const DOCTRINE: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Doctrine);

fn used(slug: &str, first_period: u64) -> OrganizerStateNodeUse {
    OrganizerStateNodeUse {
        node: TreeNodeId::new(slug).expect("an authored slug"),
        first_period,
    }
}

/// The admitted fixture at its live period 3, with `nodes` used on the organization.
fn fixture(nodes: Vec<OrganizerStateNodeUse>) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .state_nodes_used = nodes;
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.update();
    app.update();
    app
}

fn reading_in(app: &App, view: Perspective, god_mode: GodMode) -> String {
    doctrine::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        view,
        god_mode,
    )
}

fn reading(app: &App, god_mode: GodMode) -> String {
    reading_in(app, Perspective::PlayerKnowledge, god_mode)
}

fn painted(app: &mut App, part: fn(&TextPart) -> bool) -> String {
    let world = app.world_mut();
    world
        .query::<(&TextPart, &Text)>()
        .iter(world)
        .find_map(|(found, text)| part(found).then(|| text.0.clone()))
        .expect("the workspace has the text part")
}

fn assert_in_order(text: &str, lines: &[&str]) {
    let mut from = 0;
    for line in lines {
        let at = text[from..]
            .find(line)
            .unwrap_or_else(|| panic!("{line:?} is missing or out of order: {text}"));
        from += at + line.len();
    }
}

#[test]
fn the_board_opens_the_reading_with_its_question() {
    let mut app = fixture(Vec::new());
    let world = app.world_mut();
    assert!(
        world
            .query::<&ActionButton>()
            .iter(world)
            .any(|button| button.0 == DOCTRINE),
        "the board has the reading's control"
    );
    app.world_mut().write_message(DOCTRINE);
    app.update();
    app.update();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Doctrine
    );
    assert_eq!(
        painted(&mut app, |part| matches!(part, TextPart::InspectorTitle)),
        "Doctrine and the State"
    );
    let body = painted(&mut app, |part| matches!(part, TextPart::InspectorBody));
    assert!(
        body.starts_with(
            "Which line do we take up, and what can the police do to us now, as far as we know?\n"
        ),
        "the reading opens with its question: {body}"
    );
}

#[test]
fn the_four_trunks_show_every_node_as_not_held_with_what_it_asks_and_grants() {
    let app = fixture(Vec::new());
    let body = reading(&app, GodMode::Off);
    assert_in_order(
        &body,
        &[
            "OUR LINE · read at period 3",
            "This campaign does not play the doctrine tree.",
            "MASS LINE\n",
            "1 · Social investigation · not held",
            "2 · From the masses to the masses · not held",
            "3 · Serve the people · not held",
            "DEMOCRATIC CENTRALISM\n",
            "1 · Binding meetings · not held",
            "2 · Criticism and self criticism · not held",
            "3 · Closed cells · not held",
            "ANTI-IMPERIALIST LINE · shuts out trade-union economism\n",
            "1 · Labour aristocracy thesis · not held",
            "2 · Oppressed nations · not held",
            "3 · Gender strand · not held",
            "TRADE-UNION ECONOMISM · shuts out the anti-imperialist line\n",
            "1 · Workplace committees · not held",
            "2 · Wage demands · not held",
            "3 · Thirty for forty · not held",
        ],
    );
    assert_eq!(body.matches("· not held").count(), 12, "{body}");
    assert!(!body.contains("· held"), "no holding is invented: {body}");
    // One node in full: what it requires and excludes, its cost and upkeep, and its grants.
    assert_in_order(
        &body,
        &[
            "3 · Serve the people · not held",
            "   Requires · From the masses to the masses",
            "   Excludes · nothing",
            "   Cost to take up · nothing, because it is not open yet",
            "   Upkeep · nothing until it opens",
            "   What it lets us do · It changes nothing in the game so far.",
            "   In the tree, and not played yet · base area",
        ],
    );
    assert_in_order(
        &body,
        &[
            "1 · Workplace committees · not held",
            "   Requires · nothing",
            "   Excludes · Labour aristocracy thesis",
            "   Cost to take up · 4 hours",
            "   Upkeep · 1 hour a period",
            "   What it lets us do · We can call a strike, as a trade union does.",
            "   In the tree, and not played yet · core workplace",
        ],
    );
}

#[test]
fn a_state_node_is_named_only_once_it_was_used_against_us() {
    let app = fixture(vec![used(OBSERVE_PUBLIC_ACTIVITY, 2)]);
    let body = reading(&app, GodMode::Off);
    assert_in_order(
        &body,
        &[
            "THE STATE · CITY PD",
            "Node 1 · Observe public activity · used against us since period 2",
            "Node 2 · Not known to us",
            "Node 3 · Not known to us",
            "Node 4 · Not known to us",
            "Node 5 · Not known to us",
            "Node 6 · Not known to us",
        ],
    );
    for hidden in [
        "Detain",
        "Watch the workplace",
        "Informant",
        "Fusion",
        "Federal",
    ] {
        assert!(!body.contains(hidden), "{hidden:?} leaks: {body}");
    }

    let app = fixture(vec![
        used(OBSERVE_PUBLIC_ACTIVITY, 2),
        used(DETAIN_KNOWN_ORGANIZERS, 3),
    ]);
    let body = reading(&app, GodMode::Off);
    assert_in_order(
        &body,
        &[
            "Node 1 · Observe public activity · used against us since period 2",
            "Node 2 · Detain known organizers · used against us since period 3",
            "Node 3 · Not known to us",
        ],
    );

    let app = fixture(Vec::new());
    let body = reading(&app, GodMode::Off);
    assert_eq!(body.matches("· Not known to us").count(), 6, "{body}");
}

#[test]
fn the_full_view_keeps_the_known_only_rule_and_says_the_holding_is_not_received() {
    let app = fixture(vec![used(OBSERVE_PUBLIC_ACTIVITY, 2)]);
    let full = reading_in(&app, Perspective::FullObserver, GodMode::On);
    assert!(
        full.contains("FULL VIEW · The client does not receive the State's holding"),
        "{full}"
    );
    assert_eq!(full.matches("· Not known to us").count(), 5, "{full}");
    assert!(!full.contains("Informant"), "{full}");
    for (view, god_mode) in [
        (Perspective::PlayerKnowledge, GodMode::On),
        (Perspective::PlayerKnowledge, GodMode::Off),
        (Perspective::FullObserver, GodMode::Off),
    ] {
        let known = reading_in(&app, view, god_mode);
        assert!(
            !known.contains("FULL VIEW"),
            "{view:?} {god_mode:?}: {known}"
        );
    }
}

fn declare(slug: &str) -> OrganizerChoice {
    OrganizerChoice::DeclareDoctrine {
        node: TreeNodeId::new(slug)
            .expect("an authored slug")
            .identity(TreeKind::Doctrine),
    }
}

/// The fixture in a campaign that plays the doctrine tree, holding `held` with `upkeep_hours` of
/// upkeep out of 8 standing organizer hours.
fn playing(held: &[(&str, u64)], upkeep_hours: u64) -> App {
    playing_studying(held, upkeep_hours, &[])
}

/// As [`playing`], with `studying` nodes in study and the hours paid toward each.
fn playing_studying(held: &[(&str, u64)], upkeep_hours: u64, studying: &[(&str, u64)]) -> App {
    // The scene fixture as it stands: changing the perspective would leave a request in flight.
    let (mut app, _) = tests::admitted_scene_fixture();
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .doctrine = Some(OrganizerDoctrineNotice {
        held: held
            .iter()
            .map(|(slug, adopted_period)| DoctrineAdoption {
                node: TreeNodeId::new(slug).expect("an authored slug"),
                adopted_period: *adopted_period,
            })
            .collect(),
        upkeep_hours,
        hours_available: 8,
        organization_account_id: None,
        studying: studying
            .iter()
            .map(|(slug, hours_paid)| DoctrineStudy {
                node: TreeNodeId::new(slug).expect("an authored slug"),
                hours_paid: *hours_paid,
            })
            .collect(),
        lines: DoctrineLines::default(),
    });
    app.update();
    app.update();
    app
}

/// `app` in a campaign that plays every node of the tree at its authored price.
fn whole(mut app: App) -> App {
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .and_then(|view| view.doctrine.as_mut())
        .expect("the fixture plays the tree")
        .lines = DoctrineLines::Whole;
    app
}

#[test]
fn a_node_with_no_work_reads_as_not_open_and_one_we_hold_or_study_is_kept() {
    let app = playing_studying(
        &[(BINDING_MEETINGS, 2), (SOCIAL_INVESTIGATION, 3)],
        1,
        &[(CRITICISM_AND_SELF_CRITICISM, 7)],
    );
    let body = reading(&app, GodMode::Off);
    assert_in_order(
        &body,
        &[
            "We hold 2 lines. Upkeep takes 1 of our 8 hours a period.",
            "3 · Serve the people · not open yet\n",
            "1 · Binding meetings · held since period 2\n",
            "   Upkeep · nothing until it opens",
            "2 · Criticism and self criticism · not open yet · the 7 of 8 hours we studied are kept",
            "3 · Closed cells · not open yet\n",
            "2 · Oppressed nations · not open yet\n",
            "3 · Gender strand · not open yet\n",
        ],
    );
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    let view = client.view.as_ref().expect("fixture status");
    for slug in DOCTRINE_NOT_OPEN {
        if slug == BINDING_MEETINGS {
            continue;
        }
        assert_eq!(
            doctrine::refusal(view, declare(slug)),
            Some(OrganizerRefusal::DoctrineNotOpen),
            "{slug}"
        );
        assert!(
            !ui::enabled(OrganizerAction::Choose(declare(slug)), client, session),
            "{slug} cannot be taken up"
        );
    }
}

#[test]
fn a_played_tree_reads_each_node_as_held_open_or_blocked_with_the_reason() {
    let app = playing(&[(WORKPLACE_COMMITTEES, 2)], 1);
    let body = reading(&app, GodMode::Off);
    assert_in_order(
        &body,
        &[
            "OUR LINE · read at period 3",
            "We hold 1 line. Upkeep takes 1 of our 8 hours a period. Taking up a line is a period's work",
            "1 · Social investigation · ours to take up now",
            "2 · From the masses to the masses · shut · take up Social investigation first",
            "1 · Binding meetings · not open yet",
            "2 · Criticism and self criticism · not open yet",
            "1 · Labour aristocracy thesis · shut · Workplace committees shuts it out",
            "2 · Oppressed nations · not open yet",
            "1 · Workplace committees · held since period 2",
            "2 · Wage demands · ours to take up now",
            "3 · Thirty for forty · shut · take up Wage demands first",
        ],
    );
    assert!(!body.contains("· not held"), "{body}");
    assert!(!body.contains("does not play the doctrine tree"), "{body}");

    // Hours: 8 hours of cost do not fit the 7 that 1 hour of upkeep leaves of 8, so it is studied.
    let app = playing(&[(SOCIAL_INVESTIGATION, 2)], 1);
    let body = reading(&app, GodMode::Off);
    assert!(
        body.contains(
            "2 · From the masses to the masses · ours to study · a period puts in 7 hours"
        ),
        "{body}"
    );
    // Upkeep that takes every standing hour leaves nothing to study with.
    let app = playing(&[(SOCIAL_INVESTIGATION, 2)], 8);
    let body = reading(&app, GodMode::Off);
    assert!(
        body.contains("2 · From the masses to the masses · shut · upkeep takes all 8 of our standing hours a period, so none are left to study it"),
        "{body}"
    );
    // Money: the fixture's organization has no account of its own, and the page says so.
    let app = whole(playing(
        &[
            (SOCIAL_INVESTIGATION, 1),
            (FROM_THE_MASSES_TO_THE_MASSES, 2),
        ],
        2,
    ));
    let body = reading(&app, GodMode::Off);
    assert!(
        body.contains("3 · Serve the people · shut · it costs $200.00, and we have no account of our own to pay it from"),
        "{body}"
    );
    assert!(body.contains("We hold 2 lines."), "{body}");
}

#[test]
fn a_node_in_study_reads_its_hours_and_what_the_next_declaration_pays() {
    let app = whole(playing_studying(
        &[(BINDING_MEETINGS, 2), (SOCIAL_INVESTIGATION, 3)],
        3,
        &[
            (CRITICISM_AND_SELF_CRITICISM, 7),
            (FROM_THE_MASSES_TO_THE_MASSES, 2),
        ],
    ));
    let body = reading(&app, GodMode::Off);
    assert_in_order(
        &body,
        &[
            "We hold 2 lines. Studying criticism and self criticism: 7 of 8 hours. Studying from the masses to the masses: 2 of 8 hours.",
            "2 · From the masses to the masses · ours to study · a period puts in 5 hours · studied 2 of 8 hours",
            "2 · Criticism and self criticism · ours to take up · next period pays the rest · studied 7 of 8 hours",
        ],
    );
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    let masses = declare(FROM_THE_MASSES_TO_THE_MASSES);
    let criticism = declare(CRITICISM_AND_SELF_CRITICISM);
    assert_eq!(doctrine::declaration_hours(view, masses), Some(5));
    assert_eq!(doctrine::declaration_hours(view, criticism), Some(1));
    assert!(doctrine::studies(view, masses));
    assert!(!doctrine::studies(view, criticism));
    assert_eq!(
        doctrine::study_terms(view, masses).as_deref(),
        Some(
            "Study · this puts in 5 of the 6 hours it still owes, kept toward it; 2 studied so far"
        )
    );
    assert_eq!(
        doctrine::study_terms(view, criticism).as_deref(),
        Some("This pays the last 1 hour of 8 hours and adopts it; 7 already studied")
    );
    assert_eq!(doctrine::refusal(view, masses), None);
    let session = app.world().resource::<ObserverSession>();
    assert!(doctrine::declares(masses, client, session));
    assert!(ui::enabled(
        OrganizerAction::Choose(masses),
        client,
        session
    ));

    // A node whose requirement lapsed keeps its hours on the page.
    let app = whole(playing_studying(
        &[],
        0,
        &[(CRITICISM_AND_SELF_CRITICISM, 7)],
    ));
    let body = reading(&app, GodMode::Off);
    assert!(
        body.contains("2 · Criticism and self criticism · shut · take up Binding meetings first · studied 7 of 8 hours"),
        "{body}"
    );
}

#[test]
fn the_reading_offers_a_declaration_only_for_a_node_we_do_not_hold() {
    let app = playing(&[(WORKPLACE_COMMITTEES, 2)], 1);
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    assert!(doctrine::declares(declare(WAGE_DEMANDS), client, session));
    assert!(
        !doctrine::declares(declare(WORKPLACE_COMMITTEES), client, session),
        "a held node has no control"
    );
    assert!(doctrine::declares(
        declare(LABOUR_ARISTOCRACY_THESIS),
        client,
        session
    ));
    assert!(ui::enabled(
        OrganizerAction::Choose(declare(WAGE_DEMANDS)),
        client,
        session
    ));
    assert!(
        !ui::enabled(
            OrganizerAction::Choose(declare(LABOUR_ARISTOCRACY_THESIS)),
            client,
            session
        ),
        "an excluded node's control is shown and cannot be used"
    );
    let view = client.view.as_ref().expect("fixture status");
    assert_eq!(
        doctrine::refusal(view, declare(LABOUR_ARISTOCRACY_THESIS)),
        Some(OrganizerRefusal::DoctrineExcluded)
    );
    assert_eq!(
        doctrine::refusal(view, declare(FROM_THE_MASSES_TO_THE_MASSES)),
        Some(OrganizerRefusal::DoctrineRequirementMissing)
    );
    assert_eq!(doctrine::refusal(view, OrganizerChoice::Reinforce), None);

    // A campaign that does not play the tree offers no declaration.
    let app = fixture(Vec::new());
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    assert!(!doctrine::declares(
        declare(SOCIAL_INVESTIGATION),
        client,
        session
    ));
    assert_eq!(
        doctrine::refusal(
            client.view.as_ref().expect("fixture status"),
            declare(SOCIAL_INVESTIGATION)
        ),
        Some(OrganizerRefusal::DoctrineUnavailable)
    );
}

#[test]
fn a_declaration_is_drafted_on_the_reading_then_reviewed_and_confirmed() {
    let mut app = playing(&[(WORKPLACE_COMMITTEES, 2)], 1);
    app.world_mut().write_message(DOCTRINE);
    app.update();
    app.update();
    tests::press_named(&mut app, "Wage demands");
    assert_eq!(
        app.world().resource::<OrganizerClient>().choice(),
        declare(WAGE_DEMANDS)
    );
    assert!(app.world().resource::<OrganizerClient>().outbox.is_none());
    tests::press_named(&mut app, "Look over the plan");
    let client = app.world().resource::<OrganizerClient>();
    assert!(
        matches!(
            &client.outbox,
            Some(RuntimeSessionRequest::PreviewOrganizer { command, .. })
                if command.choice == declare(WAGE_DEMANDS)
                    && command.allocation == OrganizerAllocation::None
        ),
        "review asks the runtime to preview the declaration: {:?} · {}",
        client.outbox,
        client.message
    );
    app.world_mut()
        .resource_scope(|world, mut client: Mut<OrganizerClient>| {
            let mut session = world.resource_mut::<ObserverSession>();
            let Some(RuntimeSessionRequest::PreviewOrganizer {
                request_id,
                command,
                ..
            }) = client.outbox.take()
            else {
                panic!("the choice queued a review request")
            };
            let mut preview = tests::preview_for(&command);
            preview.required_hours = 4;
            client
                .previewed(request_id, preview, &mut session)
                .expect("matching preview response");
        });
    app.update();
    let review = tests::painted_text(&mut app, false);
    assert!(review.contains("Take up Wage demands"), "{review}");
    tests::press_named(&mut app, "Confirm the plan");
    let client = app.world().resource::<OrganizerClient>();
    assert!(
        matches!(
            &client.outbox,
            Some(RuntimeSessionRequest::SubmitOrganizer { command, .. })
                if command.choice == declare(WAGE_DEMANDS)
        ),
        "confirming submits the declaration as the period's ruling"
    );
}

/// `app` with the table laid, open at the doctrine page.
fn laid(mut app: App) -> App {
    app.add_plugins(InterfaceThemePlugin::headless());
    table_room::install(&mut app);
    doctrine_table::install(&mut app);
    app.world_mut().write_message(DOCTRINE);
    for _ in 0..3 {
        app.update();
    }
    app
}

/// Every word under the table's entities of `Of`.
fn words_under<Of: Component>(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let found: Vec<Entity> = world
        .query_filtered::<Entity, With<Of>>()
        .iter(world)
        .collect();
    let mut children = world.query::<&Children>();
    let children = children.query(world);
    found
        .into_iter()
        .flat_map(|entity| {
            children
                .iter_descendants_depth_first(entity)
                .collect::<Vec<_>>()
        })
        .filter_map(|part| world.get::<Text>(part).map(|text| text.0.clone()))
        .collect()
}

#[test]
fn the_table_lays_every_node_as_it_stands_and_shades_what_we_cannot_take_up() {
    let mut app = laid(playing(&[(WORKPLACE_COMMITTEES, 2)], 1));
    let words = words_under::<Pamphlet>(&mut app).join("\n");
    assert_in_order(
        &words,
        &[
            "Social investigation",
            "Ours to take up now",
            "4 hours to take up · then 1 hour a period",
            "Serve the people",
            "Not open yet",
            "Costs nothing until it opens",
            "It changes nothing in the game so far.",
            "Labour aristocracy thesis",
            "Shut · Workplace committees shuts it out",
            "Workplace committees",
            "Held since period 2",
            "HELD",
        ],
    );
    assert_eq!(words.matches("HELD").count(), 1, "{words}");
    let world = app.world_mut();
    let light = |world: &mut World, slug: &str| {
        world
            .query::<(&ActionButton, &PrintedStock)>()
            .iter(world)
            .find_map(|(button, printed)| {
                (button.0 == OrganizerAction::Choose(declare(slug))).then_some(printed.light)
            })
    };
    assert_eq!(light(world, WAGE_DEMANDS), Some(SheetLight::Lit));
    assert_eq!(light(world, WORKPLACE_COMMITTEES), Some(SheetLight::Lit));
    assert_eq!(
        light(world, LABOUR_ARISTOCRACY_THESIS),
        Some(SheetLight::Shaded)
    );
}

#[test]
fn the_states_files_lie_face_down_until_they_are_used_on_us() {
    let mut app = laid(fixture(vec![used(OBSERVE_PUBLIC_ACTIVITY, 2)]));
    let words = words_under::<StateSide>(&mut app).join("\n");
    assert_in_order(
        &words,
        &[
            "THE STATE · CITY PD",
            "1 · Observe public activity\nUsed on us since period 2",
            "2 · Not known to us",
            "6 · Not known to us",
        ],
    );
    assert_eq!(words.matches("Not known to us").count(), 5, "{words}");
    for hidden in [
        "Detain",
        "Watch the workplace",
        "Informant",
        "Fusion",
        "Federal",
    ] {
        assert!(!words.contains(hidden), "{hidden:?} leaks: {words}");
    }
}

/// The next move the home screen names for `app` once its campaign plays agitation and the strike,
/// with `readiness` left at our workplace after the fade.
fn next(app: &mut App, readiness: u32, call: Option<OrganizerStrikeCall>) -> NextMove {
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.agitation = Some(OrganizerAgitationNotice {
            workplace_cell: 11,
            neighbourhood_cell: 12,
            agitation_hours: 6,
            workplace_readiness: readiness,
            workplace_readiness_after_fade: readiness,
            neighbourhood_readiness: 0,
        });
        view.strike = Some(OrganizerStrikeNotice {
            call,
            pay: None,
            fund: None,
        });
    }
    next_move::of(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .expect("a campaign with a tree, agitation and strikes has a next move")
}

#[test]
fn a_first_turn_is_told_which_lines_lead_to_agitation() {
    let told = next(&mut playing(&[], 0), 0, None);
    assert_eq!(told.step, Some(Step::Line));
    assert!(
        told.words
            .contains("start with Social investigation or Workplace committees."),
        "both lead to agitation, and neither opens it itself: {}",
        told.words
    );
}

#[test]
fn a_way_that_a_held_line_shuts_is_not_offered() {
    let told = next(&mut playing(&[(LABOUR_ARISTOCRACY_THESIS, 1)], 1), 0, None);
    assert_eq!(told.step, Some(Step::Line));
    assert!(
        told.words.contains("Social investigation"),
        "{}",
        told.words
    );
    assert!(
        !told.words.contains("Workplace committees"),
        "{}",
        told.words
    );
}

#[test]
fn agitation_comes_before_the_call_and_the_call_needs_its_own_line() {
    let masses = [
        (SOCIAL_INVESTIGATION, 1),
        (FROM_THE_MASSES_TO_THE_MASSES, 2),
    ];
    assert_eq!(
        next(&mut playing(&masses, 2), 0, None).step,
        Some(Step::Agitate)
    );
    let told = next(&mut playing(&masses, 2), 3, None);
    assert_eq!(
        told.step,
        Some(Step::Line),
        "ready people still need a line"
    );
    assert!(
        told.words.contains("Workplace committees"),
        "{}",
        told.words
    );
    let both = [
        (SOCIAL_INVESTIGATION, 1),
        (FROM_THE_MASSES_TO_THE_MASSES, 2),
        (LABOUR_ARISTOCRACY_THESIS, 3),
    ];
    let told = next(&mut playing(&both, 3), 2, None);
    assert_eq!(told.step, Some(Step::Call));
    assert!(
        told.words.contains("up to 5% more pay"),
        "two steps are ready, and a step is 2.5%: {}",
        told.words
    );
}

/// A call put in this period has nobody out yet; one put in an earlier period has a close behind it to read.
#[test]
fn a_standing_call_says_people_decide_only_until_its_first_close() {
    let told = |periods_ago| {
        let mut app = playing(&[(LABOUR_ARISTOCRACY_THESIS, 1)], 1);
        let period = app
            .world()
            .resource::<OrganizerClient>()
            .view
            .as_ref()
            .expect("fixture status")
            .period;
        let call = OrganizerStrikeCall {
            asked_steps: 4,
            called_period: period - periods_ago,
            workplace: None,
            line: None,
        };
        next(&mut app, 0, Some(call))
    };
    let (new, older) = (told(0), told(1));
    for told in [&new, &older] {
        assert!(
            told.words.starts_with("Our strike call stands.")
                && told
                    .words
                    .ends_with("look into the workplace it could spread to next."),
            "{}",
            told.words
        );
        assert_eq!(told.step, Some(Step::Organize));
    }
    assert!(
        new.words.contains("decides whether to stop") && !new.words.contains("who stopped work"),
        "{}",
        new.words
    );
    assert!(
        older.words.contains("who stopped work")
            && !older.words.contains("decides whether to stop"),
        "{}",
        older.words
    );
}

/// A forecast at the workplace numbered `site` of an ask of one step, which wins after `wins_after` periods if it
/// wins.
fn forecast(site: u8, wins_after: Option<u32>) -> OrganizerStrikeForecast {
    OrganizerStrikeForecast {
        workplace: OrganizerStrikeTerms {
            site_id: [site; 32],
            unit_id: [12; 32],
        },
        rate_micros_per_hour: 25_000_000,
        hours: 40,
        strikers_pay_micros: 1_000_000_000,
        lost_profit_micros: 380_000_000,
        lost_usual_profit_micros: 380_000_000,
        finished_goods_bps: None,
        unstruck_periods: 13,
        employer_count_micros: 0,
        asks: vec![OrganizerStrikeAskForecast {
            asked_steps: 1,
            year_of_ask_micros: 0,
            periods_needed: wins_after,
            struck_without_fund: 0,
            struck_with_fund: 0,
            deciders: Vec::new(),
            periods: Vec::new(),
            wins_after,
        }],
    }
}

/// A call wins with four steps, and people are ready for two: the next move is to agitate, not to call.
#[test]
fn a_win_out_of_reach_sends_us_to_agitate_first() {
    let lines = [
        (SOCIAL_INVESTIGATION, 1),
        (FROM_THE_MASSES_TO_THE_MASSES, 2),
        (LABOUR_ARISTOCRACY_THESIS, 3),
    ];
    let told = |readiness| {
        let mut app = playing(&lines, 2);
        let mut row = forecast(1, Some(1));
        row.asks[0].asked_steps = 4;
        app.world_mut()
            .resource_mut::<OrganizerClient>()
            .view
            .as_mut()
            .expect("fixture status")
            .strike_forecast = vec![row];
        next(&mut app, readiness, None)
    };
    let short = told(2);
    assert_eq!(short.step, Some(Step::Agitate));
    assert!(
        short.words.contains("if we ask for 10%.")
            && short
                .words
                .contains("People there are ready to ask for 5%."),
        "{}",
        short.words
    );
    assert_eq!(told(4).step, Some(Step::Call));
}

#[test]
fn a_call_that_cannot_win_at_our_workplace_sends_us_to_the_countys_others() {
    let lines = [
        (SOCIAL_INVESTIGATION, 1),
        (FROM_THE_MASSES_TO_THE_MASSES, 2),
        (LABOUR_ARISTOCRACY_THESIS, 3),
    ];
    let told = |own: Option<u32>, investigated: bool, readiness: u32| {
        let mut app = playing(&lines, 2);
        {
            let mut client = app.world_mut().resource_mut::<OrganizerClient>();
            let view = client.view.as_mut().expect("fixture status");
            let there = forecast(2, Some(1));
            view.strike_forecast = vec![forecast(1, own)];
            view.county_workplaces = vec![OrganizerCountyWorkplace {
                workplace: there.workplace,
                label: "The mill".into(),
            }];
            if investigated {
                view.investigated_workplaces = vec![OrganizerInvestigatedWorkplace {
                    workplace: there.workplace,
                    period: 2,
                }];
            }
            view.county_forecast = vec![there];
        }
        next(&mut app, readiness, None)
    };
    assert_eq!(told(Some(3), false, 2).step, Some(Step::Call));
    let unknown = told(None, false, 2);
    assert_eq!(
        told(None, false, 0),
        unknown,
        "with nobody ready, we still look for a strike that wins before we agitate"
    );
    assert_eq!(told(Some(3), false, 0).step, Some(Step::Agitate));
    let unready = told(None, true, 0);
    assert_eq!(
        unready.step,
        Some(Step::Agitate),
        "with nobody ready we would invite nobody there: {}",
        unready.words
    );
    assert!(unready.words.contains("A strike would win at The mill"));
    assert_eq!(unknown.step, Some(Step::Organize));
    assert!(
        unknown
            .words
            .contains("Investigate the county's other workplaces")
            && unknown.words.contains("Start with The mill.")
            && !unknown.words.contains("would win at"),
        "we are told where to look first, and not what a call there would do: {}",
        unknown.words
    );
    let known = told(None, true, 2);
    assert_eq!(known.step, Some(Step::Organize));
    assert!(
        known.words.contains("A strike would win at The mill"),
        "{}",
        known.words
    );
}

/// Two landlords a strike can beat in `app`'s view, at 22 and at 16 homes, with `organized` and `striking` homes at
/// the first, Linwood, and what we did there lately, oldest first.
fn at_linwood(app: &mut App, organized: u64, striking: u64, acts: &[OrganizerChoice]) {
    let landlord = |landlord, organized, striking, needed| OrganizerLandlord {
        landlord,
        homes: 48,
        let_homes: 45,
        behind: 3,
        filed: 0,
        ordered: 0,
        evicted: 0,
        stopped: 0,
        closed_to_a_record: 23,
        organized,
        striking,
        strike_periods: u64::from(striking > 0),
        strike_end: None,
        sitting_rent_micros: 780_000_000,
        asking_rent_micros: 780_000_000,
        mortgage_due_micros: 36 * 780_000_000,
        homes_to_win: (striking == 0).then_some(needed),
        withheld_micros: 0,
        receiver: false,
    };
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    let view = client.view.as_mut().expect("fixture status");
    view.county_landlords = [(7, "Linwood"), (8, "The owner of the Seven Mile flats")]
        .map(|(landlord, label)| OrganizerCountyLandlord {
            landlord,
            label: label.into(),
            many: false,
        })
        .to_vec();
    view.landlords = vec![landlord(7, organized, striking, 22), landlord(8, 0, 0, 16)];
    let actor_id = view.actor_id;
    view.receipts = (1..)
        .zip(acts)
        .map(|(period, &choice)| OrganizerReceipt {
            receipt_id: [3; 32],
            commitment_id: None,
            actor_id,
            period,
            choice,
            standing_work: false,
            outcome: OrganizerOutcome::TenantsMet,
            hours_spent: 2,
            partner_actor_id: None,
            partner_response: OrganizerPartnerResponse::NotRequested,
            observation_ids: vec![],
            contact_product_id: None,
            time_use: vec![],
        })
        .collect();
}

/// A campaign on its first turns in that county, and what the home screen says beside its next move.
fn after_acts(
    organized: u64,
    striking: u64,
    acts: &[OrganizerChoice],
) -> (NextMove, Option<NextMove>, App) {
    let mut app = playing(&[], 0);
    at_linwood(&mut app, organized, striking, acts);
    let told = next(&mut app, 0, None);
    let beside = next_move::beside(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    );
    (told, beside, app)
}

const MET: OrganizerChoice = OrganizerChoice::MeetTenants { landlord: 7 };
const CALLED: OrganizerChoice = OrganizerChoice::CallRentStrike { landlord: 7 };

/// The same with the tenants of the first just met.
fn among_tenants(organized: u64, striking: u64) -> (NextMove, Option<NextMove>, App) {
    after_acts(organized, striking, &[MET])
}

#[test]
fn a_tenants_committee_is_the_next_move_at_the_count_the_engine_gives() {
    // Its lender's need alone would call seven homes enough; the count that comes with the view asks for 22.
    for organized in [7, 12, 21] {
        let (told, _, _) = among_tenants(organized, 0);
        assert!(
            told.words
                .starts_with("Go on meeting the tenants of Linwood"),
            "{organized} homes win nothing: {}",
            told.words
        );
    }
    let (ready, beside, _) = among_tenants(22, 0);
    assert_eq!(ready.step, Some(Step::Tenants));
    assert_eq!(
        ready.words,
        "22 of 45 homes at Linwood are in the tenants' committee. As things stand, the landlord has to give way if they all hold back rent. We can call a rent strike."
    );
    assert_eq!(beside, None, "the next move is the tenants' already");
    let (on_strike, beside, _) = among_tenants(22, 22);
    assert_eq!(on_strike.step, Some(Step::Line), "one strike at a time");
    assert_eq!(beside, None, "one strike at a time");
}

#[test]
fn a_committee_is_named_again_only_once_its_tenants_are_met_again() {
    let told = |acts: &[OrganizerChoice]| after_acts(22, 0, acts).0.words;
    let next_landlord = "Meet the tenants of the owner of the Seven Mile flats.";
    assert!(
        told(&[MET, CALLED]).contains(next_landlord),
        "a strike already called is not named again"
    );
    assert!(
        told(&[]).starts_with(next_landlord),
        "an old committee hides nothing once its meetings are long past"
    );
    assert!(
        told(&[CALLED, MET]).starts_with("22 of 45 homes at Linwood"),
        "tenants met again can strike again"
    );
}

#[test]
fn the_first_turns_name_the_nearest_win_and_the_line_to_take_up_beside_it() {
    let (told, beside, mut app) = among_tenants(0, 0);
    assert_eq!(told.step, Some(Step::Tenants));
    assert_eq!(
        told.words,
        "Meet the tenants of the owner of the Seven Mile flats. As things stand, if 16 of its 45 homes hold back rent, the landlord has to give way."
    );
    let line = beside.expect("the way at work stands beside it");
    assert_eq!(line.step, Some(Step::Line));
    assert!(line
        .words
        .contains("Social investigation or Workplace committees"));
    // Once a committee has begun, it is the one to go on with.
    let (begun, _, _) = among_tenants(12, 0);
    assert_eq!(
        Some(begun.words.as_str()),
        Some("Go on meeting the tenants of Linwood: 12 homes are in their committee. As things stand, if 22 of its 45 homes hold back rent, the landlord has to give way.")
    );
    // Nothing is known of a landlord before the first period closes, and none is named that no strike would beat.
    for known in [true, false] {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        if known {
            for row in &mut view.landlords {
                row.homes_to_win = None;
            }
        } else {
            view.landlords.clear();
        }
        let client = app.world().resource::<OrganizerClient>();
        let session = app.world().resource::<ObserverSession>();
        assert_eq!(next_move::beside(client, session), None);
        assert_eq!(
            next_move::of(client, session).and_then(|next| next.step),
            Some(Step::Line),
            "with no landlord to beat, the way at work is the next move"
        );
    }
}

/// A strike at work is the nearer win once we can call it where it wins, though people still have to be made ready. Until
/// then the tenants are, and the way at work stands beside them.
#[test]
fn a_win_at_work_leads_only_once_we_can_call_it() {
    let lines = [
        (SOCIAL_INVESTIGATION, 1),
        (FROM_THE_MASSES_TO_THE_MASSES, 2),
        (LABOUR_ARISTOCRACY_THESIS, 3),
    ];
    let told = |lines: &[_], wins: Option<u32>| {
        let mut app = playing(lines, 2);
        at_linwood(&mut app, 0, 0, &[]);
        app.world_mut()
            .resource_mut::<OrganizerClient>()
            .view
            .as_mut()
            .expect("fixture status")
            .strike_forecast = vec![forecast(1, wins)];
        let next = next(&mut app, 0, None);
        let beside = next_move::beside(
            app.world().resource::<OrganizerClient>(),
            app.world().resource::<ObserverSession>(),
        );
        [Some(next), beside].map(|told| told.and_then(|told| told.step))
    };
    let tenants = Some(Step::Tenants);
    assert_eq!(told(&lines, Some(1)), [Some(Step::Agitate), tenants]);
    assert_eq!(told(&lines, None), [tenants, Some(Step::Agitate)]);
    assert_eq!(
        told(&lines[..2], Some(1)),
        [tenants, Some(Step::Agitate)],
        "a strike we can't call is no win yet"
    );
}

/// In the period of a win the advice starts from the result, and what to do next follows it (ADR410 L11).
#[test]
fn the_advice_of_the_period_a_strike_is_won_starts_from_the_result() {
    let lines = [(SOCIAL_INVESTIGATION, 1)];
    let without = next(&mut playing(&lines, 2), 0, None);
    let mut app = playing(&lines, 2);
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        let next_period = view.period + 1;
        view.won_contracts = vec![babylon_practice_contract::OrganizationContract::won(
            [21; 32],
            [12; 32],
            next_period,
            1_250_000,
        )
        .expect("a term")];
    }
    let told = next(&mut app, 0, None);
    assert!(
        told.words.starts_with("We won the strike at "),
        "{}",
        told.words
    );
    assert!(told.words.ends_with(&without.words), "{}", told.words);
    assert_eq!(told.step, without.step);
}

#[test]
fn a_campaign_without_a_tree_names_no_next_move() {
    let app = fixture(Vec::new());
    assert_eq!(
        next_move::of(
            app.world().resource::<OrganizerClient>(),
            app.world().resource::<ObserverSession>(),
        ),
        None
    );
}

#[test]
fn the_home_screens_control_drafts_the_agitation_it_names() {
    let masses = [
        (SOCIAL_INVESTIGATION, 1),
        (FROM_THE_MASSES_TO_THE_MASSES, 2),
    ];
    let mut app = playing(&masses, 2);
    assert_eq!(next(&mut app, 0, None).step, Some(Step::Agitate));
    app.update();
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    let here = workspace::sited(
        client.view.as_ref().expect("fixture status"),
        AGITATE_AT_WORKPLACE,
    );
    let agitate = OrganizerAction::Choose(here);
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    assert!(
        ui::enabled(agitate, client, session),
        "the act is open to us"
    );
    assert!(
        next_move::offers(here, client, session),
        "the home screen offers it"
    );
    app.world_mut().write_message(agitate);
    app.update();
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    assert!(
        matches!(client.choice(), OrganizerChoice::Agitate { .. }),
        "the control drafts the act: {:?}",
        client.choice()
    );
    let told = next(&mut app, 0, None);
    assert_eq!(told.step, None, "a picked plan is looked over next");
    // Agitation stays picked from period to period, and no line of ours calls a strike yet: the plan names the two
    // that do.
    let told = next(&mut app, 2, None);
    assert_eq!(told.step, Some(Step::Line));
    for words in [
        "People at the workplace are ready to act.",
        "Labour aristocracy thesis",
        "Workplace committees",
        "The plan picked now is to agitate again",
    ] {
        assert!(told.words.contains(words), "{words:?} in {}", told.words);
    }
}

#[test]
fn agitation_carried_from_period_to_period_does_not_hide_the_call_it_opens() {
    let lines = [
        (SOCIAL_INVESTIGATION, 1),
        (FROM_THE_MASSES_TO_THE_MASSES, 2),
        (LABOUR_ARISTOCRACY_THESIS, 3),
    ];
    let mut app = playing(&lines, 2);
    // The home screen offers agitation while nobody is ready, so the plan is picked then.
    next(&mut app, 0, None);
    app.update();
    app.update();
    let here = workspace::sited(
        app.world()
            .resource::<OrganizerClient>()
            .view
            .as_ref()
            .expect("fixture status"),
        AGITATE_AT_WORKPLACE,
    );
    app.world_mut().write_message(OrganizerAction::Choose(here));
    app.update();
    app.update();
    let told = next(&mut app, 2, None);
    assert_eq!(told.step, Some(Step::Call));
    assert!(
        told.words
            .contains("The plan picked now is to agitate again"),
        "{}",
        told.words
    );
    // Nor does it hide a tenants' committee that is ready.
    at_linwood(&mut app, 22, 0, &[MET]);
    let told = next(&mut app, 2, None);
    assert_eq!(told.step, Some(Step::Tenants));
    assert!(
        told.words
            .contains("The plan picked now is to agitate again"),
        "{}",
        told.words
    );
}

#[test]
fn a_saved_order_for_a_line_that_is_not_open_says_it_spends_nothing() {
    let app = playing(&[(BINDING_MEETINGS, 2)], 0);
    let view = app
        .world()
        .resource::<OrganizerClient>()
        .view
        .as_ref()
        .expect("fixture status");
    let saved = declare(CRITICISM_AND_SELF_CRITICISM);
    assert!(doctrine::not_open(view, saved));
    assert_eq!(doctrine::declaration_hours(view, saved), Some(0));
    let open = declare(SOCIAL_INVESTIGATION);
    assert!(!doctrine::not_open(view, open));
    assert_eq!(doctrine::declaration_hours(view, open), Some(4));
}

#[test]
fn a_landlords_name_goes_on_in_lower_case_inside_a_sentence() {
    let (_, _, app) = among_tenants(0, 0);
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    assert_eq!(
        tenants::landlord_name(view, 8),
        "the owner of the Seven Mile flats"
    );
    assert_eq!(tenants::landlord_name(view, 7), "Linwood");
}

/// The owner is named where we are first sent to its tenants, and after that its homes go by their own name.
#[test]
fn once_the_owner_is_named_its_homes_go_by_their_own_name() {
    let met = OrganizerChoice::MeetTenants { landlord: 8 };
    let (told, _, mut app) = after_acts(0, 0, &[met]);
    assert!(told
        .words
        .starts_with("Meet the tenants of the owner of the Seven Mile flats."));
    let mut say = |organized, striking| {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.landlords[1].organized = organized;
        view.landlords[1].striking = striking;
        let news = tenants::our_strike(view);
        let next = tenants::ready_committee(view).or_else(|| tenants::whom_to_meet(view));
        news.or(next).expect("words on the home screen")
    };
    assert!(say(12, 0).starts_with(
        "Go on meeting the tenants of the Seven Mile flats: 12 homes are in their committee."
    ));
    assert!(say(16, 0)
        .starts_with("16 of 45 homes at the Seven Mile flats are in the tenants' committee."));
    assert!(say(16, 16).starts_with("RENT STRIKE at the Seven Mile flats: 16 homes"));
}

/// The crew that leaves unless we go back this period leads the home screen, except where a strike can be called. Then it
/// stands beside the call, and it never stands there twice.
#[test]
fn a_crew_about_to_leave_leads_the_home_screen_at_the_last_chance() {
    let lines = [
        (SOCIAL_INVESTIGATION, 1),
        (FROM_THE_MASSES_TO_THE_MASSES, 2),
        (LABOUR_ARISTOCRACY_THESIS, 3),
    ];
    let told = |talked: u64, readiness: u32| {
        let mut app = playing(&lines, 2);
        let crew = organize_sites_tests::crew_talked_with_in(talked);
        {
            let mut client = app.world_mut().resource_mut::<OrganizerClient>();
            let view = client.view.as_mut().expect("fixture status");
            view.strike_forecast = vec![forecast(1, Some(3))];
            view.period = crew.period;
            view.meeting = crew.meeting;
            view.organizing_demands = crew.organizing_demands;
        }
        {
            let mut session = app.world_mut().resource_mut::<ObserverSession>();
            session.viewed_tick = crew.period;
            session.durable_tick = crew.period;
        }
        let next = next(&mut app, readiness, None);
        let beside = next_move::about_to_leave(
            app.world().resource::<OrganizerClient>(),
            app.world().resource::<ObserverSession>(),
        );
        (next, beside)
    };
    let (next, beside) = told(8, 0);
    assert!(next.words.contains("leave in period 22"), "{}", next.words);
    assert_eq!(next.step, Some(Step::Organize));
    assert_eq!(beside, None, "the next move says it");
    let (next, beside) = told(8, 2);
    assert_eq!(next.step, Some(Step::Call), "{}", next.words);
    assert!(beside
        .is_some_and(|beside| beside.words.contains("leave in period 22")
            && beside.step == Some(Step::Organize)));
    let (next, beside) = told(10, 0);
    assert_eq!(next.step, Some(Step::Agitate), "{}", next.words);
    assert!(beside.is_some_and(|beside| beside.words.contains("leave in period 24")));
}
