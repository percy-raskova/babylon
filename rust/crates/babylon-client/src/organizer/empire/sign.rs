//! Φ over the home map: what imperial rent hands the people of Wayne County, on its own dark ground, with the hours
//! beside it. It opens the head of the empire.
//!
//! The ring and the light are the county's, from the public totals of its classes. The brightness and the cracks are
//! the country's: how much of its rent is gone since the first region broke away. The client holds no such history of
//! the county (ADR414).

use babylon_interface::kit::card_table;
use babylon_interface::kit::ImperialRent;
use babylon_persistence::observer_reader::ClassRelation;
use babylon_persistence::runtime_session::AbroadPage;
use bevy::prelude::*;

use super::reading::{self, Loss};
use crate::class_graph::read::{ClassGraph, ClassGraphReading};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::observer::ObserverSession;
use crate::observer_focus::ObserverFocusTarget;
use crate::observer_map3d::symbols::MapObstruction;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::organizer::scene::OrganizerSceneMode;
use crate::organizer::ui::{self, ActionButton, OrganizerAction};
use crate::organizer::{abroad, strike_fund, OrganizerClient, OrganizerInspector};

/// How large the sign is with its glow.
const SIDE: f32 = 196.0;

/// What the sign shows.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shown {
    pub(super) sign: ImperialRent,
    pub(super) hours: String,
    pub(super) lines: Vec<String>,
}

/// The county's work for a wage and its imperial rent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct WageWorkers {
    given: u64,
    worth: u64,
    rent: u64,
}

/// The sums of the two classes that work for a wage; `None` where the reading withholds or lacks a part of them.
fn wage_workers(graph: &ClassGraph) -> Option<WageWorkers> {
    if let ClassGraph::Public(public) = graph {
        if !public.withheld_classes.is_empty() {
            return None;
        }
    }
    let mut sum = WageWorkers::default();
    for relation in [ClassRelation::Proletariat, ClassRelation::LabourAristocracy] {
        let class = graph
            .classes()
            .iter()
            .find(|class| class.relation == relation)?;
        sum = WageWorkers {
            given: sum.given.checked_add(class.hours_given_micros?)?,
            worth: sum.worth.checked_add(class.hours_commanded_micros)?,
            rent: sum.rent.checked_add(class.imperial_rent_micros?)?,
        };
    }
    (sum.given > 0).then_some(sum)
}

/// The live period's page of the world abroad, on the map it goes over.
fn live_page<'a>(client: &'a OrganizerClient, session: &ObserverSession) -> Option<&'a AbroadPage> {
    strike_fund::live_view(client, session)?;
    abroad::page_at(client, session.viewed_tick)
        .filter(|_| client.scene_mode == OrganizerSceneMode::Places)
}

/// The sign of one period: the county's ring, light and hours, and the country's fire and cracks.
pub(super) fn of(page: &AbroadPage, graph: &ClassGraph) -> Option<Shown> {
    let county = wage_workers(graph)?;
    let loss = Loss::of(page);
    let (bright, gone) = reading::burning(loss);
    let mut lines = vec![format!("Imperial rent to Wayne, period {}", page.period)];
    lines.extend(loss.and_then(country_lines).into_iter().flatten());
    Some(Shown {
        sign: ImperialRent {
            worked: county.given,
            worth: county.worth,
            bright,
            lost: gone,
        },
        hours: reading::hours(county.rent / reading::HOUR),
        lines,
    })
}

/// How the country's rent has gone since the first region broke away, or nothing where it hasn't moved.
fn country_lines(loss: Loss) -> Option<[String; 2]> {
    let [change, since] = loss.words()?;
    Some([
        format!("In the whole country: {}", change.to_lowercase()),
        since,
    ])
}

/// The sign's place on the map, laid again when what it shows changes.
#[derive(Component, Default)]
pub(in crate::organizer) struct Sign {
    pub(super) laid: Option<Shown>,
}

/// Spawns its empty place in the upper right corner of the map, once.
pub(in crate::organizer) fn spawn(map: &mut ChildSpawnerCommands) {
    let mut place = card_table::pinned(card_table::file(0.0), 4.0);
    place.display = Display::None;
    map.spawn((
        place,
        MapObstruction,
        Sign::default(),
        Name::new("Imperial rent"),
    ));
}

pub(super) fn lay(
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    classes: Option<Res<ClassGraphReading>>,
    mut signs: Query<(Entity, &mut Sign, &mut Node)>,
    mut commands: Commands,
) {
    let page = live_page(&client, &session);
    let graph = page
        .zip(classes.as_ref())
        .and_then(|(page, classes)| classes.graph_at(page.period));
    let shown = page.zip(graph).and_then(|(page, graph)| of(page, graph));
    // A turn's classes take a while to read. Until they are, the last sign stands, and it names its period.
    let reading = page.is_some() && graph.is_none();
    for (entity, mut sign, mut node) in &mut signs {
        if reading && sign.laid.is_some() {
            continue;
        }
        let display = if shown.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if sign.laid == shown {
            continue;
        }
        sign.laid.clone_from(&shown);
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|place| {
                if let Some(shown) = &shown {
                    lay_sign(place, shown);
                }
            });
    }
}

fn lay_sign(place: &mut ChildSpawnerCommands, shown: &Shown) {
    let mut face = card_table::file(0.0);
    face.align_items = AlignItems::Center;
    place
        .spawn((
            crate::ui::pressable(),
            ActionButton(OrganizerAction::Inspect(OrganizerInspector::Empire)),
            ObserverFocusTarget::action(None),
            face,
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|face| {
            face.spawn((
                babylon_interface::kit::imperial_rent(shown.sign, SIDE),
                Pickable::IGNORE,
            ));
            words(face, shown);
        });
}

/// The hours, and what they are.
fn words(face: &mut ChildSpawnerCommands, shown: &Shown) {
    let mut slip = card_table::file(1.0);
    slip.align_items = AlignItems::Center;
    slip.padding = UiRect::axes(px(12), px(6));
    face.spawn((
        slip,
        BackgroundColor(theme::INK.with_alpha(0.92)),
        Pickable::IGNORE,
    ))
    .with_children(|slip| {
        slip.spawn((
            ui::text(&shown.hours, 20.0, theme::YELLOW),
            Pickable::IGNORE,
        ))
        .insert(ObserverFontRole::Display);
        for line in &shown.lines {
            slip.spawn((ui::text(line, 13.0, theme::PAPER), Pickable::IGNORE));
        }
    });
}
