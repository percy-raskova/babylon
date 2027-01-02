//! The view sets the palette: the one writer of the kit's `Theme`.
//!
//! A game shows the palette of its view: the observer palette in the full view and the play
//! palette in the known-only view. Every screen outside a game keeps the play palette.

use babylon_interface::theme::{ColorToken, Theme};
use bevy::prelude::{ClearColor, ResMut};

use crate::navigation::{Navigation, Perspective, Screen};

/// The palette of a screen in a view.
#[must_use]
pub(crate) const fn palette(screen: Screen, view: Perspective) -> Theme {
    match (screen, view) {
        (Screen::InGame, Perspective::FullObserver) => Theme::observer(),
        (Screen::InGame, Perspective::PlayerKnowledge)
        | (Screen::Warning | Screen::Intro | Screen::Title, _) => Theme::play(),
    }
}

/// Writes the palette of the screen and the view, and the ground that shows wherever a screen draws nothing. It runs before `InterfaceSystems::Follow`,
/// so the interface is painted in the palette in the frame it changes.
pub(crate) fn follow_view(
    position: Navigation,
    mut theme: ResMut<Theme>,
    ground: Option<ResMut<ClearColor>>,
) {
    let next = palette(position.screen(), position.perspective());
    if *theme != next {
        *theme = next;
    }
    if let Some(mut ground) = ground {
        let field = next.color(ColorToken::Field);
        if ground.0 != field {
            ground.0 = field;
        }
    }
}

#[cfg(test)]
mod tests {
    use babylon_interface::kit::DialogRoot;
    use babylon_interface::theme::{ColorToken, Theme, ThemedBackground};
    use bevy::prelude::{App, BackgroundColor, Children, ClearColor, Entity, With};
    use bevy::window::{PrimaryWindow, Window};

    use super::palette;
    use crate::kit_surface::support;
    use crate::navigation::support as navigation_support;
    use crate::navigation::Perspective;
    use crate::navigation::{Navigate, NavigationSnapshot, Screen};
    use crate::observer_ui::ObserverCommand;
    use crate::pause_menu::PauseMenuPlugin;

    const VIEWS: [Perspective; 2] = [Perspective::FullObserver, Perspective::PlayerKnowledge];

    fn app_in(view: Perspective) -> App {
        let mut app = support::kit_app();
        let mut session = navigation_support::continuable_session();
        session.key_view(view);
        app.insert_resource(session)
            .add_message::<ObserverCommand>()
            .add_plugins(PauseMenuPlugin);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.update();
        app
    }

    #[test]
    fn a_game_shows_the_palette_of_its_view_and_every_other_screen_the_play_palette() {
        for view in VIEWS {
            let mut app = app_in(view);
            for position in navigation_support::positions() {
                navigation_support::put_at(&mut app, position);
                app.update();
                let expected = match (position.screen(), view) {
                    (Screen::InGame, Perspective::FullObserver) => Theme::observer(),
                    _ => Theme::play(),
                };
                assert_eq!(
                    *app.world().resource::<Theme>(),
                    expected,
                    "{view:?} at {position:?}"
                );
                assert_eq!(palette(position.screen(), view), expected);
            }
        }
    }

    #[test]
    fn the_palette_and_the_ground_follow_the_state_with_no_session() {
        let mut app = support::kit_app();
        app.init_resource::<ClearColor>();
        navigation_support::put_at(&mut app, NavigationSnapshot::in_game());
        for (view, expected) in [
            (Perspective::PlayerKnowledge, Theme::play()),
            (Perspective::FullObserver, Theme::observer()),
        ] {
            navigation_support::view(&mut app, view);
            app.update();
            assert_eq!(*app.world().resource::<Theme>(), expected);
            let ground = app.world().resource::<ClearColor>().0;
            assert_eq!(ground, expected.color(ColorToken::Field));
        }
    }

    /// Every themed fill under `root`, with the colour Bevy holds for it.
    fn fills(app: &App, root: Entity) -> Vec<(ThemedBackground, BackgroundColor)> {
        let mut found = Vec::new();
        let mut open = vec![root];
        while let Some(entity) = open.pop() {
            let entity = app.world().entity(entity);
            if let (Some(token), Some(fill)) = (
                entity.get::<ThemedBackground>(),
                entity.get::<BackgroundColor>(),
            ) {
                found.push((*token, *fill));
            }
            if let Some(children) = entity.get::<Children>() {
                open.extend(children.iter());
            }
        }
        found
    }

    #[test]
    fn the_pause_menu_of_a_full_view_game_is_painted_in_the_observer_palette_as_it_opens() {
        let mut app = app_in(Perspective::FullObserver);
        navigation_support::put_at(&mut app, NavigationSnapshot::title_home());
        app.update();
        assert_eq!(*app.world().resource::<Theme>(), Theme::play());
        // Enter the game and open the pause menu in one frame: the dialog is painted in the
        // palette of the game in the frame it opens.
        navigation_support::put_at(&mut app, NavigationSnapshot::in_game());
        app.world_mut().write_message(Navigate::TogglePause);
        app.update();
        assert_eq!(
            navigation_support::position(&app),
            NavigationSnapshot::pause_menu()
        );
        let root = app
            .world_mut()
            .query_filtered::<Entity, With<DialogRoot>>()
            .single(app.world())
            .expect("one pause dialog");
        let fills = fills(&app, root);
        assert!(!fills.is_empty(), "the dialog has themed fills");
        let observer = Theme::observer();
        for (token, fill) in fills {
            assert_eq!(fill.0, observer.color(token.0), "{token:?}");
        }
    }

    #[test]
    fn no_other_production_code_writes_the_theme() {
        let forms = [
            "ResMut<Theme>",
            "ResMut<'w, Theme>",
            "resource_mut::<Theme>",
            "insert_resource(Theme",
        ];
        assert_eq!(
            navigation_support::production_files_with(&forms),
            ["perspective_theme.rs"]
        );
    }
}
