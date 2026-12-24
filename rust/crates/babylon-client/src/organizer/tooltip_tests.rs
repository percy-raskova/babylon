//! The organizer's tooltips: their keys, what each composes from the view, where each link
//! leads, and the way from a board control to a wiki page with the mouse.

use std::time::Duration;

use babylon_interface::kit::{KitPlugin, TooltipAnchor, TooltipBox, TooltipKey};
use babylon_interface::theme::InterfaceThemePlugin;
use babylon_practice_contract::{
    OrganizerPosition, OrganizerStateNodeUse, OrganizerStrikeCall, OrganizerStrikeNotice,
    OrganizerStrikePay, OrganizerStrikeTerms, OrganizerTenantActKind, TreeNodeId,
};
use bevy::camera::NormalizedRenderTarget;
use bevy::input::InputPlugin;
use bevy::picking::backend::{HitData, PointerHits};
use bevy::picking::pointer::{
    Location, PointerAction, PointerButton, PointerId, PointerInput, PointerLocation,
};
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use super::{Piece, Tip};
use crate::navigation::{support, NavigationPlugin, NavigationSnapshot, Place};
use crate::observer::ObserverSession;
use crate::organizer::archive_nav::WikiWayIn;
use crate::organizer::scene::OrganizerSubject;
use crate::organizer::tests as fixtures;
use crate::organizer::ui::county_tests;
use crate::organizer::ui::{ActionButton, OrganizerAction};
use crate::organizer::{OrganizerClient, OrganizerInspector};

fn every_tip() -> Vec<Tip> {
    vec![
        Tip::Subject(OrganizerSubject::Collective(90)),
        Tip::Subject(OrganizerSubject::AidPartner(7)),
        Tip::Subject(OrganizerSubject::Contributor(8)),
        Tip::Subject(OrganizerSubject::WorkplaceCommittee(92)),
        Tip::Subject(OrganizerSubject::NeighborhoodGroup(93)),
        Tip::Subject(OrganizerSubject::Workplace(91)),
        Tip::CityPd,
        Tip::Strike,
        Tip::County,
        Tip::Tenants(OrganizerTenantActKind::Met),
        Tip::Tenants(OrganizerTenantActKind::Called),
        Tip::Tenants(OrganizerTenantActKind::Ended),
        Tip::Page(WikiWayIn::Agency),
        Tip::Page(WikiWayIn::Stoppage),
        Tip::Page(WikiWayIn::County),
        Tip::Page(WikiWayIn::Workplace),
    ]
}

fn links(lines: &[Vec<Piece>]) -> Vec<Tip> {
    lines
        .iter()
        .flatten()
        .filter_map(|piece| match piece {
            Piece::Link(tip, _) => Some(*tip),
            Piece::Words(_) => None,
        })
        .collect()
}

