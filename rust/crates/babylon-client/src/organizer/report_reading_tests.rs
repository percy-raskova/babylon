//! Selected report identity, real glyphs and reading continuity.
use super::OrganizerInspectorRoot;
use super::Scope;
use super::{
    county_tests, tests, ActionButton, Destination, DispatchDestination, OrganizerAction, TextPart,
    WikiWayIn,
};
use crate::atlas::CountyAtlas;
use crate::class_graph::read::wayne;
use crate::navigation::support;
use crate::navigation::Navigate;
use crate::navigation::NavigationSnapshot;
use crate::navigation::Place;
use crate::navigation::PopoverKind;
use crate::navigation::Workspace;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_ui::{ObserverCommand, ObserverFrame};
use crate::organizer::tests as organizer_fixtures;
use crate::organizer::{OrganizerClient, OrganizerInspector};
use crate::selection::Selection;
use crate::visit_history::position::ReadingRegion;
use crate::visit_history::NavigationAction;
use crate::visit_history::NavigationButton;
use crate::wiki::nav::WikiPageRequested;
use babylon_persistence::runtime_session::{
    OrganizerObservation, OrganizerReport, OrganizerStrikeCall, OrganizerStrikeNotice,
};
use bevy::input_focus::InputFocus;
use bevy::prelude::*;

fn reports(client: &mut OrganizerClient) {
    let view = client.view.as_mut().expect("admitted view");
    view.workplace_partner_label = "Workplace Committee serving the eastern industrial district and its neighboring repair workplaces".into();
    view.observations = vec![
        OrganizerObservation {
            observation_id: [31; 32],
            actor_id: view.actor_id,
            subject_id: view.workplace_id,
            source_actor_id: view.workplace_partner_id,
            observed_period: 2,
            acquired_period: 3,
            receipt_id: Some([7; 32]),
            report: OrganizerReport::Work {
                performed_labor_hours: 12345,
                output_kg: 67890,
                previous_labor_hours: None,
                previous_output_kg: None,
            },
        },
        OrganizerObservation {
            observation_id: [32; 32],
            actor_id: view.actor_id,
            subject_id: view.workplace_id,
            source_actor_id: view.workplace_partner_id,
            observed_period: 3,
            acquired_period: 3,
            receipt_id: None,
            report: OrganizerReport::ReducedWork {
                previous_labor_hours: 12345,
                performed_labor_hours: 4567,
            },
        },
    ];
    view.total_observation_count = 2;
}

fn part(app: &mut App, selected: TextPart) -> Entity {
    let world = app.world_mut();
    world
        .query::<(Entity, &TextPart)>()
        .iter(world)
        .find_map(|(entity, part)| {
            (std::mem::discriminant(part) == std::mem::discriminant(&selected)).then_some(entity)
        })
        .expect("painted report part")
}

/// The scrolling region that `text` stands in, whatever it is printed on.
fn region_of(world: &World, text: Entity) -> Entity {
    std::iter::successors(world.get::<ChildOf>(text), |above| {
        world.get::<ChildOf>(above.parent())
    })
    .map(ChildOf::parent)
    .find(|above| world.get::<ReadingRegion>(*above).is_some())
    .expect("a reading stands in a region")
}

fn settle(app: &mut App) {
    for _ in 0..4 {
        app.update();
    }
}

#[test]
fn inquiry_dispatch_opens_its_exact_answer_beside_a_newer_automatic_report() {
    let (mut app, draft) = tests::admitted_scene_fixture();
    reports(&mut app.world_mut().resource_mut::<OrganizerClient>());
    settle(&mut app);
    let link = {
        let world = app.world_mut();
        world
            .query::<&ActionButton>()
            .iter(world)
            .find_map(|button| match button.0 {
                OrganizerAction::Follow(link)
                    if link.destination
                        == Destination::Detail(DispatchDestination::Report([31; 32])) =>
                {
                    Some(link)
                }
                _ => None,
            })
            .expect("actual dispatch report action")
    };
    let dispatch = part(&mut app, TextPart::Aftermath);
    let text = &app.world().get::<Text>(dispatch).expect("dispatch").0;
    assert!(
        text.contains("12,345 labor-hours of work made 67,890 kg."),
        "acquired answer belongs in dispatch: {text}"
    );
    app.world_mut().write_message(OrganizerAction::Follow(link));
    settle(&mut app);
    let body = part(&mut app, TextPart::InspectorBody);
    let text = &app.world().get::<Text>(body).expect("report").0;
    assert!(
        text.starts_with("The people there worked 12,345 hours and made 67,890 kg."),
        "{text}"
    );
    assert!(
        text.contains("They saw it in period 2, and we heard in period 3"),
        "{text}"
    );
    assert!(
        !text.contains(&"1f".repeat(32)) && !text.contains(&"07".repeat(32)),
        "technical locators stay out of the report reading"
    );
    assert!(
        !text.contains("4,567"),
        "newer automatic facts cannot replace requested facts"
    );
    assert_eq!(
        app.world()
            .resource::<OrganizerClient>()
            .selected_evidence_id(3),
        Some([31; 32])
    );
    app.world_mut()
        .write_message(OrganizerAction::CloseInspector);
    settle(&mut app);
    assert_eq!(app.world().resource::<OrganizerClient>().draft, draft);
}

