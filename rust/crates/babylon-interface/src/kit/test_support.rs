//! Helpers shared by the kit's widget tests.

use bevy::prelude::{
    App, BorderRadius, Children, Color, Commands, Entity, Node, Text, TextColor, World,
};

use bevy::prelude::TextFont;
use bevy::text::{FontSize, FontSource, FontWeight, LetterSpacing, LineHeight};

use crate::theme::{
    ColorToken, InterfaceFonts, InterfaceThemePlugin, Theme, ThemedText, TypeStyle,
};

/// An app with the theme plugin in its headless form.
pub fn kit_app() -> App {
    let mut app = App::new();
    app.add_plugins(InterfaceThemePlugin::headless());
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
