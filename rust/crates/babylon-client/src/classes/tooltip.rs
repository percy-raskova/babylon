//! Tooltips over the scene of the class hypergraph (PER-413): one for each node, and the way
//! from a class to its wiki page.
//!
//! A tooltip reads only the scene the workspace already holds, so it opens at once. The scene
//! is a full-view reading, and a tooltip reads it only while the workspace draws it
//! ([`Drawn`]): in the known-only view, and while words stand in the graph's place, a box
//! that is still open says that the reading holds no such node and shows no value (UI-09). A
//! class lists the workforce groups and the owners that share households with it, and links
//! its wiki page. A group or an owner lists its classes, and each class there links the
//! class's own tooltip and page.

use babylon_interface::kit::{
    TooltipBodyRequested, TooltipKey, TooltipPageRequested, TooltipState, TooltipSystems,
};
use babylon_interface::theme::{InterfaceFonts, Theme};
use babylon_persistence::observer_reader::ClassRelation;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    App, Commands, IntoScheduleConfigs, Local, MessageReader, MessageWriter, Res, ResMut, Update,
};

use super::mapping::{self, ClassScene, EdgeKind, SceneNode};
use super::plugin::{self, ClassesCommand};
use super::scene::{self, ClassSceneModel};
use crate::class_graph::read::ClassGraphReading;
use crate::class_layout::NodeKind;
use crate::navigation::{Navigation, Workspace};
use crate::tooltip::{self, Composed, Span};

/// What a tooltip of the workspace stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Tip {
    /// A node of the scene, by its id.
    Node(String),
    /// The wiki page of a class.
    Page(ClassRelation),
}

const NODE_PREFIX: &str = "classes/node/";
const PAGE_PREFIX: &str = "classes/page/";

impl Tip {
    /// The tooltip key that spells this tip.
    pub(crate) fn key(&self) -> TooltipKey {
        TooltipKey::new(match self {
            Self::Node(id) => format!("{NODE_PREFIX}{id}"),
            Self::Page(relation) => format!("{PAGE_PREFIX}{}", relation.tag()),
        })
    }

    /// The tip a key spells, or `None` for a key this module did not write.
    pub(crate) fn from_key(key: &TooltipKey) -> Option<Self> {
        if let Some(id) = key.as_str().strip_prefix(NODE_PREFIX) {
            return (!id.is_empty()).then(|| Self::Node(id.to_owned()));
        }
        let tag = key.as_str().strip_prefix(PAGE_PREFIX)?;
        ClassRelation::ALL
            .into_iter()
            .find(|relation| relation.tag() == tag)
            .map(Self::Page)
    }

    /// The class whose wiki page a click on this tip's link opens: the page link itself, or
    /// the node of a class. A workforce group and an owner have no page.
    pub(crate) fn page(&self, scene: Option<&ClassScene>) -> Option<ClassRelation> {
        match self {
            Self::Page(relation) => Some(*relation),
            Self::Node(id) => scene?.nodes.iter().find(|node| &node.id == id)?.class,
        }
    }
}

fn words(text: impl Into<String>) -> Span {
    Span::Words(text.into())
}

fn link(tip: &Tip, shown: impl Into<String>) -> Span {
    Span::Link {
        key: tip.key(),
        words: shown.into(),
    }
}

fn households(count: u64) -> String {
    tooltip::counted(count.into(), "household", "households")
}

/// The title of the wiki page of a class of the county the workspace shows.
pub(crate) fn page_title(relation: ClassRelation) -> String {
    format!("{} of Wayne County", mapping::class_name(relation))
}

/// Composes the tooltip for `tip` from the scene. A tip the scene does not hold says so and
/// invents nothing.
pub(crate) fn compose(tip: &Tip, scene: Option<&ClassScene>) -> Composed {
    match tip {
        Tip::Page(relation) => Composed {
            heading: page_title(*relation),
            lines: vec![vec![words(
                "The wiki page of this class: how many households stand in it, and whom it shares them with. Click to open it.",
            )]],
        },
        Tip::Node(id) => scene
            .and_then(|scene| {
                let node = scene.nodes.iter().find(|node| &node.id == id)?;
                Some(node_tip(scene, node))
            })
            .unwrap_or_else(|| Composed {
                heading: "Not in this reading".into(),
                lines: vec![vec![words(
                    "The class hypergraph on screen holds no such node.",
                )]],
            }),
    }
}

fn node_tip(scene: &ClassScene, node: &SceneNode) -> Composed {
    let mut lines = vec![vec![words(node.measure.clone())]];
    match node.class {
        Some(relation) => {
            class_lines(&mut lines, scene, node);
            lines.push(vec![
                words("Its record: "),
                link(&Tip::Page(relation), "the wiki page"),
            ]);
        }
        None => anchor_lines(&mut lines, scene, node),
    }
    Composed {
        heading: node.name.clone(),
        lines,
    }
}

