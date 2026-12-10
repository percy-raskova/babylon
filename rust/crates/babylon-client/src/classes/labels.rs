//! The words over the scene of the class hypergraph: a label at each node, or the reason
//! no graph shows.
//!
//! The overlay is a kit surface. It is spawned on entering the workspace and leaves with it
//! (UI-04). It covers the part of the window the scene is drawn to. While a graph shows, it
//! holds one kit text for each node, placed where the camera sees the node: the name of the
//! class, the workforce group or the owner, over its measured amount. While no graph shows,
//! it holds one kit missing-state frame with the words of [`scene::words`], and no number
//! (UI-07).
//!
//! Two nodes of the overlay are hand-built, because the kit has no part that places a child
//! at a point: the root, and the absolute box of a label.

use babylon_interface::kit::missing_state;
use babylon_interface::theme::{text, ColorToken, InterfaceFonts, Theme, TypeStyle};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::state::state_scoped::DespawnOnExit;
use bevy::window::PrimaryWindow;

use super::mapping::SceneNode;
use super::scene::{self, ClassSceneModel, ClassesCamera};
use crate::class_graph::read::ClassGraphReading;
use crate::class_layout::{LayoutPositions, NodeKind};
use crate::decision_surface::SurfaceId;
use crate::kit_surface::KitSurface;
use crate::navigation::{Navigation, Workspace};
use crate::observer_io::ObserverSet;
use crate::observer_ui::ObserverViewport;

/// The line over the words that stand in place of the graph.
const MISSING_KIND: &str = "Class hypergraph · Wayne County";
/// The gap between the centre of a small node and the top of its label, in window pixels.
const LABEL_DROP: f32 = 10.0;

/// The root of the overlay.
#[derive(Component)]
pub(crate) struct ClassesOverlay;

/// What the overlay holds now.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// The overlay was spawned and is not filled yet.
    Nothing,
    /// These words stand in place of the graph.
    Words(String),
    /// The labels of the scene of this revision.
    Labels(u64),
}

/// A child of the overlay that leaves when the overlay shows something else.
#[derive(Component)]
struct OverlayPart;

/// The label of one node.
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct NodeLabel {
    /// The id of the node in the scene and in the layout.
    pub(crate) node: String,
    kind: NodeKind,
}

fn open(mut commands: Commands) {
    commands.spawn((
        ClassesOverlay,
        Shown::Nothing,
        KitSurface(SurfaceId::ClassHypergraph),
        DespawnOnExit(Workspace::Classes),
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            overflow: Overflow::clip(),
            ..default()
        },
    ));
}

/// The two lines of a node's label.
pub(crate) fn label_text(node: &SceneNode) -> String {
    format!("{}\n{}", node.name, node.measure)
}

fn spawn_label(
    commands: &mut Commands,
    root: Entity,
    node: &SceneNode,
    theme: Theme,
    fonts: &InterfaceFonts,
) {
    let (style, token) = match node.kind {
        NodeKind::Class => (TypeStyle::BodySmStrong, ColorToken::Ink),
        NodeKind::WorkforceGroup | NodeKind::Owner | NodeKind::OtherOwners => {
            (TypeStyle::Caption, ColorToken::InkMuted)
        }
    };
    commands.spawn((
        OverlayPart,
        NodeLabel {
            node: node.id.clone(),
            kind: node.kind,
        },
        text::text(&theme, fonts, style, token, &label_text(node)),
        TextLayout::justify(Justify::Center),
        Node {
            position_type: PositionType::Absolute,
            ..default()
        },
        Visibility::Hidden,
        Pickable::IGNORE,
        ChildOf(root),
    ));
}

/// What the overlay shows, and the kit's look to show it in.
#[derive(SystemParam)]
struct Content<'w> {
    position: Navigation<'w>,
    reading: Res<'w, ClassGraphReading>,
    model: Res<'w, ClassSceneModel>,
    theme: Res<'w, Theme>,
    fonts: Res<'w, InterfaceFonts>,
}

impl Content<'_> {
    fn wanted(&self) -> Shown {
        scene::words(self.position.perspective(), &self.reading, &self.model)
            .map_or_else(|| Shown::Labels(self.model.revision()), Shown::Words)
    }
}

/// Fills the overlay with the labels of the scene, or with the words that stand in its place.
fn fill(
    mut commands: Commands,
    content: Content,
    mut overlays: Query<(Entity, &mut Shown), With<ClassesOverlay>>,
    parts: Query<Entity, With<OverlayPart>>,
) {
    let Ok((root, mut shown)) = overlays.single_mut() else {
        return;
    };
    let wanted = content.wanted();
    if *shown == wanted {
        return;
    }
    for part in &parts {
        commands.entity(part).despawn();
    }
    let (theme, fonts) = (*content.theme, &*content.fonts);
    match &wanted {
        Shown::Nothing => {}
        Shown::Words(words) => {
            let frame =
                missing_state::missing_state(&mut commands, &theme, fonts, MISSING_KIND, words);
            commands
                .entity(frame)
                .insert((OverlayPart, Pickable::IGNORE, ChildOf(root)));
        }
        Shown::Labels(_) => {
            let nodes = content
                .model
                .scene()
                .into_iter()
                .flat_map(|scene| &scene.nodes);
            for node in nodes {
                spawn_label(&mut commands, root, node, theme, fonts);
            }
        }
    }
    *shown = wanted;
}