fn shown(lines: &[Vec<Piece>]) -> String {
    lines
        .iter()
        .map(|pieces| {
            pieces
                .iter()
                .map(|piece| match piece {
                    Piece::Words(words) | Piece::Link(_, words) => words.as_str(),
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn every_tip_survives_its_key() {
    for tip in every_tip() {
        assert_eq!(Tip::from_key(&tip.key()), Some(tip), "{:?}", tip.key());
    }
    for foreign in [
        "county:26163",
        "organizer/workplace/x",
        "organizer/page/no-such-page",
        "classes/page/lumpen",
    ] {
        assert_eq!(Tip::from_key(&TooltipKey::new(foreign)), None, "{foreign}");
    }
}

#[test]
fn every_tip_composes_a_heading_and_at_least_one_line() {
    let (client, session) = super::super::tests::ready();
    for tip in every_tip() {
        let composed = super::compose(tip, &client, &session);
        assert!(!composed.heading.is_empty(), "{tip:?}");
        assert!(!composed.lines.is_empty(), "{tip:?}");
    }
}

#[test]
fn the_organization_links_its_workplace_and_only_what_it_knows() {
    let (client, session) = super::super::tests::ready();
    let composed = super::compose(
        Tip::Subject(OrganizerSubject::Collective(90)),
        &client,
        &session,
    );
    assert_eq!(composed.heading, "Fixture collective");
    assert_eq!(
        links(&composed.lines),
        vec![Tip::Subject(OrganizerSubject::Workplace(91))],
        "no City PD or stoppage link while neither is known"
    );
    assert!(shown(&composed.lines).contains("16 hours of organizing time"));
}

#[test]
fn city_pd_and_the_stoppage_appear_once_the_view_holds_them() {
    let (mut client, session) = super::super::tests::ready();
    let view = client.view.as_mut().expect("the fixture has a view");
    view.state_nodes_used = vec![OrganizerStateNodeUse {
        node: TreeNodeId::new("informant-network").expect("a valid slug"),
        first_period: 2,
    }];
    view.strike = Some(OrganizerStrikeNotice {
        call: Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 3,
            workplace: None,
            line: None,
        }),
        pay: None,
        fund: None,
    });
    view.doctrine = None;
    view.positions = vec![OrganizerPosition {
        contributor_id: 8,
        label: "Ana".into(),
        promised_hours: 6,
        concern: "Rent".into(),
        objection: String::new(),
        review_condition: String::new(),
    }];
    let organization = super::compose(
        Tip::Subject(OrganizerSubject::Collective(90)),
        &client,
        &session,
    );
    assert_eq!(
        links(&organization.lines),
        vec![
            Tip::Subject(OrganizerSubject::Workplace(91)),
            Tip::CityPd,
            Tip::Strike
        ]
    );
    let police = super::compose(Tip::CityPd, &client, &session);
    assert!(shown(&police.lines).contains("Informant network · since period 2"));
    assert_eq!(links(&police.lines), vec![Tip::County]);
    let strike = super::compose(Tip::Strike, &client, &session);
    assert!(shown(&strike.lines).contains("in period 3"));
    let contributor = super::compose(
        Tip::Subject(OrganizerSubject::Contributor(8)),
        &client,
        &session,
    );
    assert_eq!(contributor.heading, "Ana");
    assert!(shown(&contributor.lines).contains("6 hours committed"));
}

#[test]
fn a_call_elsewhere_names_that_place_and_links_no_workplace_of_ours() {
    let (mut client, session) = super::super::tests::ready();
    let view = client.view.as_mut().expect("the fixture has a view");
    view.strike = Some(OrganizerStrikeNotice {
        call: Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 3,
            workplace: Some(OrganizerStrikeTerms {
                site_id: [0xab; 32],
                unit_id: [1; 32],
            }),
            line: None,
        }),
        pay: Some(OrganizerStrikePay {
            rate_micros_per_hour: 20_000_000,
            member_hours: 40,
        }),
        fund: None,
    });
    let strike = super::compose(Tip::Strike, &client, &session);
    let text = shown(&strike.lines);
    assert!(
        text.contains("Another workplace of our members (site abababab)"),
        "{text}"
    );
    assert!(
        !text.contains("Pay now"),
        "our own workplace's pay is not that place's: {text}"
    );
    assert_eq!(
        links(&strike.lines),
        vec![Tip::Page(WikiWayIn::Stoppage)],
        "the stoppage links its own wiki page and no workplace of ours"
    );
    let ours = super::compose(
        Tip::Subject(OrganizerSubject::Workplace(91)),
        &client,
        &session,
    );
    assert!(
        !shown(&ours.lines).contains("stoppage"),
        "no call stands here"
    );
}

/// A standing call at the organization's own workplace.
fn own_call() -> OrganizerStrikeNotice {
    OrganizerStrikeNotice {
        call: Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 3,
            workplace: None,
            line: None,
        }),
        pay: None,
        fund: None,
    }
}

