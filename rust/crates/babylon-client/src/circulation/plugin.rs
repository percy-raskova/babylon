//! The entry to the money and the work: its key, its button, and what a press on the map opens.

use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_kernel::geography::CountyGeoid;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use super::names::{self, Pressable};
use super::picture::Opens;
use super::read::{self, Current};
use super::scene::{self, Near};
use crate::navigation::{Navigate, Navigation, NavigationSet, Reach, Workspace};
use crate::observer_focus::ObserverKeyboardClaim;
use crate::observer_io::ObserverSet;
use crate::observer_ui::ObserverCommand;
use crate::selection::Selection;

/// The key that opens the workspace, and in it turns from the country to a place and back.
const ENTRY_KEY: KeyCode = KeyCode::KeyY;
/// The words of the shell's button that opens the workspace ([`ObserverCommand::Circulation`]).
pub(crate) const OPEN_LABEL: &str = "Money [Y]";
/// The words of the keys that turn between the country and a place.
pub(super) const BACK_LABEL: &str = "Whole country [Y]";
pub(super) const HOME_LABEL: &str = "Closer [Y]";

/// What the player asks of the workspace.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CirculationCommand {
    Open,
    /// From the country to the place where the player stands, and back.
    Turn,
    /// Stand in this county, and open the place that keeps its books.
    Show(CountyGeoid),
    /// Pick this region abroad, on the maps of the whole country.
    ShowAbroad(ForeignCounterpart),
}

impl From<Opens> for CirculationCommand {
    fn from(opens: Opens) -> Self {
        match opens {
            Opens::Place(county) => Self::Show(county),
            Opens::Region(region) => Self::ShowAbroad(region),
        }
    }
}

/// Registers the money and the work of the country.
pub struct CirculationPlugin;

impl Plugin for CirculationPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<CirculationCommand>()
            .add_message::<ObserverCommand>()
            .add_systems(Update, inputs.in_set(ObserverSet::Input))
            .add_systems(
                Update,
                // `obey` sends intents, so it runs before the reducer's last point.
                scene::pressed
                    .pipe(obey)
                    .after(ObserverSet::Install)
                    .before(NavigationSet::AfterInstall),
            );
        read::install(app);
        scene::install(app);
        names::install(app);
    }
}

fn inputs(
    position: Navigation,
    keys: Res<ButtonInput<KeyCode>>,
    claim: Option<Res<ObserverKeyboardClaim>>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    pressable: Res<Pressable>,
    mut commands: MessageWriter<CirculationCommand>,
) {
    if !position.world_takes_input() {
        return;
    }
    let inside = position.workspace() == Some(Workspace::Circulation);
    if !claim.is_some_and(|claim| claim.claimed(ENTRY_KEY)) && keys.just_pressed(ENTRY_KEY) {
        commands.write(if inside {
            CirculationCommand::Turn
        } else {
            CirculationCommand::Open
        });
    }
    if inside && mouse.just_pressed(MouseButton::Left) {
        let pointer = windows.single().ok().and_then(Window::cursor_position);
        if let Some(opens) = pointer.and_then(|pointer| pressable.at(pointer)) {
            commands.write(opens.into());
        }
    }
}

fn obey(
    In(spot): In<Option<Opens>>,
    (mut commands, mut shell): (
        MessageReader<CirculationCommand>,
        MessageReader<ObserverCommand>,
    ),
    position: Navigation,
    current: Res<Current>,
    (mut near, mut selected): (ResMut<Near>, ResMut<Selection>),
    mut intents: MessageWriter<Navigate>,
) {
    let mut reach = Reach::from(&position);
    let opened = shell
        .read()
        .filter(|command| matches!(command, ObserverCommand::Circulation))
        .map(|_| CirculationCommand::Open)
        .collect::<Vec<_>>();
    let pressed = spot.map(CirculationCommand::from);
    for command in commands.read().copied().chain(opened).chain(pressed) {
        if !position.world_takes_input() {
            continue;
        }
        match command {
            CirculationCommand::Open => {
                reach.enter(Workspace::Circulation);
                intents.write(Navigate::ClosePopover);
            }
            CirculationCommand::Turn => {
                if current.reading().is_none() {
                    continue;
                }
                // Nothing of a region abroad stands closer, so the maps leave it for the place of the player.
                if selected.region().is_some() {
                    selected.let_go();
                    near.set_if_neq(Near(true));
                } else {
                    near.0 = !near.0;
                }
            }
            CirculationCommand::ShowAbroad(region) => {
                if selected.region() != Some(region) {
                    selected.pick_region(region);
                }
                near.set_if_neq(Near(false));
            }
            CirculationCommand::Show(county) => {
                let kept = current
                    .reading()
                    .and_then(|reading| reading.books.place_of(county));
                if kept.is_some() {
                    selected.stand_in(Some(county));
                    near.set_if_neq(Near(true));
                }
            }
        }
    }
    reach.ask(&mut intents);
}

