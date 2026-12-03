//! What the plate and the card share: a state, a cut frame with a shadow behind
//! it, and an optional header with a nameplate tab.
//!
//! A part is a wrapper entity, its root, with two children in drawing order: the
//! cut shadow, then the frame node that holds the header, the rules and the
//! content. The shadow is first, so the frame and its content draw over it.

use bevy::picking::Pickable;
use bevy::prelude::{
    AlignItems, Changed, Commands, Component, Entity, FlexDirection, JustifyContent, Node,
    PositionType, Query, UiRect, Val,
};
use bevy::ui::FocusPolicy;

use crate::theme::{
    cut_images, text, themed, ColorToken, CutFace, CutFrameSpec, CutShadowSpec, CutTabSpec,
    InterfaceFonts, Theme, ThemedCutFrame, ThemedCutTab, ThemedText, TypeStyle, SPACE_12, SPACE_16,
    SPACE_6, STROKE_FRAME, STROKE_HAIR, STROKE_HEAVY,
};

/// The state of a plate or a card: how its frame and its nameplate look. Change
/// it by inserting the new value on the part's root; `KitPlugin` gives the part
/// its new look in the same update.
///
/// A system that writes it runs before `InterfaceSystems::Follow`
/// (`.before(InterfaceSystems::Follow)`), or the part is painted one frame late.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub enum PartState {
    /// At rest: a `STROKE_FRAME` steel frame and a chrome nameplate tab.
    #[default]
    Neutral,
    /// Chosen: a `STROKE_HEAVY` gold frame.
    Selected,
    /// In danger: a `STROKE_HEAVY` crimson frame and a `crimson-deep` tab.
    Critical,
}

/// The sizes that make one kind of part: its cut, its shadow length and the
/// height of its nameplate tab.
#[derive(Clone, Copy, Debug)]
pub(super) struct PartSizes {
    /// The cut of the top-left and bottom-right corners.
    pub cut: f32,
    /// How far the shadow lies right and down.
    pub shadow: f32,
    /// The height of the nameplate tab.
    pub tab: f32,
}

/// The entities that make up a spawned part, kept on its root so the follow
/// system can reach them.
#[derive(Clone, Copy, Component, Debug)]
pub(super) struct PartParts {
    /// The node that carries the cut frame and holds the content.
    pub frame: Entity,
    /// The nameplate tab, when the part has a title.
    pub tab: Option<Entity>,
    /// The tab's label, when the part has a title.
    pub label: Option<Entity>,
    /// The sizes the part was spawned with.
    pub sizes: PartSizes,
}

/// The cut frame of a part with a cut of `cut` pixels in `state`.
pub(super) fn frame_spec(cut: f32, state: PartState) -> CutFrameSpec {
    let (stroke, first, second) = match state {
        PartState::Neutral => (STROKE_FRAME, ColorToken::Chrome2, ColorToken::Chrome4),
        PartState::Selected => (STROKE_HEAVY, ColorToken::Gold, ColorToken::Gold),
        PartState::Critical => (STROKE_HEAVY, ColorToken::Crimson, ColorToken::Crimson),
    };
    CutFrameSpec::new(cut, stroke, first, second, CutFace::Fill(ColorToken::Plate))
}

/// The nameplate tab of a part whose frame is `frame`, `height` pixels high.
pub(super) fn tab_spec(frame: CutFrameSpec, height: f32, state: PartState) -> CutTabSpec {
    let face = match state {
        PartState::Critical => CutFace::Fill(ColorToken::CrimsonDeep),
        PartState::Neutral | PartState::Selected => CutFace::Chrome,
    };
    CutTabSpec::nested_in(frame, height, face)
}

/// The colour of the tab's label: `on-chrome` on chrome, `ink` on `crimson-deep`.
const fn label_token(state: PartState) -> ColorToken {
    match state {
        PartState::Critical => ColorToken::Ink,
        PartState::Neutral | PartState::Selected => ColorToken::OnChrome,
    }
}

/// The frame node's border, which keeps the content inside the frame.
fn frame_border(frame: CutFrameSpec) -> UiRect {
    UiRect::all(Val::Px(f32::from(frame.stroke())))
}

/// The padding of a part's body that follows a header row: `SPACE_12` above,
/// `SPACE_16` at the sides and below. A body that is the part's first child is
/// padded `SPACE_16` all round instead.
pub(super) const fn padding_under_header() -> UiRect {
    UiRect {
        left: Val::Px(SPACE_16),
        right: Val::Px(SPACE_16),
        top: Val::Px(SPACE_12),
        bottom: Val::Px(SPACE_16),
    }
}

/// A hair rule in `chrome-4` across its parent.
pub(super) fn rule(commands: &mut Commands, theme: Theme) -> Entity {
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(STROKE_HAIR),
                flex_shrink: 0.0,
                ..Node::default()
            },
            themed::background(&theme, ColorToken::Chrome4),
        ))
        .id()
}

