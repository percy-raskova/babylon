//! The plate.

use bevy::prelude::{Commands, Component, Entity, FlexDirection, Node, UiRect, Val};

use super::cut_part::{self, PartSizes, PartState};
use crate::theme::{
    InterfaceFonts, Theme, CUT_LG, SHADOW_PLATE, SIZE_PLATE_NAMEPLATE, SPACE_16, SPACE_8,
};

/// A framed panel: a cut plate frame, a hard cut shadow and, with a title, a
/// header row with a nameplate tab. Put content in its body.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct Plate;

/// The body of a plate; put content in it as children.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct PlateBody;

/// The footer row of a plate that asked for one; put content in it as children.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct PlateFooter;

/// How a plate's body is padded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyPadding {
    /// `SPACE_12` above and `SPACE_16` at the sides and below when the plate has
    /// a title, which puts a header row above the body; `SPACE_16` all round
    /// when it has none.
    Padded,
    /// No padding: the content meets the frame's inner edge, and a caller adds
    /// the space it wants with a wrapper (a menu list is flush at the sides).
    /// Only a titled plate may be flush: without a header, the content would
    /// enter the plate's cut corner.
    Flush,
}

/// What a plate is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlateSpec<'a> {
    /// The title in the nameplate tab. A plate with no title has no header row
    /// and no rule.
    pub title: Option<&'a str>,
    /// The state the plate starts in. Change it later by inserting a new
    /// [`PartState`] on the root.
    pub state: PartState,
    /// How the body is padded.
    pub body: BodyPadding,
    /// Whether the plate has a footer row under a hair rule, inside the frame
    /// after the body.
    pub footer: bool,
}

/// The entities of a spawned plate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlateSlots {
    /// The plate itself: the wrapper that carries [`Plate`] and its state.
    pub root: Entity,
    /// The right end of the header row, present only with a title; put a note
    /// or chips in it.
    pub header_end: Option<Entity>,
    /// The body, where the caller adds content.
    pub body: Entity,
    /// The footer row, when the plate asked for one: a column the full width of
    /// the frame, padded `SPACE_8` by `SPACE_16`, so a wrapping row of key hints
    /// fits it.
    pub footer: Option<Entity>,
}

/// The padding of the body of `spec`: none when flush, else under a header when
/// the plate has a title.
const fn body_padding(spec: PlateSpec<'_>) -> UiRect {
    match (spec.body, spec.title.is_some()) {
        (BodyPadding::Flush, _) => UiRect::ZERO,
        (BodyPadding::Padded, true) => cut_part::padding_under_header(),
        (BodyPadding::Padded, false) => UiRect {
            left: Val::Px(SPACE_16),
            right: Val::Px(SPACE_16),
            top: Val::Px(SPACE_16),
            bottom: Val::Px(SPACE_16),
        },
    }
}

/// Spawns a plate and returns its slots; the caller adds children to the body.
///
/// # Panics
///
/// Panics when the spec has a flush body and no title: the content of a
/// plate with no header would enter the cut corner.
pub fn plate(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    spec: PlateSpec<'_>,
) -> PlateSlots {
    assert!(
        !(spec.body == BodyPadding::Flush && spec.title.is_none()),
        "a plate with no title cannot have a flush body: its content would enter the cut corner"
    );
    let shell = cut_part::spawn_shell(
        commands,
        *theme,
        fonts,
        PartSizes {
            cut: CUT_LG,
            shadow: SHADOW_PLATE,
            tab: SIZE_PLATE_NAMEPLATE,
        },
        spec.state,
        spec.title,
    );
    commands.entity(shell.root).insert(Plate);
    let body = commands
        .spawn((
            PlateBody,
            Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                padding: body_padding(spec),
                ..Node::default()
            },
        ))
        .id();
    commands.entity(shell.frame).add_child(body);
    let footer = spec.footer.then(|| {
        let under = cut_part::rule(commands, *theme);
        let row = commands
            .spawn((
                PlateFooter,
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::axes(Val::Px(SPACE_16), Val::Px(SPACE_8)),
                    ..Node::default()
                },
            ))
            .id();
        commands.entity(shell.frame).add_children(&[under, row]);
        row
    });
    PlateSlots {
        root: shell.root,
        header_end: shell.header_end,
        body,
        footer,
    }
}

