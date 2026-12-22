//! The wiki page of a class and the client's one reading of the class hypergraph (PER-413).
//!
//! The Classes workspace, its read of the class graph and the wiki page run here under the
//! plugins' own schedules, so a test follows a class page from the way in to its cards. The
//! tests stand beside the read because its answer comes over the shared task pool.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::{
    ClassRelation, ObserverEconomyError, ObserverEconomyReader, ObserverEconomySnapshot,
    ObserverVisibility,
};
use babylon_persistence::ArchiveSubjectKind;
use bevy::prelude::*;
use uuid::Uuid;

use super::read::support as reading;
use super::read::{Answer, ClassGraph, ClassGraphKey, ClassGraphReading, Source};
use crate::classes::mapping::fixture;
use crate::classes::{self, ClassesCommand};
use crate::navigation::{support, MapRail, NavigationSnapshot, Perspective, Place};
use crate::observer::ObserverSession;
use crate::observer_ui::{ObserverFrame, ObserverUiState};
use crate::test_support::HeadlessVisibilityPlugin;
use crate::ui::dossier_card::DossierCampaignId;
use crate::wiki::card::{CardOutcome, ClassReading};
use crate::wiki::cards::fixtures;
use crate::wiki::nav::{WikiNavigation, WikiPageTarget};
use crate::wiki::page::{InstalledWikiPage, WikiPageRead, WikiPlugin, WikiZone};

const PERIOD: u64 = 3;
const READING_LINE: &str = "Reading the committed observation";

/// How long a test waits for an answer over the shared task pool.
const PATIENCE: Duration = Duration::from_secs(60);

fn campaign() -> CampaignId {
    CampaignId::from_uuid(Uuid::from_u128(11))
}

/// The installed frame of the period, in `visibility`. Its digests are the hexadecimal
/// identities a page request binds.
fn frame(visibility: ObserverVisibility) -> ObserverFrame {
    ObserverFrame(
        Some(ObserverEconomySnapshot {
            campaign_id: campaign().as_uuid().to_string(),
            resolve_tick: PERIOD,
            foundation_digest: "ab".repeat(32),
            nominal_world_hash: None,
            tick_content_hash: Some("cd".repeat(32)),
            envelope_digest: None,
            visibility,
            counties: Vec::new(),
            production: None,
        }),
        None,
    )
}

/// The Classes workspace with its read of the class graph, and the wiki page, under the
/// plugins' own schedules, viewing the period in the full view. `source` answers the read.
fn app_at(place: Place, source: Source) -> App {
    let mut session = ObserverSession::new(campaign());
    session.ready(PERIOD, Some("cd".repeat(32)));
    let mut app = classes::support::app();
    app.add_plugins(HeadlessVisibilityPlugin)
        .insert_resource(session)
        .insert_resource(frame(ObserverVisibility::FullObserver))
        .insert_resource(DossierCampaignId(campaign()))
        .insert_resource(ObserverUiState::default())
        .add_plugins(WikiPlugin);
    reading::read_with(&mut app, source);
    app.update();
    support::put_at(&mut app, NavigationSnapshot::in_game_at(place));
    app
}

/// Runs frames until `found` answers.
fn run_until<T>(app: &mut App, what: &str, found: impl Fn(&App) -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        app.update();
        if let Some(answer) = found(app) {
            return answer;
        }
        assert!(started.elapsed() < PATIENCE, "{what} within {PATIENCE:?}");
        thread::sleep(Duration::from_millis(1));
    }
}

/// Runs frames until the workspace's read of the class graph answered.
fn settle(app: &mut App) {
    run_until(app, "the read of the class graph answers", |app| {
        app.world()
            .resource::<ClassGraphReading>()
            .graph()
            .map(|_| ())
    });
}

/// Runs frames until the page installs, and returns its read.
fn installed(app: &mut App) -> WikiPageRead {
    run_until(app, "the page installs", |app| {
        app.world().resource::<InstalledWikiPage>().0.clone()
    })
}