fn assert_return_visible(app: &mut App, bounds: Rect) {
    for action in [NavigationAction::Back, NavigationAction::Home] {
        let label = {
            let world = app.world_mut();
            world
                .query::<(Entity, &NavigationButton, &Children)>()
                .iter(world)
                .find_map(|(entity, button, children)| {
                    if button.0 != action {
                        return None;
                    }
                    let mut cursor = Some(entity);
                    while let Some(current) = cursor {
                        if world.get::<OrganizerInspectorRoot>(current).is_some() {
                            return Some(children[0]);
                        }
                        cursor = world.get::<ChildOf>(current).map(ChildOf::parent);
                    }
                    None
                })
                .expect("fixed native inspector navigation control")
        };
        tests::assert_glyphs_in(app, label, bounds);
    }
}

#[derive(Clone, Copy, Debug)]
enum InterfaceSize {
    Standard,
    Larger,
}

fn measured_report(viewport: UVec2, size: InterfaceSize) -> App {
    use bevy::asset::AssetApp as _;
    let mut app = tests::measured_board(viewport, 1.0, matches!(size, InterfaceSize::Larger), true);
    app.init_asset::<Image>()
        .init_asset::<TextureAtlasLayout>()
        .add_systems(
            PostUpdate,
            bevy::ui::widget::text_system.after(bevy::ui::ui_layout_system),
        );
    crate::observer_ui::tests::install_resource_header_fixture(&mut app, viewport);
    app.add_message::<OrganizerAction>()
        .add_message::<Navigate>()
        .add_message::<WikiPageRequested>()
        .add_message::<ObserverCommand>()
        .add_systems(Update, super::actions.in_set(ObserverSet::Input))
        .configure_sets(Update, (ObserverSet::Input, ObserverSet::Paint).chain());
    reports(&mut app.world_mut().resource_mut::<OrganizerClient>());
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .open_evidence_report([31; 32], 3);
    app.world_mut()
        .write_message(OrganizerAction::Inspect(OrganizerInspector::Evidence));
    settle(&mut app);
    app
}

#[test]
fn report_answers_render_initially_and_last_evidence_is_reachable_at_actual_interface_sizes() {
    for (viewport, size, scale) in [
        (UVec2::new(1366, 768), InterfaceSize::Standard, 1.0_f32),
        (UVec2::new(1366, 768), InterfaceSize::Larger, 1.15),
        (UVec2::new(1920, 1080), InterfaceSize::Standard, 1.25),
        (UVec2::new(1920, 1080), InterfaceSize::Larger, 1.4375),
    ] {
        let mut app = measured_report(viewport, size);
        assert_eq!(
            app.world().resource::<UiScale>().0.to_bits(),
            scale.to_bits()
        );
        let title = part(&mut app, TextPart::InspectorTitle);
        let body = part(&mut app, TextPart::InspectorBody);
        let reading = region_of(app.world(), body);
        let title_text = &app.world().get::<Text>(title).expect("title").0;
        assert!(
            title_text.contains("Work and output"),
            "selected kind: {title_text}"
        );
        let text = &app.world().get::<Text>(body).expect("answer").0;
        assert!(
            text.starts_with("The people there worked 12,345 hours and made 67,890 kg."),
            "{text}"
        );
        let viewport_rect = Rect::from_corners(Vec2::ZERO, viewport.as_vec2());
        tests::assert_glyphs_in(&app, title, viewport_rect);
        let bounds = tests::workspace_rect(&app, reading).intersect(viewport_rect);
        let glyphs = tests::glyph_rects(&app, body);
        assert!(
            !glyphs.is_empty(),
            "the numerical answer renders real glyphs"
        );
        for glyph in glyphs.iter().take(53) {
            assert!(
                (glyph.intersect(bounds).size() - glyph.size())
                    .abs()
                    .max_element()
                    < 1.1,
                "initial answer clipped at {viewport:?}, size={size:?}: {glyph:?}, {bounds:?}"
            );
        }
        app.world_mut()
            .get_mut::<ScrollPosition>(reading)
            .expect("scroll")
            .0
            .y = f32::MAX;
        settle(&mut app);
        let last = tests::glyph_rects(&app, body)
            .last()
            .copied()
            .expect("final evidence glyph");
        assert!(
            (last.intersect(bounds).size() - last.size())
                .abs()
                .max_element()
                < 1.1,
            "final evidence unreachable: {last:?} in {bounds:?}"
        );
        assert_return_visible(&mut app, viewport_rect);
        app.world_mut()
            .write_message(OrganizerAction::PreviousEvidence);
        settle(&mut app);
        assert_eq!(
            app.world()
                .resource::<OrganizerClient>()
                .selected_evidence_id(3),
            Some([32; 32])
        );
        assert_eq!(
            app.world()
                .get::<ScrollPosition>(reading)
                .expect("reset reading")
                .0
                .y,
            0.0
        );
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(body));
    }
}