/// The fixture organizer once its view names every subject that has a wiki page: a visit of
/// City PD on record, a standing call and a county review.
fn knowing_all() -> (OrganizerClient, ObserverSession) {
    let (mut client, session) = fixtures::ready();
    client.city_pd_encounters = vec![fixtures::encounter_fixture()];
    client.county_review = Some(county_tests::fixture());
    client.view.as_mut().expect("the fixture has a view").strike = Some(own_call());
    (client, session)
}

#[test]
fn a_count_of_one_takes_the_singular_noun() {
    let (mut client, session) = fixtures::ready();
    client.city_pd_encounters = vec![fixtures::encounter_fixture()];
    let view = client.view.as_mut().expect("the fixture has a view");
    view.available_hours = 1;
    view.positions = vec![OrganizerPosition {
        contributor_id: 8,
        label: "Ana".into(),
        promised_hours: 1,
        concern: "Rent".into(),
        objection: String::new(),
        review_condition: String::new(),
    }];
    view.state_nodes_used = vec![OrganizerStateNodeUse {
        node: TreeNodeId::new("informant-network").expect("a valid slug"),
        first_period: 2,
    }];
    let organization = shown(
        &super::compose(
            Tip::Subject(OrganizerSubject::Collective(90)),
            &client,
            &session,
        )
        .lines,
    );
    assert!(
        organization.contains("1 hour of organizing time this period"),
        "{organization}"
    );
    assert!(
        organization.contains("1 contributor, 1 hour committed a period"),
        "{organization}"
    );
    assert!(
        organization.contains("has used 1 method on us"),
        "{organization}"
    );
    for wrong in ["1 contributors", "1 hours", "1 methods"] {
        assert!(!organization.contains(wrong), "{wrong}: {organization}");
    }
    let police = shown(&super::compose(Tip::CityPd, &client, &session).lines);
    assert!(
        police.contains("1 visit to the organization's places on record"),
        "{police}"
    );
    let contributor = shown(
        &super::compose(
            Tip::Subject(OrganizerSubject::Contributor(8)),
            &client,
            &session,
        )
        .lines,
    );
    assert!(
        contributor.contains("1 hour committed a period"),
        "{contributor}"
    );
}

#[test]
fn city_pd_counts_only_the_visits_its_wiki_page_lists() {
    let (mut client, session) = fixtures::ready();
    let mut foreign = fixtures::encounter_fixture();
    foreign.controlled_actor_id = 77;
    let mut later = fixtures::encounter_fixture();
    later.resolve_period = 4;
    client.city_pd_encounters = vec![fixtures::encounter_fixture(), foreign, later];
    let police = shown(&super::compose(Tip::CityPd, &client, &session).lines);
    assert!(
        police.contains("1 visit to the organization's places on record"),
        "a visit of another organization or of a later period is not on our record: {police}"
    );
}

#[test]
fn a_link_opens_what_stands_for_its_page_until_the_view_names_the_subject() {
    let (client, session) = fixtures::ready();
    for (tip, reading) in [
        (Tip::CityPd, OrganizerInspector::Doctrine),
        (Tip::Strike, OrganizerInspector::StrikeFund),
        (Tip::County, OrganizerInspector::CountyLedger),
        (Tip::Page(WikiWayIn::Agency), OrganizerInspector::Doctrine),
        (
            Tip::Page(WikiWayIn::Stoppage),
            OrganizerInspector::StrikeFund,
        ),
        (
            Tip::Page(WikiWayIn::County),
            OrganizerInspector::CountyLedger,
        ),
    ] {
        assert_eq!(
            tip.page(&client, &session),
            Some(OrganizerAction::Inspect(reading)),
            "{tip:?}"
        );
        let composed = super::compose(tip, &client, &session);
        assert!(
            !links(&composed.lines)
                .iter()
                .any(|link| matches!(link, Tip::Page(_))),
            "{tip:?} links no page the view does not name"
        );
    }
    let missing = super::compose(Tip::Page(WikiWayIn::Agency), &client, &session);
    assert_eq!(missing.heading, "No wiki page yet");
}