/// One line for each workforce group and owner the class shares households with.
fn class_lines(lines: &mut Vec<Vec<Span>>, scene: &ClassScene, class: &SceneNode) {
    for edge in &scene.edges {
        let Some((anchor, classes)) = edge.spokes.split_first() else {
            continue;
        };
        let Some(shared) = classes.iter().find(|spoke| spoke.node == class.id) else {
            continue;
        };
        let name = scene
            .nodes
            .iter()
            .find(|node| node.id == anchor.node)
            .map_or(anchor.node.as_str(), |node| node.name.as_str());
        lines.push(vec![
            words(match edge.kind {
                EdgeKind::Workforce => "Works in ",
                EdgeKind::Ownership => "Holds a claim on ",
            }),
            link(&Tip::Node(anchor.node.clone()), name),
            words(format!(": {}", households(shared.households))),
        ]);
    }
}

/// One line for each class a workforce group or an owner shares households with.
fn anchor_lines(lines: &mut Vec<Vec<Span>>, scene: &ClassScene, anchor: &SceneNode) {
    let joined = scene
        .edges
        .iter()
        .filter(|edge| {
            edge.spokes
                .first()
                .is_some_and(|first| first.node == anchor.id)
        })
        .flat_map(|edge| edge.spokes.iter().skip(1));
    let mut any = false;
    for spoke in joined {
        let name = scene
            .nodes
            .iter()
            .find(|node| node.id == spoke.node)
            .map_or(spoke.node.as_str(), |node| node.name.as_str());
        lines.push(vec![
            words("Shares households with "),
            link(&Tip::Node(spoke.node.clone()), name),
            words(format!(": {}", households(spoke.households))),
        ]);
        any = true;
    }
    if !any {
        lines.push(vec![words(match anchor.kind {
            NodeKind::WorkforceGroup => "No class of the county shares a household with it.",
            NodeKind::Owner | NodeKind::OtherOwners | NodeKind::Class => {
                "No class of the county holds a claim on it."
            }
        })]);
    }
}

/// The scene as the workspace draws it now.
#[derive(SystemParam)]
struct Drawn<'w> {
    position: Navigation<'w>,
    reading: Res<'w, ClassGraphReading>,
    model: Res<'w, ClassSceneModel>,
}

impl Drawn<'_> {
    /// The scene on screen; `None` outside the workspace and while words stand in the
    /// graph's place, as in the known-only view. The model keeps the scene of the last
    /// reading it drew, so a tooltip asks here.
    fn scene(&self) -> Option<&ClassScene> {
        if self.position.workspace() != Some(Workspace::Classes)
            || scene::words(self.position.perspective(), &self.reading, &self.model).is_some()
        {
            return None;
        }
        self.model.scene()
    }
}

/// Closes every box when the workspace stops drawing the scene, so no box of the full-view
/// reading stays open in the known-only view while the pointer rests in it (UI-09).
fn close_with_the_scene(
    mut commands: Commands,
    drawn: Drawn,
    mut state: ResMut<TooltipState>,
    mut was_drawn: Local<bool>,
) {
    let now = drawn.scene().is_some();
    if *was_drawn && !now {
        state.close_all(&mut commands);
    }
    *was_drawn = now;
}

/// Fills each opened box this module's keys ask for.
fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    drawn: Drawn,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
) {
    for request in requests.read() {
        let Some(tip) = Tip::from_key(&request.key) else {
            continue;
        };
        let composed = compose(&tip, drawn.scene());
        tooltip::spawn_body(&mut commands, *theme, &fonts, request.body, &composed);
    }
}

/// A click on a link inside a box opens the wiki page of its class.
fn open_pages(
    mut pages: MessageReader<TooltipPageRequested>,
    drawn: Drawn,
    mut commands: MessageWriter<ClassesCommand>,
) {
    for page in pages.read() {
        let relation = Tip::from_key(&page.key).and_then(|tip| tip.page(drawn.scene()));
        if let Some(relation) = relation {
            commands.write(ClassesCommand::OpenPage(relation));
        }
    }
}

pub(super) fn install(app: &mut App) {
    tooltip::install(app);
    app.add_systems(
        Update,
        (
            close_with_the_scene.before(TooltipSystems::Step),
            fill_bodies.after(TooltipSystems::Step),
            // The command is read by `navigate`, which asks the reducer for the place.
            open_pages.before(plugin::navigate),
        ),
    );
}

#[cfg(test)]
#[path = "tooltip_tests.rs"]
mod tests;
