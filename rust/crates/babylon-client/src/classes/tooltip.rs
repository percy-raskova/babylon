//! Tooltips over the scene of the class hypergraph (PER-413): one for each node, and the way
//! from a class to its wiki page.
//!
//! A tooltip reads only the scene the workspace already holds, so it opens at once, and it
//! reads it only while the workspace draws it ([`Drawn`]): while words stand in the graph's
//! place, a box that is still open says that the reading holds no such node and shows no
//! value. In the known-only view the scene is the county's public statistics, so a tooltip
//! there shows those and no more (UI-09). A class lists the workforce groups and the owners
//! that share household groups with it. In the full view it also links its wiki page, which is
//! a page of that view alone. A group or an owner lists its classes, and each class there
//! links the class's own tooltip.
//!
//! A box must fit the window, and the kit does not limit its height. So a tooltip lists the
//! [`STRONGEST`] ties, the strongest first, and one line says how many more there are and where
//! they are listed. The way to the wiki page stays the last line of a class's box.
//!
//! The reader counts the household nodes of the graph, and each is a household group
//! (ADR342). A tooltip names the count so.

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
use crate::navigation::{ClassesPlate, Navigation};
use crate::tooltip::{self, Composed, Span};

/// What a tooltip of the workspace stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Tip {
    /// A node of the scene, by its id.
    Node(String),
    /// The wiki page of a class.
    Page(ClassRelation),
    /// How to read the arrows of the scene.
    Arrows,
}

const NODE_PREFIX: &str = "classes/node/";
const PAGE_PREFIX: &str = "classes/page/";
const ARROWS_KEY: &str = "classes/arrows";

impl Tip {
    /// The tooltip key that spells this tip.
    pub(crate) fn key(&self) -> TooltipKey {
        TooltipKey::new(match self {
            Self::Node(id) => format!("{NODE_PREFIX}{id}"),
            Self::Page(relation) => format!("{PAGE_PREFIX}{}", relation.tag()),
            Self::Arrows => ARROWS_KEY.to_owned(),
        })
    }

    /// The tip a key spells, or `None` for a key this module did not write.
    pub(crate) fn from_key(key: &TooltipKey) -> Option<Self> {
        if key.as_str() == ARROWS_KEY {
            return Some(Self::Arrows);
        }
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
    /// The known-only view has no class page, so nothing there opens one.
    pub(crate) fn page(&self, scene: Option<&ClassScene>) -> Option<ClassRelation> {
        if scene.is_some_and(|scene| !has_pages(scene)) {
            return None;
        }
        match self {
            Self::Page(relation) => Some(*relation),
            Self::Node(id) => scene?.nodes.iter().find(|node| &node.id == id)?.class,
            Self::Arrows => None,
        }
    }
}

/// Whether the classes of the scene have wiki pages: those of the full view do. The
/// known-only view maps the public reading, which names what it withholds.
fn has_pages(scene: &ClassScene) -> bool {
    scene.withheld.is_none()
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

/// The ties a box lists before it says how many more there are.
const STRONGEST: usize = 4;

/// One tie of a node: the node at its other end, and the household groups the two share.
struct Tie<'scene> {
    kind: EdgeKind,
    other: &'scene str,
    households: u64,
}

/// The ties a box lists, the strongest first, and the count of those it leaves out.
///
/// Ties of one count keep the order they come in, which is the scene's: the workforce groups
/// in the reader's order and then the owners, or the classes in class order. A box lists
/// every tie when at most one would be left out, because the line that stands for one tie
/// saves no room.
fn strongest(mut ties: Vec<Tie<'_>>) -> (Vec<Tie<'_>>, usize) {
    // A stable sort, so ties of one count keep their order.
    ties.sort_by_key(|tie| std::cmp::Reverse(tie.households));
    if ties.len() <= STRONGEST + 1 {
        return (ties, 0);
    }
    let more = ties.len() - STRONGEST;
    ties.truncate(STRONGEST);
    (ties, more)
}

/// `count` household groups, with the verb that agrees with the count.
///
/// The count opens the line and the link ends it. The pieces of a line wrap as wholes, so no
/// piece that opens a line of the box starts with punctuation.
fn groups_that(count: u64, one: &str, many: &str) -> Span {
    words(format!(
        "{} {} ",
        tooltip::counted(count.into(), "household group", "household groups"),
        if count == 1 { one } else { many }
    ))
}

/// The name the scene gives the node `id`, or the id where the scene holds no such node.
fn name_of<'scene>(scene: &'scene ClassScene, id: &'scene str) -> &'scene str {
    scene
        .nodes
        .iter()
        .find(|node| node.id == id)
        .map_or(id, |node| node.name.as_str())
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
                "The wiki page of this class: how many household groups stand in it, and whom it shares them with. Click to open it.",
            )]],
        },
        Tip::Arrows => Composed {
            heading: "What the arrows show".into(),
            lines: scene
                .and_then(ClassScene::flows_note)
                .as_deref()
                .unwrap_or("The scene on screen draws no arrows.")
                .lines()
                .map(|line| vec![words(line)])
                .collect(),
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
    // A class's measure takes a second line once the orientation has read its households.
    let mut lines: Vec<Vec<Span>> = node.measure.lines().map(|line| vec![words(line)]).collect();
    match node.class {
        Some(relation) => {
            class_lines(&mut lines, scene, node);
            if has_pages(scene) {
                lines.push(vec![
                    words("Its record: "),
                    link(&Tip::Page(relation), "the wiki page"),
                ]);
            }
        }
        None => anchor_lines(&mut lines, scene, node),
    }
    Composed {
        heading: node.name.clone(),
        lines,
    }
}