#[test]
fn a_link_opens_the_wiki_page_once_the_view_names_the_subject() {
    let (client, session) = knowing_all();
    for (tip, way_in) in [
        (Tip::CityPd, WikiWayIn::Agency),
        (Tip::Strike, WikiWayIn::Stoppage),
        (Tip::County, WikiWayIn::County),
        (
            Tip::Subject(OrganizerSubject::Workplace(91)),
            WikiWayIn::Workplace,
        ),
    ] {
        assert_eq!(
            tip.page(&client, &session),
            Some(OrganizerAction::OpenWikiPage(way_in)),
            "{tip:?}"
        );
        assert_eq!(
            Tip::Page(way_in).page(&client, &session),
            Some(OrganizerAction::OpenWikiPage(way_in)),
            "{way_in:?}"
        );
        let composed = super::compose(tip, &client, &session);
        assert_eq!(
            links(&composed.lines).last(),
            Some(&Tip::Page(way_in)),
            "{tip:?} ends with the link to its wiki page"
        );
        let page = super::compose(Tip::Page(way_in), &client, &session);
        assert!(
            shown(&page.lines).contains("Click to open it."),
            "{way_in:?}"
        );
    }
    assert_eq!(
        super::compose(Tip::Page(WikiWayIn::Agency), &client, &session).heading,
        "Wiki page: City PD"
    );
}

#[test]
fn a_subject_with_no_page_is_selected_on_the_board() {
    let (client, session) = knowing_all();
    for subject in [
        OrganizerSubject::Collective(90),
        OrganizerSubject::WorkplaceCommittee(92),
        OrganizerSubject::Workplace(555),
    ] {
        assert_eq!(
            Tip::Subject(subject).page(&client, &session),
            Some(OrganizerAction::SelectSubject(subject)),
            "{subject:?}"
        );
    }
}

// ---- The tooltips under the kit's own plugin, with Bevy's own pointer pipeline ----

/// Every organizer action asked for, copied in the frame that asked.
#[derive(Resource, Default)]
struct ActionsAsked(Vec<OrganizerAction>);

fn record_actions(mut asked: ResMut<ActionsAsked>, mut actions: MessageReader<OrganizerAction>) {
    asked.0.extend(actions.read().copied());
}

fn mouse_location() -> Location {
    Location {
        target: NormalizedRenderTarget::None {
            width: 1,
            height: 1,
        },
        position: Vec2::ZERO,
    }
}

/// The kit, the organizer's tooltip systems and Bevy's own picking, in frames of 50 ms. A
/// test supplies only the hit under the mouse, as a picking backend does.
fn tooltip_app(client: OrganizerClient, session: ObserverSession) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        InterfaceThemePlugin::headless(),
        KitPlugin,
        PickingPlugin,
        InteractionPlugin,
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        50,
    )))
    .insert_resource(client)
    .insert_resource(session)
    .add_message::<OrganizerAction>()
    .init_resource::<ActionsAsked>()
    .add_systems(Last, record_actions);
    super::install(&mut app);
    app.world_mut()
        .spawn((PointerId::Mouse, PointerLocation::new(mouse_location())));
    app
}

/// A board control as the board spawns it, as far as a tooltip reads it.
fn control(app: &mut App, action: OrganizerAction) -> Entity {
    app.world_mut()
        .spawn((Node::default(), ActionButton(action)))
        .id()
}

/// One update with the mouse over `over`, or over nothing, and a button action if any.
fn mouse_frame(app: &mut App, over: Option<Entity>, action: Option<PointerAction>) {
    let camera = app.world_mut().spawn_empty().id();
    let picks = over
        .map(|entity| (entity, HitData::new(camera, 0.0, None, None)))
        .into_iter()
        .collect();
    app.world_mut()
        .write_message(PointerHits::new(PointerId::Mouse, picks, 1.0));
    if let Some(action) = action {
        app.world_mut().write_message(PointerInput::new(
            PointerId::Mouse,
            mouse_location(),
            action,
        ));
    }
    app.update();
}