/// A board left half way down does not open the next one there.
#[test]
fn each_board_opens_at_its_first_line() {
    let mut app = measured_report(UVec2::new(1366, 768), InterfaceSize::Standard);
    let body = part(&mut app, TextPart::InspectorBody);
    let reading = region_of(app.world(), body);
    let offset = |app: &App| app.world().get::<ScrollPosition>(reading).map(|at| at.0.y);
    support::show(&mut app, Place::Organizer(OrganizerInspector::Practices));
    settle(&mut app);
    app.world_mut()
        .get_mut::<ScrollPosition>(reading)
        .expect("a scroll position")
        .0
        .y = 40.0;
    settle(&mut app);
    assert_eq!(offset(&app), Some(40.0), "an open board keeps its place");
    support::show(&mut app, Place::Organizer(OrganizerInspector::CountyLedger));
    settle(&mut app);
    assert_eq!(offset(&app), Some(0.0));
}

#[test]
fn world_earned_report_summary_opens_the_ordinary_evidence_reader_and_hides_stale_facts() {
    let mut app = tests::measured_board(UVec2::new(1366, 768), 1.0, false, false);
    crate::observer_ui::tests::install_world_report_fixture(&mut app, UVec2::new(1366, 768));
    app.add_message::<OrganizerAction>()
        .add_message::<ObserverCommand>()
        .add_systems(Update, super::actions.in_set(ObserverSet::Input));
    reports(&mut app.world_mut().resource_mut::<OrganizerClient>());
    support::show(&mut app, Place::entering(Workspace::Map));
    app.world_mut()
        .resource_mut::<Selection>()
        .stand_in(Some(wayne()));
    settle(&mut app);
    let summary = {
        let world = app.world_mut();
        world
            .query::<(Entity, &Text)>()
            .iter(world)
            .find_map(|(entity, text)| text.0.starts_with("Earned reports").then_some(entity))
            .expect("actual World development text reads earned organizer knowledge")
    };
    let text = &app.world().get::<Text>(summary).expect("World summary").0;
    assert!(
        text.contains(": 12,345 labor-hours of work made 67,890 kg. (Period 2)"),
        "{text}"
    );
    assert!(
        text.contains(": work fell to 4,567 labor-hours from 12,345. (Period 3)"),
        "{text}"
    );
    assert!(
        app.world().resource::<ObserverFrame>().0.is_none(),
        "no broad production source needed"
    );
    let draft = app.world().resource::<OrganizerClient>().draft.clone();
    app.world_mut().resource_mut::<ObserverSession>().playing = true;
    // Organize closes the lens picker, and the reports open from there.
    crate::navigation::support::put_at_keeping_place(
        &mut app,
        NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
    );
    for action in [
        OrganizerAction::Open,
        OrganizerAction::Inspect(OrganizerInspector::Evidence),
    ] {
        app.world_mut().write_message(action);
        settle(&mut app);
    }
    assert_eq!(
        crate::navigation::support::position(&app),
        NavigationSnapshot::in_game_at(Place::Organizer(OrganizerInspector::Evidence))
    );
    assert_eq!(crate::navigation::support::refusals(&app), 0);
    assert!(!app.world().resource::<ObserverSession>().playing);
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Evidence
    );
    assert_eq!(app.world().resource::<OrganizerClient>().draft, draft);
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .viewed_tick = 2;
    settle(&mut app);
    let text = &app.world().get::<Text>(summary).expect("World summary").0;
    assert!(
        !text.contains("67,890") && !text.contains("4,567"),
        "current knowledge cannot leak to historical World: {text}"
    );
}