/// Spawns the cut shadow of a part with a cut of `cut` pixels: an absolutely
/// placed node as large as the part's root, moved right and down by `length`.
/// The pointer ignores it. The caller makes it the first child of the root, so
/// the frame node draws over it.
pub(super) fn spawn_shadow(commands: &mut Commands, cut: f32, length: f32) -> Entity {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(length),
                top: Val::Px(length),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..Node::default()
            },
            cut_images::shadow(CutShadowSpec::new(cut)),
            Pickable::IGNORE,
            FocusPolicy::Pass,
        ))
        .id()
}

/// The entities of a part's shell.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shell {
    /// The root: the wrapper that carries the state.
    pub root: Entity,
    /// The frame node: add the body, and a footer, to it with `add_children`.
    pub frame: Entity,
    /// The nameplate tab, when the part has a title.
    pub tab: Option<Entity>,
    /// The right end of the header row, when the part has a title.
    pub header_end: Option<Entity>,
}

/// Spawns the shell of a part: the root, the cut shadow and the frame node,
/// and, when `title` is given, the header row with its tab and the rule under
/// it. The caller adds the marker and the content.
pub(super) fn spawn_shell(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    sizes: PartSizes,
    state: PartState,
    title: Option<&str>,
) -> Shell {
    let frame_look = frame_spec(sizes.cut, state);
    let shadow = spawn_shadow(commands, sizes.cut, sizes.shadow);
    let frame = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                border: frame_border(frame_look),
                ..Node::default()
            },
            cut_images::frame(frame_look),
        ))
        .id();
    let header = title.map(|title| {
        spawn_header(
            commands, theme, fonts, sizes, state, title, frame_look, frame,
        )
    });
    let root = commands
        .spawn((
            state,
            PartParts {
                frame,
                tab: header.map(|header| header.tab),
                label: header.map(|header| header.label),
                sizes,
            },
            Node {
                flex_direction: FlexDirection::Column,
                ..Node::default()
            },
        ))
        .add_children(&[shadow, frame])
        .id();
    Shell {
        root,
        frame,
        tab: header.map(|header| header.tab),
        header_end: header.map(|header| header.end),
    }
}

/// The entities of a header row.
#[derive(Clone, Copy, Debug)]
struct Header {
    tab: Entity,
    label: Entity,
    end: Entity,
}

/// Spawns the header row of a titled part, with its tab, the slot at its right
/// end and the rule under it, and adds the row and the rule to `frame`.
#[expect(
    clippy::too_many_arguments,
    reason = "the header is built from the part's look and its place in the tree"
)]
fn spawn_header(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    sizes: PartSizes,
    state: PartState,
    title: &str,
    frame_look: CutFrameSpec,
    frame: Entity,
) -> Header {
    let spec = tab_spec(frame_look, sizes.tab, state);
    let label = commands
        .spawn(text::text(
            &theme,
            fonts,
            TypeStyle::Nameplate,
            label_token(state),
            title,
        ))
        .id();
    let tab = commands
        .spawn((
            Node {
                height: Val::Px(sizes.tab),
                flex_shrink: 0.0,
                align_items: AlignItems::Center,
                // The diagonal end is as wide as the tab is high: keep the
                // label clear of it.
                padding: UiRect {
                    left: Val::Px(SPACE_12),
                    right: Val::Px(sizes.tab),
                    ..UiRect::ZERO
                },
                ..Node::default()
            },
            cut_images::tab(spec),
        ))
        .add_child(label)
        .id();
    let end = commands
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(SPACE_6),
            padding: UiRect::horizontal(Val::Px(SPACE_12)),
            ..Node::default()
        })
        .id();
    let row = commands
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..Node::default()
        })
        .add_children(&[tab, end])
        .id();
    let under = rule(commands, theme);
    commands.entity(frame).add_children(&[row, under]);
    Header { tab, label, end }
}

/// Gives each part whose state changed its new frame, border, tab and label.
/// It runs in `InterfaceSystems::Follow`; the painting systems then paint the
/// new specs in the same update.
///
/// # Panics
///
/// Panics when a part lost its frame, tab or label entity: they live as long as
/// the root, so a caller despawned one of them by hand.
pub(crate) fn follow_part_state(
    parts: Query<(&PartState, &PartParts), Changed<PartState>>,
    mut frames: Query<(&mut ThemedCutFrame, &mut Node)>,
    mut tabs: Query<&mut ThemedCutTab>,
    mut labels: Query<&mut ThemedText>,
) {
    for (state, found) in &parts {
        let frame_look = frame_spec(found.sizes.cut, *state);
        let (mut frame, mut node) = frames
            .get_mut(found.frame)
            .expect("a part's frame lives as long as its root");
        if frame.0 != frame_look {
            frame.0 = frame_look;
        }
        let border = frame_border(frame_look);
        if node.border != border {
            node.border = border;
        }
        if let Some(tab) = found.tab {
            let look = tab_spec(frame_look, found.sizes.tab, *state);
            let mut themed_tab = tabs
                .get_mut(tab)
                .expect("a part's tab lives as long as its root");
            if themed_tab.0 != look {
                themed_tab.0 = look;
            }
        }
        if let Some(label) = found.label {
            let token = label_token(*state);
            let mut words = labels
                .get_mut(label)
                .expect("a part's label lives as long as its root");
            if words.0 != token {
                words.0 = token;
            }
        }
    }
}