/// A press and its release on `link`, frames apart, then frames with nothing under the mouse.
fn click_with_the_mouse(app: &mut App, link: Entity) {
    for _ in 0..4 {
        mouse_frame(app, Some(link), None);
    }
    mouse_frame(
        app,
        Some(link),
        Some(PointerAction::Press(PointerButton::Primary)),
    );
    mouse_frame(app, Some(link), None);
    mouse_frame(
        app,
        Some(link),
        Some(PointerAction::Release(PointerButton::Primary)),
    );
    for _ in 0..4 {
        mouse_frame(app, None, None);
    }
}

/// The link inside an open box that anchors the tooltip of `tip`.
fn link_in_a_box(app: &mut App, tip: Tip) -> Option<Entity> {
    let key = tip.key();
    let world = app.world_mut();
    let boxes: Vec<Entity> = world
        .query_filtered::<Entity, With<TooltipBox>>()
        .iter(world)
        .collect();
    let mut pending = boxes;
    while let Some(entity) = pending.pop() {
        if world
            .get::<TooltipAnchor>(entity)
            .is_some_and(|anchor| anchor.0 == key)
        {
            return Some(entity);
        }
        if let Some(children) = world.get::<Children>(entity) {
            pending.extend(children.iter());
        }
    }
    None
}

fn boxes(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&TooltipBox>().iter(world).count()
}

/// Every word under the open boxes.
fn box_text(app: &mut App) -> String {
    let world = app.world_mut();
    let roots: Vec<Entity> = world
        .query_filtered::<Entity, With<TooltipBox>>()
        .iter(world)
        .collect();
    let mut text = String::new();
    let mut pending = roots;
    while let Some(entity) = pending.pop() {
        if let Some(shown) = world.get::<Text>(entity) {
            text.push_str(&shown.0);
            text.push('\n');
        }
        if let Some(children) = world.get::<Children>(entity) {
            pending.extend(children.iter());
        }
    }
    text
}

#[test]
fn each_county_reading_on_the_board_anchors_the_county_tooltip() {
    let (client, session) = knowing_all();
    let mut app = tooltip_app(client, session);
    let county: Vec<Entity> = [
        OrganizerInspector::CountyLedger,
        OrganizerInspector::CountyRoster,
        OrganizerInspector::CountySession,
        OrganizerInspector::FoodRun,
    ]
    .into_iter()
    .map(|reading| control(&mut app, OrganizerAction::Inspect(reading)))
    .collect();
    let subject = control(
        &mut app,
        OrganizerAction::SelectSubject(OrganizerSubject::Workplace(91)),
    );
    let other = control(
        &mut app,
        OrganizerAction::Inspect(OrganizerInspector::Meeting),
    );
    app.update();
    for entity in county {
        assert_eq!(
            app.world()
                .get::<TooltipAnchor>(entity)
                .map(|anchor| &anchor.0),
            Some(&Tip::County.key())
        );
    }
    assert_eq!(
        app.world()
            .get::<TooltipAnchor>(subject)
            .map(|anchor| &anchor.0),
        Some(&Tip::Subject(OrganizerSubject::Workplace(91)).key())
    );
    assert!(
        app.world().get::<TooltipAnchor>(other).is_none(),
        "a reading that stands for no subject anchors no tooltip"
    );
}

