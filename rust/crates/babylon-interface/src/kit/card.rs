//! The card.

use bevy::prelude::{AlignItems, Commands, Component, Entity, FlexDirection, Node, UiRect, Val};

use super::cut_part::{self, PartSizes, PartState};
use crate::theme::{
    text, ColorToken, InterfaceFonts, Theme, TypeStyle, CUT_MD, SHADOW_CARD, SIZE_CARD_MIN,
    SIZE_NAMEPLATE, SPACE_12, SPACE_16, SPACE_6,
};

/// A framed card: a cut frame with a nameplate tab over a padded body.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct Card;

/// The nameplate tab at the top left of a card, which carries its title.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct CardNameplate;

/// The padded body of a card; put content in it as children. It is padded
/// `SPACE_12` above and `SPACE_16` at the sides and below, as it follows the
/// header row.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct CardBody;

/// The footer row of a card that asked for one; put content in it as children.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct CardFooter;

/// What a card is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardSpec<'a> {
    /// The title in the nameplate tab.
    pub title: &'a str,
    /// A question that becomes the first line of the body, in the caption style
    /// and gold.
    pub question: Option<&'a str>,
    /// The state the card starts in. Change it later by inserting a new
    /// [`PartState`] on the root.
    pub state: PartState,
    /// Whether the card has a footer row under a hair rule.
    pub footer: bool,
}

/// The entities of a spawned card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardSlots {
    /// The card itself: the wrapper that carries [`Card`] and its state.
    pub root: Entity,
    /// The nameplate tab.
    pub nameplate: Entity,
    /// The right end of the header row; put chips or a note in it.
    pub header_end: Entity,
    /// The body, where the caller adds content after the optional question.
    pub body: Entity,
    /// The footer row, when the card asked for one.
    pub footer: Option<Entity>,
}

/// Spawns a card. A card is at least `SIZE_CARD_MIN` wide.
///
/// # Panics
///
/// Never in practice: a card always has a title, so its shell always has a tab
/// and a header end.
pub fn card(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    spec: CardSpec<'_>,
) -> CardSlots {
    let shell = cut_part::spawn_shell(
        commands,
        *theme,
        fonts,
        PartSizes {
            cut: CUT_MD,
            shadow: SHADOW_CARD,
            tab: SIZE_NAMEPLATE,
        },
        spec.state,
        Some(spec.title),
    );
    let (nameplate, header_end) = shell
        .tab
        .zip(shell.header_end)
        .expect("a card has a title, so its shell has a tab and a header end");
    commands
        .entity(shell.root)
        .insert(Card)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.min_width = Val::Px(SIZE_CARD_MIN);
        });
    commands.entity(nameplate).insert(CardNameplate);
    let body = commands
        .spawn((
            CardBody,
            Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                row_gap: Val::Px(SPACE_12),
                padding: cut_part::padding_under_header(),
                ..Node::default()
            },
        ))
        .id();
    if let Some(question) = spec.question {
        commands.entity(body).with_child(text::text(
            theme,
            fonts,
            TypeStyle::Caption,
            ColorToken::Gold,
            question,
        ));
    }
    commands.entity(shell.frame).add_child(body);
    let footer = spec.footer.then(|| {
        let under = cut_part::rule(commands, *theme);
        let row = commands
            .spawn((
                CardFooter,
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(SPACE_6),
                    padding: UiRect::axes(Val::Px(SPACE_16), Val::Px(SPACE_12)),
                    ..Node::default()
                },
            ))
            .id();
        commands.entity(shell.frame).add_children(&[under, row]);
        row
    });
    CardSlots {
        root: shell.root,
        nameplate,
        header_end,
        body,
        footer,
    }
}

#[cfg(test)]
mod tests {
    use bevy::picking::Pickable;
    use bevy::prelude::{App, ChildOf, Children, Entity, FlexDirection, Node, UiRect, Val, World};

    use super::{Card, CardBody, CardFooter, CardNameplate, CardSlots, CardSpec};
    use crate::kit::card;
    use crate::kit::cut_part::{PartParts, PartState};
    use crate::kit::test_support;
    use crate::theme::{
        ColorToken, CutFace, CutFrameSpec, CutShadowSpec, CutTabSpec, Theme, ThemedBackground,
        ThemedCutFrame, ThemedCutShadow, ThemedCutTab, ThemedText, TypeStyle, CUT_MD, SHADOW_CARD,
        SIZE_CARD_MIN, SIZE_NAMEPLATE, SPACE_12, SPACE_16, STROKE_FRAME, STROKE_HAIR, STROKE_HEAVY,
    };