fn class_page(relation: ClassRelation, label: &str) -> WikiPageTarget {
    WikiPageTarget::new(
        ArchiveSubjectKind::Class,
        format!("26163-{}", relation.tag()),
        Some(label.to_owned()),
    )
    .expect("the authored fixture satisfies the constructor invariants")
}

/// The outcome the read holds for the card of this kind name.
fn card_outcome<'a>(read: &'a WikiPageRead, kind: &str) -> &'a CardOutcome {
    read.cards
        .iter()
        .find_map(|(spec, outcome)| (spec.kind.as_str() == kind).then_some(outcome))
        .unwrap_or_else(|| panic!("the page serves the card {kind}"))
}

/// What the cards zone of the page shows, one span a line.
fn cards_zone(app: &mut App) -> String {
    let mut zones = app.world_mut().query::<(Entity, &WikiZone)>();
    let root = zones
        .iter(app.world())
        .find_map(|(entity, zone)| (*zone == WikiZone::Cards).then_some(entity))
        .expect("the panel carries its cards zone");
    let mut shown = String::new();
    let mut pending = vec![root];
    while let Some(entity) = pending.pop() {
        if let Some(span) = app.world().get::<TextSpan>(entity) {
            shown.push_str(&span.0);
            shown.push('\n');
        }
        if let Some(children) = app.world().get::<Children>(entity) {
            pending.extend(children.iter().rev());
        }
    }
    shown
}

fn full_wayne() -> ClassGraph {
    ClassGraph::Full(Box::new(fixture::wayne_graph()))
}

static HELD_GRAPH_READS: AtomicUsize = AtomicUsize::new(0);

#[expect(
    clippy::unnecessary_wraps,
    reason = "the function stands in for the read, which can refuse"
)]
fn held_graph_source(_: Option<ObserverEconomyReader>, _: &ClassGraphKey) -> Answer {
    HELD_GRAPH_READS.fetch_add(1, Ordering::SeqCst);
    Ok(full_wayne())
}

#[test]
fn a_class_page_opened_from_the_classes_workspace_uses_the_graph_the_client_holds() {
    let mut app = app_at(Place::CLASSES, held_graph_source);
    settle(&mut app);
    assert_eq!(
        HELD_GRAPH_READS.load(Ordering::SeqCst),
        1,
        "the workspace read the graph once"
    );

    // The way in of the play check: the link of a class tooltip.
    app.world_mut()
        .resource_mut::<Messages<ClassesCommand>>()
        .write(ClassesCommand::OpenPage(ClassRelation::LabourAristocracy));
    let read = installed(&mut app);
    assert_eq!(read.request.subject.id(), "26163-labour-aristocracy");
    let CardOutcome::Rows(standing) = card_outcome(&read, "class-standing") else {
        panic!(
            "the standing card composes from the graph the client holds: {:?}",
            card_outcome(&read, "class-standing")
        );
    };
    assert!(
        fixtures::text(standing).contains("150,000 of the 700,000"),
        "{standing:?}"
    );
    let CardOutcome::Rows(ties) = card_outcome(&read, "class-ties") else {
        panic!(
            "the ties card composes from the graph the client holds: {:?}",
            card_outcome(&read, "class-ties")
        );
    };
    assert!(fixtures::text(ties).contains("forge-motor"), "{ties:?}");
    for _ in 0..20 {
        app.update();
    }
    assert_eq!(
        HELD_GRAPH_READS.load(Ordering::SeqCst),
        1,
        "the page asked for no read of its own"
    );
}

static PAGE_GRAPH_READS: AtomicUsize = AtomicUsize::new(0);
static PAGE_GRAPH_RELEASED: AtomicBool = AtomicBool::new(false);