#[test]
fn the_mouse_goes_from_the_county_ledger_control_to_the_county_wiki_page() {
    let (client, session) = knowing_all();
    let mut app = tooltip_app(client, session);
    let ledger = control(
        &mut app,
        OrganizerAction::Inspect(OrganizerInspector::CountyLedger),
    );
    // The pointer rests on the control: the county's box opens, then locks.
    for _ in 0..24 {
        mouse_frame(&mut app, Some(ledger), None);
    }
    assert_eq!(boxes(&mut app), 1, "the county's box is open");
    let text = box_text(&mut app);
    assert!(text.contains("Wayne County administration"), "{text}");
    assert!(text.contains("the wiki page"), "{text}");

    let link = link_in_a_box(&mut app, Tip::Page(WikiWayIn::County))
        .expect("the county's box links the county's wiki page");
    click_with_the_mouse(&mut app, link);
    assert_eq!(
        app.world().resource::<ActionsAsked>().0,
        vec![OrganizerAction::OpenWikiPage(WikiWayIn::County)],
        "the link opens the wiki page and not the ledger"
    );
    assert_eq!(boxes(&mut app), 0, "no box stays open after the click");
}

/// The mouse goes from the organization's control into its box, from the City PD link there
/// into City PD's box, and clicks the link to the county there. Returns the actions asked.
fn click_the_county_link_in_the_city_pd_box() -> Vec<OrganizerAction> {
    let (mut client, session) = knowing_all();
    client
        .view
        .as_mut()
        .expect("the fixture has a view")
        .state_nodes_used = vec![OrganizerStateNodeUse {
        node: TreeNodeId::new("informant-network").expect("a valid slug"),
        first_period: 2,
    }];
    let mut app = tooltip_app(client, session);
    let organization = control(
        &mut app,
        OrganizerAction::SelectSubject(OrganizerSubject::Collective(90)),
    );
    for _ in 0..24 {
        mouse_frame(&mut app, Some(organization), None);
    }
    let police =
        link_in_a_box(&mut app, Tip::CityPd).expect("the organization's box links City PD");
    for _ in 0..24 {
        mouse_frame(&mut app, Some(police), None);
    }
    assert_eq!(boxes(&mut app), 2, "City PD's box is open over the first");
    let county = link_in_a_box(&mut app, Tip::County).expect("City PD's box links the county");
    click_with_the_mouse(&mut app, county);
    app.world().resource::<ActionsAsked>().0.clone()
}

#[test]
fn the_link_to_the_county_does_not_open_the_ledger_reading() {
    let asked = click_the_county_link_in_the_city_pd_box();
    assert_eq!(asked.len(), 1, "one click asks for one thing: {asked:?}");
    assert_ne!(
        asked,
        vec![OrganizerAction::Inspect(OrganizerInspector::CountyLedger)],
        "the county has a wiki page, and its link leads there"
    );
}

#[test]
fn the_link_to_the_county_in_the_city_pd_box_opens_the_county_wiki_page() {
    assert_eq!(
        click_the_county_link_in_the_city_pd_box(),
        vec![OrganizerAction::OpenWikiPage(WikiWayIn::County)]
    );
}

/// The box of a control opens where the pointer is, so the pointer can rest in it while the click
/// on the control opens a page. The box must not stay over that page.
#[test]
fn a_box_with_the_mouse_in_it_closes_when_another_page_opens() {
    let (client, session) = knowing_all();
    let mut app = tooltip_app(client, session);
    app.add_plugins(NavigationPlugin);
    support::put_at(&mut app, NavigationSnapshot::in_game_at(Place::ORGANIZER));
    let organization = control(
        &mut app,
        OrganizerAction::SelectSubject(OrganizerSubject::Collective(90)),
    );
    for _ in 0..24 {
        mouse_frame(&mut app, Some(organization), None);
    }
    let world = app.world_mut();
    let shown = world
        .query_filtered::<Entity, With<TooltipBox>>()
        .single(world)
        .expect("the control's box is open");
    for _ in 0..24 {
        mouse_frame(&mut app, Some(shown), None);
    }
    assert_eq!(boxes(&mut app), 1, "it stays while the mouse rests in it");
    support::show(&mut app, Place::Organizer(OrganizerInspector::CountyLedger));
    mouse_frame(&mut app, Some(shown), None);
    assert_eq!(boxes(&mut app), 0, "no box is left over the page");
}