/// The strongest ties of a class: the workforce groups and the owners it shares household
/// groups with. Its wiki page lists every one.
fn class_lines(lines: &mut Vec<Vec<Span>>, scene: &ClassScene, class: &SceneNode) {
    let ties = scene
        .edges
        .iter()
        .filter_map(|edge| {
            let (anchor, classes) = edge.spokes.split_first()?;
            let shared = classes.iter().find(|spoke| spoke.node == class.id)?;
            Some(Tie {
                kind: edge.kind,
                other: anchor.node.as_str(),
                households: shared.households,
            })
        })
        .collect();
    let (shown, more) = strongest(ties);
    for tie in shown {
        lines.push(vec![
            match tie.kind {
                EdgeKind::Workforce => groups_that(tie.households, "works in", "work in"),
                EdgeKind::Ownership => {
                    groups_that(tie.households, "holds a claim on", "hold a claim on")
                }
            },
            link(&Tip::Node(tie.other.to_owned()), name_of(scene, tie.other)),
        ]);
    }
    if more > 0 {
        lines.push(vec![words(if has_pages(scene) {
            format!("And {more} more ties. The wiki page lists every one.")
        } else {
            format!("And {more} more ties.")
        })]);
    }
}

/// The strongest ties of a workforce group or an owner: the classes it shares household
/// groups with.
fn anchor_lines(lines: &mut Vec<Vec<Span>>, scene: &ClassScene, anchor: &SceneNode) {
    let ties: Vec<Tie<'_>> = scene
        .edges
        .iter()
        .filter(|edge| {
            edge.spokes
                .first()
                .is_some_and(|first| first.node == anchor.id)
        })
        .flat_map(|edge| {
            edge.spokes.iter().skip(1).map(|spoke| Tie {
                kind: edge.kind,
                other: spoke.node.as_str(),
                households: spoke.households,
            })
        })
        .collect();
    if ties.is_empty() {
        lines.push(vec![words(match anchor.kind {
            NodeKind::WorkforceGroup => "No class of the county shares a household group with it.",
            NodeKind::Owner | NodeKind::OtherOwners | NodeKind::Class => {
                "No class of the county holds a claim on it."
            }
        })]);
        return;
    }
    let (shown, more) = strongest(ties);
    for tie in shown {
        lines.push(vec![
            groups_that(tie.households, "shared with", "shared with"),
            link(&Tip::Node(tie.other.to_owned()), name_of(scene, tie.other)),
        ]);
    }
    if more > 0 {
        lines.push(vec![words(if has_pages(scene) {
            format!("And {more} more classes. Each class's wiki page lists its own ties.")
        } else {
            format!("And {more} more classes.")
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
    /// The scene on screen; `None` off its side of the plate and while words stand in the
    /// graph's place, as they do while the view changes. The model keeps the scene of the
    /// last reading it drew, so a tooltip asks here.
    fn scene(&self) -> Option<&ClassScene> {
        if self.position.classes_plate() != Some(ClassesPlate::Economy)
            || scene::words(&self.reading, &self.model).is_some()
        {
            return None;
        }
        self.model.scene()
    }
}

/// Closes every box when the workspace stops drawing the scene. A change of the view turns the
/// reading away first, so no box of the full-view reading stays open in the known-only view
/// while the pointer rests in it (UI-09).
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
