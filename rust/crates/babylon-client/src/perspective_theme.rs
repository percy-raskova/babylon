//! The view sets the palette: the one writer of the kit's `Theme`.
//!
//! A game shows the palette of its view: the observer palette in the full view and the play
//! palette in the known-only view. Every screen outside a game keeps the play palette.

use babylon_interface::theme::Theme;
use bevy::prelude::{Res, ResMut};

use crate::navigation::{Navigation, Screen};
use crate::observer::{ObserverSession, Perspective};

/// The palette of a screen in a view. `None` is a world with no session, which has no view.
#[must_use]
pub(crate) const fn palette(screen: Screen, view: Option<Perspective>) -> Theme {
    match (screen, view) {
        (Screen::InGame, Some(Perspective::FullObserver)) => Theme::observer(),
        (Screen::InGame, Some(Perspective::PlayerKnowledge) | None)
        | (Screen::Warning | Screen::Intro | Screen::Title, _) => Theme::play(),
    }
}

/// Writes the palette of the screen and the view. It runs before `InterfaceSystems::Follow`,
/// so the interface is painted in the palette in the frame it changes.
pub(crate) fn follow_view(
    position: Navigation,
    session: Option<Res<ObserverSession>>,
    mut theme: ResMut<Theme>,
) {
    let view = session.map(|session| session.perspective);
    let next = palette(position.screen(), view);
    if *theme != next {
        *theme = next;
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use babylon_interface::kit::DialogRoot;
    use babylon_interface::theme::{Theme, ThemedBackground};
    use bevy::prelude::{App, BackgroundColor, Children, Entity, With};
    use bevy::window::{PrimaryWindow, Window};

    use super::palette;
    use crate::kit_surface::support;
    use crate::navigation::support as navigation_support;
    use crate::navigation::{Navigate, NavigationSnapshot, Screen};
    use crate::observer::Perspective;
    use crate::observer_ui::ObserverCommand;
    use crate::pause_menu::PauseMenuPlugin;

    const VIEWS: [Perspective; 2] = [Perspective::FullObserver, Perspective::PlayerKnowledge];

    fn app_in(view: Perspective) -> App {
        let mut app = support::kit_app();
        let mut session = navigation_support::continuable_session();
        session.perspective = view;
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
                assert_eq!(palette(position.screen(), Some(view)), expected);
            }
        }
    }

    #[test]
    fn a_world_with_no_session_keeps_the_play_palette() {
        let mut app = support::kit_app();
        for position in navigation_support::positions() {
            navigation_support::put_at(&mut app, position);
            app.update();
            assert_eq!(*app.world().resource::<Theme>(), Theme::play());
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

    fn sources(directory: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(directory).expect("the source directory reads") {
            let path = entry.expect("the entry reads").path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }

    #[test]
    fn no_other_production_code_writes_the_theme() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&root, &mut files);
        assert!(files.len() > 100, "the walk found the client's sources");
        let forms = [
            "ResMut<Theme>",
            "ResMut<'w, Theme>",
            "resource_mut::<Theme>",
            "insert_resource(Theme",
        ];
        let writers: Vec<PathBuf> = files
            .into_iter()
            .filter(|path| {
                let text = fs::read_to_string(path).expect("the source reads");
                // A file's unit tests follow its production code.
                let production = text.split("#[cfg(test)]").next().unwrap_or_default();
                forms.iter().any(|form| production.contains(form))
            })
            .collect();
        assert_eq!(writers, [root.join("perspective_theme.rs")]);
    }
}