#[derive(Resource, Default)]
struct Requested(Option<u64>);

#[test]
fn disclosed_partner_report_routes_to_that_organization_and_withholding_keeps_scene_nodes() {
    use crate::organizer::scene::{OrganizerScene, OrganizerSubject};
    use crate::organizer::ui::{OrganizerArchiveRequested, OrganizerArchiveTarget};
    use babylon_persistence::runtime_session::OrganizerSnapshot;
    let captured: OrganizerSnapshot = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../babylon-persistence/tests/fixtures/national_organizer_pending_v20.json"
    )))
    .expect("actual pending national disclosure");
    let actor = captured.view.aid_partners[1].actor_id;
    let mut report = captured
        .view
        .observations
        .iter()
        .find(|r| r.subject_id == actor && r.observed_period == 1)
        .expect("real shared report")
        .clone();
    let scene = OrganizerScene::from_disclosure(&captured.view, &captured.body);
    let mut withheld = captured.view.clone();
    withheld.observations.retain(|r| r.subject_id != actor);
    withheld.total_observation_count =
        u32::try_from(withheld.observations.len()).expect("bounded observations");
    let private = OrganizerScene::from_disclosure(&withheld, &captured.body);
    assert_eq!(scene, private);
    assert_eq!(
        scene
            .nodes
            .iter()
            .filter(|n| n.subject == OrganizerSubject::AidPartner(actor))
            .count(),
        1
    );
    let (mut app, _) = tests::admitted_scene_fixture();
    app.init_resource::<Requested>().add_observer(
        |event: On<OrganizerArchiveRequested>, mut request: ResMut<Requested>| {
            if let OrganizerArchiveTarget::PartnerOrganization(id) = event.target {
                request.0 = Some(id);
            }
        },
    );
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("admitted identity");
        report.actor_id = view.actor_id;
        view.aid_partners = captured.view.aid_partners;
        view.observations.push(report.clone());
        assert!(client.lawful_evidence(report.observation_id, 0).is_none());
        assert!(client.open_evidence_report(report.observation_id, 3));
    }
    support::show(&mut app, Place::Organizer(OrganizerInspector::Evidence));
    app.world_mut()
        .write_message(OrganizerAction::ArchiveReport);
    settle(&mut app);
    assert_eq!(app.world().resource::<Requested>().0, Some(actor));
}

#[test]
fn partner_comparison_requires_a_prior_acquired_topic_for_the_same_reader() {
    use babylon_persistence::runtime_session::{
        OrganizerPartnerFacts, OrganizerReport, OrganizerSnapshot,
    };
    let snapshot: OrganizerSnapshot = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../babylon-persistence/tests/fixtures/national_organizer_pending_v20.json"
    )))
    .expect("actual national disclosure");
    let mut view = snapshot.view;
    let prior = view
        .observations
        .iter()
        .find(|r| {
            matches!(
                r.report,
                OrganizerReport::Partner {
                    facts: OrganizerPartnerFacts::FoodProvision { .. },
                    ..
                }
            )
        })
        .expect("first completed food report")
        .clone();
    assert!(super::presentation::observation(&view, &prior, 1)
        .contains("We have no earlier report to compare it with"));
    let mut current = prior.clone();
    current.observed_period = 2;
    current.acquired_period = 2;
    let detail = |view: &_| super::presentation::observation(view, &current, 2);
    view.observations = vec![prior.clone()];
    assert!(detail(&view).contains("Before that, in period 1"));
    view.observations[0].acquired_period = 3;
    assert!(detail(&view).contains("We have no earlier report to compare it with"));
    view.observations[0] = prior;
    view.observations[0].actor_id += 1;
    assert!(detail(&view).contains("We have no earlier report to compare it with"));
}

