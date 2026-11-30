//! Helpers shared by the kit's widget tests.

use bevy::prelude::{
    App, BorderRadius, Children, Color, Commands, Entity, Node, Text, TextColor, World,
};

use crate::theme::{InterfaceFonts, InterfaceThemePlugin, Theme};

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