#[cfg(test)]
mod tests {
    use bevy::picking::Pickable;
    use bevy::prelude::{
        App, ChildOf, Children, Entity, FlexDirection, Node, PositionType, UiRect, Val, World,
    };

    use super::{BodyPadding, Plate, PlateBody, PlateFooter, PlateSlots, PlateSpec};
    use crate::kit::cut_part::{PartParts, PartState};
    use crate::kit::plate;
    use crate::kit::test_support;
    use crate::theme::{
        ColorToken, CutFace, CutFrameSpec, CutShadowSpec, CutTabSpec, ThemedBackground,
        ThemedCutFrame, ThemedCutShadow, ThemedCutTab, ThemedText, TypeStyle, CUT_LG, SHADOW_PLATE,
        SIZE_PLATE_NAMEPLATE, SPACE_12, SPACE_16, SPACE_8, STROKE_FRAME, STROKE_HAIR, STROKE_HEAVY,
    };

    fn frame_for(state: PartState) -> CutFrameSpec {
        let (stroke, first, second) = match state {
            PartState::Neutral => (STROKE_FRAME, ColorToken::Chrome2, ColorToken::Chrome4),
            PartState::Selected => (STROKE_HEAVY, ColorToken::Gold, ColorToken::Gold),
            PartState::Critical => (STROKE_HEAVY, ColorToken::Crimson, ColorToken::Crimson),
        };
        CutFrameSpec::new(
            CUT_LG,
            stroke,
            first,
            second,
            CutFace::Fill(ColorToken::Plate),
        )
    }

    fn spawn(app: &mut App, title: Option<&'static str>, state: PartState) -> PlateSlots {
        spawn_spec(
            app,
            PlateSpec {
                title,
                state,
                body: BodyPadding::Padded,
                footer: false,
            },
        )
    }

    fn spawn_spec(app: &mut App, spec: PlateSpec<'static>) -> PlateSlots {
        test_support::spawn_with(app, |commands, theme, fonts| {
            plate::plate(commands, theme, fonts, spec)
        })
    }

    fn parts(world: &World, root: Entity) -> PartParts {
        *world
            .entity(root)
            .get::<PartParts>()
            .expect("a plate root carries its parts")
    }