    fn frame_for(state: PartState) -> CutFrameSpec {
        let (stroke, first, second) = match state {
            PartState::Neutral => (STROKE_FRAME, ColorToken::Chrome2, ColorToken::Chrome4),
            PartState::Selected => (STROKE_HEAVY, ColorToken::Gold, ColorToken::Gold),
            PartState::Critical => (STROKE_HEAVY, ColorToken::Crimson, ColorToken::Crimson),
        };
        CutFrameSpec::new(
            CUT_MD,
            stroke,
            first,
            second,
            CutFace::Fill(ColorToken::Plate),
        )
    }

    fn spawn(app: &mut App, spec: CardSpec<'static>) -> CardSlots {
        test_support::spawn_with(app, |commands, theme, fonts| {
            card::card(commands, theme, fonts, spec)
        })
    }

    fn spec(question: Option<&'static str>, state: PartState, footer: bool) -> CardSpec<'static> {
        CardSpec {
            title: "Signals",
            question,
            state,
            footer,
        }
    }

    fn parts(world: &World, root: Entity) -> PartParts {
        *world
            .entity(root)
            .get::<PartParts>()
            .expect("a card root carries its parts")
    }

    #[test]
    fn a_card_has_its_marker_its_state_a_nameplate_a_body_and_no_paint_of_its_own() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, spec(Some("Who pays?"), PartState::Neutral, false));
        let world = app.world();
        let root = world.entity(slots.root);
        assert!(root.contains::<Card>());
        assert_eq!(root.get::<PartState>(), Some(&PartState::Neutral));
        let frame = parts(world, slots.root).frame;
        for entity in [slots.root, frame] {
            test_support::assert_no_paint_of_its_own(world, entity);
        }
        assert!(world.entity(slots.nameplate).contains::<CardNameplate>());
        assert!(world.entity(slots.body).contains::<CardBody>());
        assert_eq!(slots.footer, None);
        assert_eq!(test_support::child_count(world, slots.body), 1);
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn the_frame_of_each_state_is_the_specified_cut_frame() {
        for state in [PartState::Neutral, PartState::Selected, PartState::Critical] {
            let mut app = test_support::kit_plugin_app();
            let slots = spawn(&mut app, spec(None, state, false));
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
        let slots = spawn(&mut app, spec(None, PartState::Neutral, false));
        app.update();
        app.world_mut()
            .entity_mut(slots.root)
            .insert(PartState::Selected);
        app.update();
        let world = app.world();
        let found = parts(world, slots.root);
        assert_eq!(
            world.entity(found.frame).get::<ThemedCutFrame>(),
            Some(&ThemedCutFrame(frame_for(PartState::Selected)))
        );
        assert_eq!(
            world.entity(slots.nameplate).get::<ThemedCutTab>(),
            Some(&ThemedCutTab(CutTabSpec::nested_in(
                frame_for(PartState::Selected),
                SIZE_NAMEPLATE,
                CutFace::Chrome
            )))
        );
        app.world_mut()
            .entity_mut(slots.root)
            .insert(PartState::Critical);
        app.update();
        let world = app.world();
        assert_eq!(
            world.entity(slots.nameplate).get::<ThemedCutTab>(),
            Some(&ThemedCutTab(CutTabSpec::nested_in(
                frame_for(PartState::Critical),
                SIZE_NAMEPLATE,
                CutFace::Fill(ColorToken::CrimsonDeep)
            )))
        );
        let label = found.label.expect("a card has a label");
        assert_eq!(
            world.entity(label).get::<ThemedText>(),
            Some(&ThemedText(ColorToken::Ink))
        );
    }

    #[test]
    fn the_nameplate_tab_is_a_chrome_tab_with_the_title_and_a_header_end_beside_it() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, spec(None, PartState::Neutral, false));
        let world = app.world();
        assert_eq!(
            world.entity(slots.nameplate).get::<ThemedCutTab>(),
            Some(&ThemedCutTab(CutTabSpec::nested_in(
                frame_for(PartState::Neutral),
                SIZE_NAMEPLATE,
                CutFace::Chrome
            )))
        );
        assert_eq!(
            test_support::node_of(world, slots.nameplate).height,
            Val::Px(SIZE_NAMEPLATE)
        );
        test_support::assert_text(
            world,
            slots.nameplate,
            "SIGNALS",
            TypeStyle::Nameplate,
            ColorToken::OnChrome,
        );
        let tab_parent = world
            .entity(slots.nameplate)
            .get::<ChildOf>()
            .map(ChildOf::parent);
        let end_parent = world
            .entity(slots.header_end)
            .get::<ChildOf>()
            .map(ChildOf::parent);
        assert!(tab_parent.is_some());
        assert_eq!(tab_parent, end_parent);
    }

    #[test]
    fn the_frame_holds_the_header_the_rule_the_body_and_the_footer_in_order() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, spec(Some("Who pays?"), PartState::Neutral, true));
        let world = app.world();
        let found = parts(world, slots.root);
        let inside: Vec<Entity> = world
            .entity(found.frame)
            .get::<Children>()
            .expect("the frame has children")
            .to_vec();
        assert_eq!(inside.len(), 5);
        for rule in [inside[1], inside[3]] {
            let rule = world.entity(rule);
            assert_eq!(
                rule.get::<ThemedBackground>(),
                Some(&ThemedBackground(ColorToken::Chrome4))
            );
            assert_eq!(
                rule.get::<Node>().map(|node| node.height),
                Some(Val::Px(STROKE_HAIR))
            );
        }
        assert_eq!(inside[2], slots.body);
        let footer = slots.footer.expect("a card asked for a footer has one");
        assert_eq!(inside[4], footer);
        assert!(world.entity(footer).contains::<CardFooter>());
    }

    #[test]
    fn a_card_keeps_its_least_width_its_question_and_its_body_spacing() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, spec(Some("Who pays?"), PartState::Neutral, false));
        let world = app.world();
        let root = test_support::node_of(world, slots.root);
        assert_eq!(root.min_width, Val::Px(SIZE_CARD_MIN));
        test_support::assert_text(
            world,
            slots.body,
            "Who pays?",
            TypeStyle::Caption,
            ColorToken::Gold,
        );
        let body = test_support::node_of(world, slots.body);
        assert_eq!(
            body.padding,
            UiRect {
                left: Val::Px(SPACE_16),
                right: Val::Px(SPACE_16),
                top: Val::Px(SPACE_12),
                bottom: Val::Px(SPACE_16),
            },
            "the body follows the header row: 12 above, 16 at the sides and below"
        );
        assert_eq!(body.row_gap, Val::Px(SPACE_12));
        assert_eq!(body.flex_direction, FlexDirection::Column);
    }

    #[test]
    fn the_shadow_is_a_cut_shadow_behind_the_frame_that_the_pointer_ignores() {
        let mut app = test_support::kit_plugin_app();
        let slots = spawn(&mut app, spec(None, PartState::Neutral, false));
        let world = app.world();
        let children: Vec<Entity> = world
            .entity(slots.root)
            .get::<Children>()
            .expect("the root holds the shadow and the frame")
            .to_vec();
        assert_eq!(children.len(), 2);
        assert_eq!(children[1], parts(world, slots.root).frame);
        let shadow = world.entity(children[0]);
        assert_eq!(
            shadow.get::<ThemedCutShadow>(),
            Some(&ThemedCutShadow(CutShadowSpec::new(CUT_MD)))
        );
        assert_eq!(shadow.get::<Pickable>(), Some(&Pickable::IGNORE));
        let node = shadow.get::<Node>().expect("the shadow is a node");
        assert_eq!(node.left, Val::Px(SHADOW_CARD));
        assert_eq!(node.top, Val::Px(SHADOW_CARD));
    }

    #[test]
    fn a_theme_switch_repaints_the_nameplate_label() {
        let mut app = test_support::kit_plugin_app();
        spawn(&mut app, spec(None, PartState::Neutral, false));
        app.update();
        let play = Theme::play().color(ColorToken::OnChrome);
        assert_eq!(test_support::text_color_of(&mut app, "SIGNALS"), Some(play));
        *app.world_mut().resource_mut::<Theme>() = Theme::observer();
        app.update();
        assert_eq!(
            test_support::text_color_of(&mut app, "SIGNALS"),
            Some(Theme::observer().color(ColorToken::OnChrome))
        );
    }
}