#[test]
fn scoped_opening_dossier_selects_only_the_known_subject_and_world_names_its_scope() {
    use crate::organizer::scene::OrganizerSubject;
    use babylon_persistence::runtime_session::OrganizerSnapshot;
    use bevy::ecs::system::RunSystemOnce;
    let captured: OrganizerSnapshot = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../babylon-persistence/tests/fixtures/national_organizer_opening_v20.json"
    )))
    .expect("actual opening disclosure");
    let partners = captured.view.aid_partners.clone();
    let workplace = captured.view.workplace_id;
    let committee = captured.view.workplace_partner_id;
    let (mut app, _) = tests::admitted_scene_fixture();
    let mut session = app.world_mut().resource_mut::<ObserverSession>();
    session.viewed_tick = 0;
    session.durable_tick = 0;
    let context = session.context();
    let campaign = *session.campaign.as_uuid().as_bytes();
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    client.view = Some(captured.view);
    client.body_durable_tick = Some(0);
    client.body_context = Some(context);
    let mut scope = captured.body_scope;
    scope.campaign_id = campaign;
    client.body_scope = Some(scope);
    for subject in [
        OrganizerSubject::Workplace(workplace),
        OrganizerSubject::WorkplaceCommittee(committee),
        OrganizerSubject::AidPartner(partners[0].actor_id),
        OrganizerSubject::AidPartner(partners[1].actor_id),
    ] {
        app.world_mut()
            .resource_mut::<OrganizerClient>()
            .selected_subject = Some(subject);
        let reading = app
            .world_mut()
            .run_system_once(|scope: Scope| super::board::subject_reading(&scope))
            .expect("visible subject reading");
        support::show(&mut app, Place::Organizer(OrganizerInspector::Closed));
        app.world_mut()
            .write_message(OrganizerAction::InspectSubjectEvidence);
        app.update();
        let client = app.world().resource::<OrganizerClient>();
        assert_eq!(
            support::position(&app).inspector(),
            OrganizerInspector::Evidence
        );
        let visible = client.evidence_ids(0);
        if let OrganizerSubject::AidPartner(id) = subject {
            let expected = partners
                .iter()
                .find(|p| p.actor_id == id)
                .expect("known partner");
            assert_eq!(visible.len(), 1);
            assert_eq!(
                client
                    .lawful_evidence(visible[0], 0)
                    .expect("selected partner report")
                    .subject_id,
                id
            );
            assert!(
                reading.contains("in the house, and need") && reading.contains(&expected.label),
                "{reading}"
            );
            assert!(!reading.contains(
                &partners
                    .iter()
                    .find(|p| p.actor_id != id)
                    .expect("other partner")
                    .label
            ));
        } else {
            assert_eq!(visible.len(), 0);
            assert!(!reading.contains("in the house, and need"), "{reading}");
        }
    }
    let world = super::copy::world_reports(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .expect("earned World summary");
    assert!(partners.iter().all(|p| world.contains(&p.label)));
    assert!(!world.contains("This is workplace report scope"));
}

#[test]
fn the_report_view_offers_the_organization_wiki_way_in() {
    let mut app = measured_report(UVec2::new(1366, 768), InterfaceSize::Standard);
    let offered = {
        let world = app.world_mut();
        world
            .query::<&ActionButton>()
            .iter(world)
            .any(|button| button.0 == OrganizerAction::OpenOrganizationWiki)
    };
    assert!(
        offered,
        "the report view offers the organization wiki way-in"
    );
}

/// Every organization page request, copied in the frame that wrote it. How long a message
/// survives depends on the wall clock, so the test reads this record and not the queue.
#[derive(Resource, Default)]
struct RecordedPageRequests(Vec<(String, String, Option<String>)>);

fn record_page_requests(
    mut requests: MessageReader<WikiPageRequested>,
    mut recorded: ResMut<RecordedPageRequests>,
) {
    for request in requests.read() {
        let subject = request.target.subject();
        recorded.0.push((
            subject.kind().as_str().to_owned(),
            subject.id().to_string(),
            request.target.label().map(str::to_owned),
        ));
    }
}

#[test]
fn opening_the_organization_wiki_lands_on_the_collective_page() {
    let mut app = measured_report(UVec2::new(1366, 768), InterfaceSize::Standard);
    app.init_resource::<RecordedPageRequests>()
        .add_systems(Update, record_page_requests);
    let view = app
        .world()
        .resource::<OrganizerClient>()
        .view
        .clone()
        .expect("admitted view");
    app.world_mut()
        .write_message(OrganizerAction::OpenOrganizationWiki);
    settle(&mut app);
    assert_eq!(support::position(&app).workspace(), Some(Workspace::Map));
    assert!(support::position(&app).shows_dossier());
    let requested = &app.world().resource::<RecordedPageRequests>().0;
    assert_eq!(requested.len(), 1, "one organization page request");
    assert_eq!(requested[0].0, "organization");
    assert_eq!(requested[0].1, view.actor_id.to_string());
    assert_eq!(
        requested[0].2.as_deref(),
        Some(view.organization_label.as_str())
    );
}

