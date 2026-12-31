//! The regions abroad by their names on the organizer's pages, each of which picks its region (ADR570, UI-08).

use super::abroad;
use super::ui::{self, DetailControls};
use super::{OrganizerClient, OrganizerInspector};
use crate::glance::named::{self, Names};
use crate::navigation::{GodMode, Navigation, Perspective};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_persistence::runtime_session::{RegionAbroad, RegionHolder};
use bevy::prelude::*;

/// A region, with the name it has in a sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Named {
    region: EconomicLocation,
    pub(super) name: String,
}

impl Named {
    pub(super) fn of(row: &RegionAbroad) -> Self {
        Self {
            region: row.region,
            name: abroad::name(row),
        }
    }
}

/// What a name of `place` picks. Every place on these pages is a region abroad.
pub(super) const fn names(place: EconomicLocation) -> Option<Names> {
    match place {
        EconomicLocation::Foreign(region) => Some(Names::region(region)),
        _ => None,
    }
}

/// Lays `lead`, and after it every region by its name.
pub(super) fn lay(parent: &mut ChildSpawnerCommands, lead: &str, regions: &[Named]) {
    parent.spawn(ui::row()).with_children(|line| {
        line.spawn(ui::text(lead, 14.0, theme::GRAY));
        for region in regions {
            let mut name = line.spawn(ui::text(&region.name, 14.0, theme::PAPER));
            if let Some(names) = names(region.region) {
                name.insert(named::on_dark(names));
            }
        }
    });
}

/// What leads the names on the page of the contradictions.
const ON_A_CUT: &str = "Rulers on a cut hold these. Press one to follow it on every screen:";

/// The names over the reading of the contradictions, laid again when others are held.
#[derive(Component, Default)]
struct OverTheContradictions(Vec<Named>);

/// Spawns the empty line over the reading of the contradictions, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Contradictions),
        OverTheContradictions::default(),
    ));
}

/// The regions that the reading measures, which the full view alone has.
fn held(client: &OrganizerClient, session: &ObserverSession, at: &Navigation) -> Vec<Named> {
    let shows = at.perspective() == Perspective::FullObserver && at.god_mode() == GodMode::On;
    let page = abroad::page_at(client, session.viewed_tick).filter(|_| shows);
    page.into_iter()
        .flat_map(|page| &page.regions)
        .filter(|row| row.standing.holder == RegionHolder::RulersOnACut)
        .map(Named::of)
        .collect()
}

fn over_the_contradictions(
    position: Navigation,
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    mut lines: Query<(Entity, &mut OverTheContradictions)>,
    mut commands: Commands,
) {
    if position.inspector() != OrganizerInspector::Contradictions {
        return;
    }
    let next = held(&client, &session, &position);
    for (entity, mut line) in &mut lines {
        if line.0 == next {
            continue;
        }
        line.0.clone_from(&next);
        let mut line = commands.entity(entity);
        line.despawn_related::<Children>();
        if !next.is_empty() {
            line.with_children(|line| lay(line, ON_A_CUT, &next));
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, over_the_contradictions.in_set(ObserverSet::Paint));
}
