//! The room a board takes when its cards lie on the table: the whole window under the masthead, with the
//! boards of the table under them.

use super::ui::{DetailControls, OrganizerInspectorRoot, ScrollHint};
use super::OrganizerInspector;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::glance;
use crate::navigation::Navigation;
use crate::observer_io::ObserverSet;
use crate::observer_ui::ObserverUiState;
use crate::visit_history::position::ReadingRegion;
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::Motion;
use babylon_interface::theme::CardPrints;
use bevy::prelude::*;

/// Making the room, before the cards are laid in it.
#[derive(Clone, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(super) struct TableRoom;

/// The boards of the table, under everything on it.
#[derive(Component)]
pub(super) struct Boards;

fn lay_boards(prints: Option<Res<CardPrints>>, mut boards: Query<&mut ImageNode, With<Boards>>) {
    let Some(prints) = prints.filter(DetectChanges::is_changed) else {
        return;
    };
    for mut image in &mut boards {
        // The felt is wider than it is high, so it takes a wide cut of the boards and their grain stays
        // the length it was printed.
        *image = ImageNode::new(prints.table().clone())
            .with_rect(Rect::new(0.0, 0.0, 1024.0, 560.0))
            .with_mode(NodeImageMode::Stretch);
    }
}

/// Lays the boards under the cards of `inspector`.
pub(super) fn boards(panel: &mut ChildSpawnerCommands, inspector: OrganizerInspector) {
    panel.spawn((
        lay_out::backdrop(14.0),
        ImageNode::default(),
        Boards,
        // The page's own head is spawned before the boards, so their place in its order would lay them
        // over it.
        ZIndex(-1),
        DetailControls(inspector),
        DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        Pickable::IGNORE,
    ));
}

type Inspector = (With<OrganizerInspectorRoot>, Without<ReadingRegion>);
type Hint = (Without<OrganizerInspectorRoot>, Without<ReadingRegion>);

/// The widest pages end where the bar at the foot begins, so a name pressed on one still shows there.
const FOOT: Val = Val::Px(glance::HIGH);

/// Where the panel stands for one page: from each side, from the top and the foot, and the room within its edge.
fn place(inspector: OrganizerInspector) -> [Val; 4] {
    match inspector {
        OrganizerInspector::Contact | OrganizerInspector::Doctrine => {
            [percent(1.5), px(106), FOOT, px(20)]
        }
        // The head of the empire is one picture, seen whole, so it takes the masthead's room too.
        OrganizerInspector::Empire => [percent(1), px(8), FOOT, px(12)],
        _ => [percent(14), px(106), px(48), px(20)],
    }
}

/// The table takes the whole window under the masthead, and stands where the reading of the other boards does.
fn make_room(
    position: Navigation,
    mut inspectors: Query<&mut Node, Inspector>,
    mut readings: Query<(Entity, &ReadingRegion, &mut Node), Without<OrganizerInspectorRoot>>,
    mut hints: Query<(&ScrollHint, &mut Node), Hint>,
) {
    let no_reading = matches!(
        position.inspector(),
        OrganizerInspector::Contact | OrganizerInspector::Doctrine | OrganizerInspector::Empire
    );
    let [side, top, foot, within] = place(position.inspector());
    for mut node in &mut inspectors {
        if node.left != side {
            (node.left, node.right, node.top, node.bottom) = (side, side, top, foot);
            node.padding = UiRect::all(within);
        }
    }
    let display = if no_reading {
        Display::None
    } else {
        Display::Flex
    };
    for (reading, region, mut node) in &mut readings {
        if *region != ReadingRegion::OrganizerInspector || node.display == display {
            continue;
        }
        node.display = display;
        for (hint, mut node) in &mut hints {
            if hint.0 == reading {
                node.display = display;
            }
        }
    }
}

/// The kit moves things as the player set it.
fn follow_motion(ui: Option<Res<ObserverUiState>>, mut motion: ResMut<Motion>) {
    let next = if ui.is_some_and(|ui| ui.reduced_motion) {
        Motion::Reduced
    } else {
        Motion::Full
    };
    motion.set_if_neq(next);
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Motion>().add_systems(
        Update,
        (follow_motion, lay_boards, make_room)
            .chain()
            .in_set(TableRoom)
            .in_set(ObserverSet::Paint),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_page_stands_over_the_bar_at_the_foot() {
        // A page of each size.
        for page in [
            OrganizerInspector::Contact,
            OrganizerInspector::Doctrine,
            OrganizerInspector::Empire,
            OrganizerInspector::Evidence,
        ] {
            let [_, _, foot, _] = place(page);
            assert!(
                matches!(foot, Val::Px(foot) if foot >= glance::HIGH),
                "{page:?}: {foot:?}"
            );
        }
    }
}