/// The top-left corner of a label of `size` for a node the camera sees at `anchor`, measured
/// from the corner of the scene's rectangle. All three are in window pixels.
///
/// The label of a class is centred on its hull, which the eye sees through. The label of a
/// smaller node hangs under its centre.
pub(crate) fn label_corner(anchor: Vec2, size: Vec2, kind: NodeKind, bounds: Rect) -> Vec2 {
    let top = match kind {
        NodeKind::Class => anchor.y - size.y * 0.5,
        NodeKind::WorkforceGroup | NodeKind::Owner | NodeKind::OtherOwners => anchor.y + LABEL_DROP,
    };
    Vec2::new(anchor.x - size.x * 0.5, top) - bounds.min
}

fn set_box(node: &mut Mut<Node>, corner: Vec2, size: Option<Vec2>) {
    let (left, top) = (px(corner.x), px(corner.y));
    if node.left != left || node.top != top {
        node.left = left;
        node.top = top;
    }
    if let Some(size) = size {
        let (width, height) = (px(size.x), px(size.y));
        if node.width != width || node.height != height {
            node.width = width;
            node.height = height;
        }
    }
}

type Labels<'w, 's> = Query<
    'w,
    's,
    (
        &'static NodeLabel,
        &'static ComputedNode,
        &'static mut Node,
        &'static mut Visibility,
    ),
    Without<ClassesOverlay>,
>;

/// Keeps the overlay on the scene's rectangle and each label on its node.
fn place(
    viewport: Res<ObserverViewport>,
    scale: Option<Res<UiScale>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &Transform), With<ClassesCamera>>,
    positions: Res<LayoutPositions>,
    mut overlays: Query<&mut Node, With<ClassesOverlay>>,
    mut labels: Labels,
) {
    let Ok(mut overlay) = overlays.single_mut() else {
        return;
    };
    let scale = scale.map_or(1.0, |scale| scale.0);
    let seen = viewport
        .0
        .zip(windows.single().ok())
        .zip(cameras.single().ok());
    if let Some(((bounds, _), _)) = seen {
        set_box(
            &mut overlay,
            bounds.min / scale,
            Some(bounds.size() / scale),
        );
    }
    for (label, computed, mut node, mut shown) in &mut labels {
        let corner = seen.and_then(|((bounds, window), (camera, transform))| {
            let size = computed.size() / window.scale_factor();
            let centre = *positions.nodes.get(&label.node)?;
            let anchor = camera
                .world_to_viewport(&GlobalTransform::from(*transform), centre)
                .ok()?;
            (size.min_element() > 0.0).then(|| label_corner(anchor, size, label.kind, bounds))
        });
        match corner {
            Some(corner) => {
                set_box(&mut node, corner / scale, None);
                shown.set_if_neq(Visibility::Inherited);
            }
            None => {
                shown.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

/// Registers the overlay and the systems that fill and place it.
pub(crate) fn install(app: &mut App) {
    app.add_systems(OnEnter(Workspace::Classes), open)
        .add_systems(Update, fill.in_set(ObserverSet::Paint).after(scene::ScenePaint))
        // The camera takes its pose after the paint, and the labels follow the camera.
        .add_systems(Update, place.after(scene::ScenePose));
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::{label_corner, label_text, LABEL_DROP};
    use crate::class_layout::NodeKind;
    use crate::classes::mapping::{fixture, ClassScene};

    #[test]
    fn a_class_label_is_centred_on_its_node_and_a_small_label_hangs_under_it() {
        let bounds = Rect::new(100.0, 50.0, 900.0, 650.0);
        let anchor = Vec2::new(500.0, 350.0);
        let size = Vec2::new(120.0, 40.0);
        assert_eq!(
            label_corner(anchor, size, NodeKind::Class, bounds),
            Vec2::new(340.0, 280.0),
            "the corner is measured from the corner of the scene"
        );
        for kind in [
            NodeKind::WorkforceGroup,
            NodeKind::Owner,
            NodeKind::OtherOwners,
        ] {
            assert_eq!(
                label_corner(anchor, size, kind, bounds),
                Vec2::new(340.0, 300.0 + LABEL_DROP)
            );
        }
    }

    #[test]
    fn a_label_is_the_name_over_the_measured_amount() {
        let scene = ClassScene::of(&fixture::wayne_graph());
        let texts: Vec<_> = scene.nodes.iter().map(label_text).collect();
        assert_eq!(texts[0], "Proletariat\n1,200,000 persons");
        assert!(texts.contains(&"Manufacturing · in county\n90,000 employed".to_owned()));
        assert!(texts.contains(&"forge-motor\n$8,000,000.00 distributed".to_owned()));
    }
}