    #[test]
    fn a_plate_has_its_marker_its_state_and_no_paint_of_its_own() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, None, PartState::Neutral);
        let world = app.world();
        let root = world.entity(slots.root);
        assert!(root.contains::<Plate>());
        assert_eq!(root.get::<PartState>(), Some(&PartState::Neutral));
        let frame = parts(world, slots.root).frame;
        for entity in [slots.root, frame] {
            test_support::assert_no_paint_of_its_own(world, entity);
        }
        assert!(world.entity(slots.body).contains::<PlateBody>());
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn the_frame_of_each_state_is_the_specified_cut_frame() {
        for state in [PartState::Neutral, PartState::Selected, PartState::Critical] {
            let mut app = test_support::kit_plugin_app();
            let slots = spawn(&mut app, Some("Menu"), state);
            let frame = parts(app.world(), slots.root).frame;
            assert_eq!(
                app.world().entity(frame).get::<ThemedCutFrame>(),
                Some(&ThemedCutFrame(frame_for(state))),
                "{state:?}"
            );
        }
    }

    #[test]
    fn a_state_change_gives_the_new_look_after_one_update() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, Some("Menu"), PartState::Neutral);
        app.update();
        app.world_mut()
            .entity_mut(slots.root)
            .insert(PartState::Critical);
        app.update();
        let world = app.world();
        let found = parts(world, slots.root);
        let frame = world.entity(found.frame);
        assert_eq!(
            frame.get::<ThemedCutFrame>(),
            Some(&ThemedCutFrame(frame_for(PartState::Critical)))
        );
        assert_eq!(
            frame.get::<Node>().map(|node| node.border),
            Some(UiRect::all(Val::Px(STROKE_HEAVY)))
        );
        let tab = found.tab.expect("a titled plate has a tab");
        assert_eq!(
            world.entity(tab).get::<ThemedCutTab>(),
            Some(&ThemedCutTab(CutTabSpec::nested_in(
                frame_for(PartState::Critical),
                SIZE_PLATE_NAMEPLATE,
                CutFace::Fill(ColorToken::CrimsonDeep)
            )))
        );
        let label = found.label.expect("a titled plate has a label");
        assert_eq!(
            world.entity(label).get::<ThemedText>(),
            Some(&ThemedText(ColorToken::Ink))
        );
        app.world_mut()
            .entity_mut(slots.root)
            .insert(PartState::Neutral);
        app.update();
        assert_eq!(
            app.world()
                .entity(found.frame)
                .get::<ThemedCutFrame>()
                .map(|themed| themed.0),
            Some(frame_for(PartState::Neutral))
        );
    }

    #[test]
    fn a_titled_plate_has_a_nameplate_tab_a_header_end_and_a_hair_rule() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, Some("Menu"), PartState::Neutral);
        let world = app.world();
        let found = parts(world, slots.root);
        let tab = found.tab.expect("a titled plate has a tab");
        assert_eq!(
            world.entity(tab).get::<ThemedCutTab>(),
            Some(&ThemedCutTab(CutTabSpec::nested_in(
                frame_for(PartState::Neutral),
                SIZE_PLATE_NAMEPLATE,
                CutFace::Chrome
            )))
        );
        let tab_node = test_support::node_of(world, tab);
        assert_eq!(tab_node.height, Val::Px(SIZE_PLATE_NAMEPLATE));
        test_support::assert_text(
            world,
            tab,
            "MENU",
            TypeStyle::Nameplate,
            ColorToken::OnChrome,
        );
        let end = slots.header_end.expect("a titled plate has a header end");
        let header = world
            .entity(end)
            .get::<ChildOf>()
            .expect("the header end is in the header row")
            .parent();
        assert_eq!(
            world.entity(tab).get::<ChildOf>().map(ChildOf::parent),
            Some(header)
        );
        let header_node = test_support::node_of(world, header);
        assert_eq!(header_node.flex_direction, FlexDirection::Row);
        // The rule follows the header row, then the body, inside the frame.
        let inside: Vec<Entity> = world
            .entity(found.frame)
            .get::<Children>()
            .expect("the frame holds the header, the rule and the body")
            .to_vec();
        assert_eq!(inside.len(), 3);
        assert_eq!(inside[0], header);
        assert_eq!(inside[2], slots.body);
        let rule = world.entity(inside[1]);
        assert_eq!(
            rule.get::<ThemedBackground>(),
            Some(&ThemedBackground(ColorToken::Chrome4))
        );
        assert_eq!(
            rule.get::<Node>().map(|node| node.height),
            Some(Val::Px(STROKE_HAIR))
        );
        assert_eq!(
            rule.get::<Node>().map(|node| node.width),
            Some(Val::Percent(100.0))
        );
    }

    #[test]
    fn a_plate_with_no_title_has_no_header_no_tab_and_no_rule() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, None, PartState::Neutral);
        assert_eq!(slots.header_end, None);
        let world = app.world();
        let found = parts(world, slots.root);
        assert_eq!(found.tab, None);
        assert_eq!(found.label, None);
        let inside: Vec<Entity> = world
            .entity(found.frame)
            .get::<Children>()
            .expect("the frame holds the body")
            .to_vec();
        assert_eq!(inside, vec![slots.body]);
    }

    #[test]
    fn a_padded_body_is_a_column_padded_sixteen_when_the_plate_has_no_title() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, None, PartState::Neutral);
        let body = test_support::node_of(app.world(), slots.body);
        assert_eq!(body.padding, UiRect::all(Val::Px(SPACE_16)));
        assert_eq!(body.flex_direction, FlexDirection::Column);
    }

    #[test]
    fn a_padded_body_under_a_header_is_twelve_above_and_sixteen_at_the_sides_and_below() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, Some("Menu"), PartState::Neutral);
        let body = test_support::node_of(app.world(), slots.body);
        assert_eq!(
            body.padding,
            UiRect {
                left: Val::Px(SPACE_16),
                right: Val::Px(SPACE_16),
                top: Val::Px(SPACE_12),
                bottom: Val::Px(SPACE_16),
            }
        );
    }

    #[test]
    fn a_flush_body_has_no_padding() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn_spec(
            &mut app,
            PlateSpec {
                title: Some("Menu"),
                state: PartState::Neutral,
                body: BodyPadding::Flush,
                footer: false,
            },
        );
        let body = test_support::node_of(app.world(), slots.body);
        assert_eq!(body.padding, UiRect::ZERO);
        assert_eq!(body.flex_direction, FlexDirection::Column);
    }

    #[test]
    #[should_panic(expected = "a plate with no title cannot have a flush body")]
    fn a_flush_body_on_a_plate_with_no_title_panics() {
        let mut app = test_support::kit_plugin_app();
        spawn_spec(
            &mut app,
            PlateSpec {
                title: None,
                state: PartState::Neutral,
                body: BodyPadding::Flush,
                footer: false,
            },
        );
    }

    #[test]
    fn a_plate_that_asks_for_a_footer_has_a_hair_rule_and_a_footer_after_the_body() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn_spec(
            &mut app,
            PlateSpec {
                title: Some("Menu"),
                state: PartState::Neutral,
                body: BodyPadding::Padded,
                footer: true,
            },
        );
        let world = app.world();
        let footer = slots.footer.expect("the plate asked for a footer");
        assert!(world.entity(footer).contains::<PlateFooter>());
        let inside = world
            .entity(parts(world, slots.root).frame)
            .get::<Children>()
            .expect("the frame has children")
            .to_vec();
        assert_eq!(inside.len(), 5, "header, rule, body, rule, footer");
        assert_eq!(inside[2], slots.body);
        assert_eq!(inside[4], footer);
        let rule = world.entity(inside[3]);
        assert_eq!(
            rule.get::<ThemedBackground>(),
            Some(&ThemedBackground(ColorToken::Chrome4))
        );
        assert_eq!(
            rule.get::<Node>().map(|node| node.height),
            Some(Val::Px(STROKE_HAIR))
        );
        let node = test_support::node_of(world, footer);
        assert_eq!(
            node.padding,
            UiRect::axes(Val::Px(SPACE_16), Val::Px(SPACE_8))
        );
        assert_eq!(node.flex_direction, FlexDirection::Column);
    }

    #[test]
    fn a_plate_that_does_not_ask_for_a_footer_has_none() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, Some("Menu"), PartState::Neutral);
        assert_eq!(slots.footer, None);
    }

    #[test]
    fn the_shadow_is_a_cut_shadow_behind_the_frame_that_the_pointer_ignores() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, Some("Menu"), PartState::Neutral);
        let world = app.world();
        let found = parts(world, slots.root);
        let children: Vec<Entity> = world
            .entity(slots.root)
            .get::<Children>()
            .expect("the root holds the shadow and the frame")
            .to_vec();
        assert_eq!(children.len(), 2);
        assert_eq!(
            children[1], found.frame,
            "the frame is drawn after the shadow"
        );
        let shadow = world.entity(children[0]);
        assert_eq!(
            shadow.get::<ThemedCutShadow>(),
            Some(&ThemedCutShadow(CutShadowSpec::new(CUT_LG)))
        );
        assert_eq!(shadow.get::<Pickable>(), Some(&Pickable::IGNORE));
        let node = shadow.get::<Node>().expect("the shadow is a node");
        assert_eq!(node.position_type, PositionType::Absolute);
        assert_eq!(node.left, Val::Px(SHADOW_PLATE));
        assert_eq!(node.top, Val::Px(SHADOW_PLATE));
        assert_eq!(node.width, Val::Percent(100.0));
        assert_eq!(node.height, Val::Percent(100.0));
    }
}
