//! Helpers shared by the kit's widget tests.

use bevy::input::keyboard::KeyCode;
use bevy::input::{ButtonInput, InputPlugin};
use bevy::prelude::{
    App, BackgroundColor, BorderColor, BorderRadius, BoxShadow, Children, Color, Commands, Entity,
    Node, Res, ResMut, Resource, Text, TextColor, TextFont, World,
};
use bevy::text::{FontSize, FontSource, FontWeight, LetterSpacing, LineHeight};

use crate::kit::KitPlugin;
use crate::theme::{
    ColorToken, InterfaceFonts, InterfaceThemePlugin, Theme, ThemedBackground, ThemedBorder,
    ThemedShadow, ThemedText, TypeStyle,
};

/// An app with the theme plugin in its headless form.
pub fn kit_app() -> App {
    let mut app = App::new();
    app.add_plugins(InterfaceThemePlugin::headless());
    app
}

/// An app with the theme plugin and the kit plugin, so the kit's Follow systems
/// run.
pub fn kit_plugin_app() -> App {
    let mut app = App::new();
    app.add_plugins((InputPlugin, InterfaceThemePlugin::headless(), KitPlugin));
    app
}

/// Runs `build` with commands, the theme and the fonts, then applies the commands.
pub fn spawn_with<R>(
    app: &mut App,
    build: impl FnOnce(&mut Commands, &Theme, &InterfaceFonts) -> R,
) -> R {
    let theme = *app.world().resource::<Theme>();
    let fonts = app.world().resource::<InterfaceFonts>().clone();
    let result = {
        let mut commands = app.world_mut().commands();
        build(&mut commands, &theme, &fonts)
    };
    app.world_mut().flush();
    result
}

/// How many children an entity has.
pub fn child_count(world: &World, entity: Entity) -> usize {
    world
        .entity(entity)
        .get::<Children>()
        .map_or(0, |children| children.len())
}

/// Asserts that a cut part's node carries no paint of its own: no themed
/// background, border or shadow, a transparent background, a default border colour
/// and no box shadow. Bevy's `Node` requires the two colour components, so their
/// defaults are what "none" means.
pub fn assert_no_paint_of_its_own(world: &World, entity: Entity) {
    let node = world.entity(entity);
    assert!(!node.contains::<ThemedBackground>());
    assert!(!node.contains::<ThemedBorder>());
    assert!(!node.contains::<ThemedShadow>());
    assert_eq!(
        node.get::<BackgroundColor>(),
        Some(&BackgroundColor::default())
    );
    assert_eq!(node.get::<BorderColor>(), Some(&BorderColor::default()));
    assert!(!node.contains::<BoxShadow>());
}

/// Asserts that no spawned node has a rounded corner.
pub fn assert_every_node_square(app: &mut App) {
    let mut query = app.world_mut().query::<&Node>();
    for node in query.iter(app.world()) {
        assert_eq!(node.border_radius, BorderRadius::ZERO);
    }
}

/// The colour of the text node showing `shown`, if there is one.
pub fn text_color_of(app: &mut App, shown: &str) -> Option<Color> {
    let mut query = app.world_mut().query::<(&Text, &TextColor)>();
    query
        .iter(app.world())
        .find(|(text, _)| text.0 == shown)
        .map(|(_, color)| color.0)
}

/// A copy of an entity's layout node.
pub fn node_of(world: &World, entity: Entity) -> Node {
    world
        .entity(entity)
        .get::<Node>()
        .cloned()
        .unwrap_or_default()
}

/// Every descendant of an entity, depth first.
pub fn descendants(world: &World, entity: Entity) -> Vec<Entity> {
    let mut found = Vec::new();
    if let Some(children) = world.entity(entity).get::<Children>() {
        for &child in children {
            found.push(child);
            found.extend(descendants(world, child));
        }
    }
    found
}

/// Asserts that a descendant of `root` shows `shown` in `style` and `token`.
/// The style is checked by font family and weight, size, line height and
/// letter spacing.
pub fn assert_text(world: &World, root: Entity, shown: &str, style: TypeStyle, token: ColorToken) {
    let spec = style.spec();
    let node = descendants(world, root).into_iter().find(|entity| {
        world
            .entity(*entity)
            .get::<Text>()
            .is_some_and(|text| text.0 == shown)
    });
    let Some(node) = node else {
        panic!("no text {shown:?} under the widget");
    };
    let entity = world.entity(node);
    assert_eq!(entity.get::<ThemedText>(), Some(&ThemedText(token)));
    let font = entity.get::<TextFont>();
    assert_eq!(
        font.map(|font| font.font_size),
        Some(FontSize::Px(spec.size))
    );
    let fonts = world.resource::<InterfaceFonts>();
    assert_eq!(
        font.map(|font| font.font.clone()),
        Some(FontSource::Handle(fonts.handle(spec.family)))
    );
    assert_eq!(font.map(|font| font.weight), Some(FontWeight(spec.weight)));
    assert_eq!(
        entity.get::<LineHeight>(),
        Some(&LineHeight::Px(spec.line_height))
    );
    assert_eq!(
        entity.get::<LetterSpacing>(),
        Some(&LetterSpacing::Px(spec.letter_spacing))
    );
}

/// The key codes `ButtonInput` reported as just pressed in the last `Update`.
#[derive(Resource, Default)]
pub struct JustPressedInUpdate(pub Vec<KeyCode>);

/// An `Update` system that records what a reader of `ButtonInput` sees: add it,
/// and `JustPressedInUpdate`, to a test app.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub fn record_just_pressed(keys: Res<ButtonInput<KeyCode>>, mut seen: ResMut<JustPressedInUpdate>) {
    seen.0 = keys.get_just_pressed().copied().collect();
}