/// The report reading with every subject that has a wiki page named by the view: a visit of
/// City PD on record, a standing call at the organization's own workplace and a county review.
fn report_knowing_every_page() -> App {
    let mut app = measured_report(UVec2::new(1366, 768), InterfaceSize::Standard);
    app.init_resource::<RecordedPageRequests>()
        .add_systems(Update, record_page_requests);
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    client.city_pd_encounters = vec![organizer_fixtures::encounter_fixture()];
    client.county_review = Some(county_tests::fixture());
    client.view.as_mut().expect("admitted view").strike = Some(OrganizerStrikeNotice {
        call: Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 3,
            workplace: None,
            line: None,
        }),
        pay: None,
        fund: None,
    });
    app
}

#[test]
fn each_wiki_way_in_lands_on_the_page_of_its_subject_in_the_archive() {
    for way_in in WikiWayIn::ALL {
        let mut app = report_knowing_every_page();
        let view = app
            .world()
            .resource::<OrganizerClient>()
            .view
            .clone()
            .expect("admitted view");
        let county = {
            let atlas = app.world().resource::<CountyAtlas>();
            let index = atlas.index_of_fips("26163").expect("Wayne County");
            atlas.county(index).expect("Wayne County").name.to_owned()
        };
        let expected = match way_in {
            WikiWayIn::Agency => ("agency", "94".to_owned(), "City PD".to_owned()),
            WikiWayIn::Stoppage => (
                "stoppage",
                format!("{}-3", view.actor_id),
                format!("Stoppage at {}", view.workplace_label),
            ),
            WikiWayIn::County => ("county", "26163".to_owned(), county),
            WikiWayIn::Workplace => (
                "workplace",
                view.workplace_id.to_string(),
                view.workplace_label.clone(),
            ),
        };
        app.world_mut()
            .write_message(OrganizerAction::OpenWikiPage(way_in));
        settle(&mut app);
        assert_eq!(
            support::position(&app).workspace(),
            Some(Workspace::Map),
            "{way_in:?}"
        );
        assert!(support::position(&app).shows_dossier(), "{way_in:?}");
        assert_eq!(
            app.world().resource::<RecordedPageRequests>().0,
            vec![(expected.0.to_owned(), expected.1, Some(expected.2))],
            "{way_in:?}"
        );
    }
}

#[test]
fn a_wiki_way_in_whose_subject_the_view_does_not_name_opens_nothing() {
    let mut app = measured_report(UVec2::new(1366, 768), InterfaceSize::Standard);
    app.init_resource::<RecordedPageRequests>()
        .add_systems(Update, record_page_requests);
    // The fixture's status carries a visit of City PD; without it the view names no agency.
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .city_pd_encounters
        .clear();
    for way_in in [WikiWayIn::Agency, WikiWayIn::Stoppage, WikiWayIn::County] {
        app.world_mut()
            .write_message(OrganizerAction::OpenWikiPage(way_in));
        settle(&mut app);
        assert_eq!(
            support::position(&app).workspace(),
            Some(Workspace::Organizer),
            "{way_in:?}"
        );
        assert!(
            app.world().resource::<RecordedPageRequests>().0.is_empty(),
            "{way_in:?} has no page before the view names its subject"
        );
    }
}

#[test]
fn a_reading_comes_on_the_paper_of_whoever_wrote_it() {
    use babylon_interface::theme::{CardStock, PrintedStock};
    let mut app = measured_report(UVec2::new(1366, 768), InterfaceSize::Standard);
    let body = part(&mut app, TextPart::InspectorBody);
    let sheet = app
        .world()
        .get::<ChildOf>(body)
        .expect("a reading lies on its sheet")
        .parent();
    let paper = |app: &App| {
        app.world()
            .get::<PrintedStock>(sheet)
            .map(|paper| paper.stock)
    };
    assert_eq!(
        paper(&app),
        Some(CardStock::Clipping),
        "a report is cut out"
    );
    support::show(&mut app, Place::Organizer(OrganizerInspector::CountyLedger));
    settle(&mut app);
    assert_eq!(paper(&app), Some(CardStock::Form), "the county keeps forms");
    support::show(&mut app, Place::Organizer(OrganizerInspector::Meeting));
    settle(&mut app);
    assert_eq!(
        paper(&app),
        None,
        "our own business is written on the plate"
    );
}