#[cfg(test)]
mod tests {
    use bevy::ui_widgets::Button;

    use super::super::reading::support as reading;
    use super::super::scene::View;
    use super::*;
    use crate::classes::support as base;
    use crate::navigation::{support as navigation, NavigationSnapshot as At, Place};
    use crate::observer_ui::ObserverViewport;

    fn app_at(position: At) -> App {
        let mut app = base::app();
        app.init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ObserverViewport>()
            .add_plugins(CirculationPlugin);
        app.update();
        navigation::put_at(&mut app, position);
        app
    }

    fn tell(app: &mut App, command: CirculationCommand) {
        app.world_mut().write_message(command);
        app.update();
    }

    fn view(app: &App) -> View {
        let world = app.world();
        View::of(
            *world.resource::<Near>(),
            world.resource::<Selection>(),
            world.resource::<Current>(),
        )
    }

    #[test]
    fn the_key_and_the_button_open_the_workspace_from_each_place() {
        assert!(OPEN_LABEL.ends_with("[Y]"));
        for place in navigation::places() {
            let expected = match place {
                Place::Circulation(_) => place,
                _ => Place::CIRCULATION,
            };
            let mut app = app_at(At::in_game_at(place));
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(ENTRY_KEY);
            app.update();
            assert_eq!(navigation::position(&app), At::in_game_at(expected));
            let mut app = app_at(At::in_game_at(place));
            app.world_mut().write_message(ObserverCommand::Circulation);
            app.update();
            assert_eq!(navigation::position(&app), At::in_game_at(expected));
        }
        let mut paused = app_at(At::pause_menu());
        tell(&mut paused, CirculationCommand::Open);
        assert_eq!(navigation::position(&paused), At::pause_menu());
    }

    #[test]
    fn a_place_opens_as_the_one_that_keeps_its_books_and_the_key_leads_back() {
        let mut app = app_at(At::in_game_at(Place::CIRCULATION));
        // The maps take in what the turn's money has, which is nothing here; then a reading comes.
        app.update();
        app.insert_resource(Current::of(Ok(reading::reading())));
        // Oakland keeps its books in Wayne's place in this reading.
        tell(&mut app, CirculationCommand::Show(reading::county("26125")));
        assert_eq!(view(&app), View::Place(reading::county("26163")));
        tell(&mut app, CirculationCommand::Turn);
        assert_eq!(view(&app), View::Country);
        tell(&mut app, CirculationCommand::Show(reading::county("17031")));
        tell(&mut app, CirculationCommand::Turn);
        tell(&mut app, CirculationCommand::Turn);
        assert_eq!(view(&app), View::Place(reading::county("17031")));
    }

    #[test]
    fn a_region_abroad_is_picked_on_the_whole_country_and_the_key_leaves_it() {
        let canada = ForeignCounterpart::Canada;
        let mut app = app_at(At::in_game_at(Place::CIRCULATION));
        app.update();
        app.insert_resource(Current::of(Ok(reading::reading())));
        tell(&mut app, CirculationCommand::Show(reading::county("17031")));
        tell(&mut app, Opens::Region(canada).into());
        let picked = |app: &App| app.world().resource::<Selection>().region();
        assert_eq!((view(&app), picked(&app)), (View::Country, Some(canada)));
        tell(&mut app, CirculationCommand::Turn);
        assert_eq!(picked(&app), None);
        assert_eq!(view(&app), View::Place(reading::county("26163")));
    }

    #[test]
    fn with_nothing_read_no_place_opens() {
        let mut app = app_at(At::in_game_at(Place::CIRCULATION));
        tell(&mut app, CirculationCommand::Turn);
        tell(&mut app, CirculationCommand::Show(reading::county("26163")));
        assert_eq!(view(&app), View::Country);
    }

    /// The kit and the focus queue changes to the buttons they saw this frame, so a button that
    /// left in the same frame ended the program.
    #[test]
    fn the_buttons_stay_the_same_ones_while_what_shows_changes() {
        fn buttons(app: &mut App) -> Vec<Entity> {
            let mut all = app.world_mut().query_filtered::<Entity, With<Button>>();
            let mut found: Vec<Entity> = all.iter(app.world()).collect();
            found.sort();
            found
        }
        let mut app = app_at(At::in_game_at(Place::CIRCULATION));
        app.update();
        app.insert_resource(Current::of(Ok(reading::reading())));
        app.update();
        let first = buttons(&mut app);
        assert!(first.len() >= 2, "the two keys stand in the corner");
        for _ in 0..3 {
            tell(&mut app, CirculationCommand::Turn);
            assert_eq!(buttons(&mut app), first);
        }
    }
}