/// A read that takes its time, as the read of the database does: it answers once the test
/// lets it, and gives up after its patience so that a failed test leaves no thread.
fn slow_graph_source(_: Option<ObserverEconomyReader>, _: &ClassGraphKey) -> Answer {
    PAGE_GRAPH_READS.fetch_add(1, Ordering::SeqCst);
    let started = Instant::now();
    while started.elapsed() < PATIENCE {
        if PAGE_GRAPH_RELEASED.load(Ordering::SeqCst) {
            return Ok(full_wayne());
        }
        thread::sleep(Duration::from_millis(1));
    }
    Err(ObserverEconomyError::Database)
}

#[test]
fn a_class_page_the_client_holds_no_graph_of_shows_its_text_at_once_and_is_read_once() {
    // The player never entered the Classes workspace at this period.
    let mut app = app_at(Place::Map(MapRail::Dossier), slow_graph_source);
    app.world_mut()
        .resource_mut::<WikiNavigation>()
        .open(class_page(ClassRelation::Lumpen, "Lumpen of Wayne County"));
    for _ in 0..20 {
        app.update();
    }
    // The one read is in flight. The page shows its own text and says that it is reading.
    assert!(
        app.world().resource::<InstalledWikiPage>().0.is_none(),
        "the page waits for the one read of the class graph"
    );
    let cards = cards_zone(&mut app);
    let text = cards
        .find("The lumpen live outside the wage")
        .unwrap_or_else(|| panic!("the baseline text shows while the page is read: {cards}"));
    let line = cards
        .find(READING_LINE)
        .unwrap_or_else(|| panic!("the page says that it is reading: {cards}"));
    assert!(
        text < line,
        "the reading line stands under the text: {cards}"
    );

    PAGE_GRAPH_RELEASED.store(true, Ordering::SeqCst);
    let read = installed(&mut app);
    for kind in ["class-standing", "class-ties"] {
        assert!(
            matches!(card_outcome(&read, kind), CardOutcome::Rows(_)),
            "{kind}: {:?}",
            card_outcome(&read, kind)
        );
    }
    for _ in 0..20 {
        app.update();
    }
    assert_eq!(
        PAGE_GRAPH_READS.load(Ordering::SeqCst),
        1,
        "one read serves both cards"
    );
    let cards = cards_zone(&mut app);
    assert!(!cards.contains(READING_LINE), "{cards}");
    assert!(cards.contains("10,000 of the 700,000"), "{cards}");
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the function stands in for the read, which can refuse"
)]
fn wayne_graph_source(_: Option<ObserverEconomyReader>, _: &ClassGraphKey) -> Answer {
    Ok(full_wayne())
}

#[test]
fn a_known_only_class_page_gets_nothing_of_the_graph_the_client_holds() {
    let mut app = app_at(Place::CLASSES, wayne_graph_source);
    settle(&mut app);
    // The player turns to the known-only view, and a class page is still in the wiki's
    // history: the graph the full view read is of the same campaign and period.
    support::view(&mut app, Perspective::PlayerKnowledge);
    app.insert_resource(frame(ObserverVisibility::KnownPreview));
    support::show(&mut app, Place::Map(MapRail::Dossier));
    app.world_mut()
        .resource_mut::<WikiNavigation>()
        .open(class_page(
            ClassRelation::LabourAristocracy,
            "Labour aristocracy of Wayne County",
        ));
    let read = installed(&mut app);
    assert_eq!(read.request.visibility, ObserverVisibility::KnownPreview);
    assert_eq!(
        read.request.class_reading,
        ClassReading::NotAsked,
        "a known-only request carries no class graph"
    );
    for (spec, outcome) in &read.cards {
        assert!(
            matches!(outcome, CardOutcome::Missing(why) if why.contains("Nothing grants")),
            "{} is {outcome:?}",
            spec.kind.as_str()
        );
    }
    for _ in 0..5 {
        app.update();
    }
    let cards = cards_zone(&mut app);
    for figure in ["150,000", "700,000", "forge-motor"] {
        assert!(!cards.contains(figure), "{figure} shows in play: {cards}");
    }
    assert_eq!(
        app.world().resource::<ClassGraphReading>().graph(),
        None,
        "the client holds no class value in the known-only view"
    );
}
