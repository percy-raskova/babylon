//! The entry to the Classes workspace and the root of its scene.

use bevy::prelude::*;

use super::{day_sheet, drawn, labels, mapping, scene, tooltip, web, wells};
use crate::class_graph;
use crate::class_graph::read;
use crate::class_graph::read::WAYNE_FIPS;
use crate::class_layout::HypergraphLayoutPlugin;
use crate::navigation::{
    ClassesPlate, MapRail, Navigate, Navigation, NavigationSet, Place, Reach, Workspace,
};
use crate::observer_focus::ObserverKeyboardClaim;
use crate::observer_io::ObserverSet;
use crate::observer_ui::ObserverCommand;
use crate::selection::Selection;
use crate::wiki::nav::{WikiPageRequested, WikiPageTarget};
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::observer_reader::ClassRelation;
use babylon_persistence::ArchivePageRef;

/// The key that opens the workspace from the live world.
const ENTRY_KEY: KeyCode = KeyCode::KeyG;

/// The words of the shell's button that opens the workspace ([`ObserverCommand::Classes`]).
/// They name [`ENTRY_KEY`], so the button is also the hint for the key.
pub(crate) const OPEN_LABEL: &str = "Classes [G]";

/// What the player asks of the Classes workspace.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassesCommand {
    /// Enter the workspace.
    Open,
    /// Turn its plate to the next side: the county's body, where its people stand, or what ties it to
    /// other places.
    Turn,
    /// Enter the workspace on this side of its plate, or turn the plate to it.
    Show(ClassesPlate),
    /// Show what ties this county to other places.
    Web(CountyGeoid),
    /// Open the wiki page of this class of the county the workspace shows (ADR354).
    OpenPage(ClassRelation),
}

/// The root of the scene of the class hypergraph. It stays spawned and hides by state.
#[derive(Component)]
pub(crate) struct ClassesScene;

/// Registers the entry to the Classes workspace, its read, its layout and its scene.
///
/// The plugin adds [`HypergraphLayoutPlugin`], and with it Rapier's plugin, which an
/// application can hold once. The application must have Bevy's `TransformPlugin`, the mesh
/// and material assets, and the kit (`KitClientPlugin`).
pub struct ClassesPlugin;

impl Plugin for ClassesPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ClassesCommand>()
            .add_message::<ObserverCommand>()
            .add_message::<WikiPageRequested>()
            .add_plugins(HypergraphLayoutPlugin)
            .add_systems(Update, inputs.in_set(ObserverSet::Input))
            .add_systems(
                Update,
                // `navigate` sends intents, so it runs before the reducer's last point.
                navigate
                    .after(ObserverSet::Install)
                    .before(NavigationSet::AfterInstall),
            )
            .add_systems(Update, show_scene.in_set(ObserverSet::Paint));
        class_graph::read::install(app);
        scene::install(app);
        drawn::install(app);
        labels::install(app);
        tooltip::install(app);
        wells::install(app);
        web::install(app);
        day_sheet::install(app);
    }
}

/// The wiki page of one class of Wayne County, the county the workspace shows.
pub(crate) fn class_page(relation: ClassRelation) -> Option<WikiPageTarget> {
    let county = std::str::from_utf8(&WAYNE_FIPS).ok()?;
    let subject = ArchivePageRef::class(county, relation).ok()?;
    Some(WikiPageTarget::of(
        subject,
        Some(format!("{} of Wayne County", mapping::class_name(relation))),
    ))
}

fn inputs(
    keys: Res<ButtonInput<KeyCode>>,
    position: Navigation,
    claim: Option<Res<ObserverKeyboardClaim>>,
    mut commands: MessageWriter<ClassesCommand>,
) {
    if position.world_takes_input()
        // A focused button keeps Enter and Space alone, so a click on one takes no key away.
        && !claim.is_some_and(|claim| claim.claimed(ENTRY_KEY))
        && keys.just_pressed(ENTRY_KEY)
    {
        // In the workspace the same key turns the plate over.
        commands.write(if position.workspace() == Some(Workspace::Classes) {
            ClassesCommand::Turn
        } else {
            ClassesCommand::Open
        });
    }
}

pub(super) fn navigate(
    mut commands: MessageReader<ClassesCommand>,
    mut shell: MessageReader<ObserverCommand>,
    position: Navigation,
    mut intents: MessageWriter<Navigate>,
    mut pages: MessageWriter<WikiPageRequested>,
    mut selected: ResMut<Selection>,
) {
    // The reducer applies an intent after this system, so the commands of one frame follow
    // the place in this value, and the last one is asked for once. The shell's button sends
    // `ObserverCommand::Classes` through the shell's own handlers; it asks what `Open` asks.
    let mut reach = Reach::from(&position);
    let county = selected.county();
    let pressed: Vec<ClassesCommand> = shell
        .read()
        .filter_map(|command| match command {
            ObserverCommand::Classes => Some(ClassesCommand::Open),
            ObserverCommand::CountyWeb => county.map(ClassesCommand::Web),
            _ => None,
        })
        .collect();
    for command in commands.read().copied().chain(pressed) {
        if !position.world_takes_input() {
            continue;
        }
        match command {
            ClassesCommand::Open => {
                reach.enter(Workspace::Classes);
                intents.write(Navigate::ClosePopover);
            }
            ClassesCommand::Turn => {
                intents.write(Navigate::TurnPlate);
            }
            ClassesCommand::Show(side) => {
                intents.write(Navigate::ClosePopover);
                intents.write(Navigate::ShowPlate(side));
            }
            ClassesCommand::Web(county) => {
                selected.stand_in(Some(county));
                intents.write(Navigate::ClosePopover);
                intents.write(Navigate::ShowPlate(ClassesPlate::Ties));
            }
            // The wiki page is a panel of the map's dossier rail, so the reducer is asked
            // for that place and the page for the class. The dossier behind the panel is the
            // county's own, where the map holds the county.
            ClassesCommand::OpenPage(relation) => {
                if let Some(target) = class_page(relation) {
                    selected.stand_in(Some(read::wayne()));
                    pages.write(WikiPageRequested { target });
                    reach.show(Place::Map(MapRail::Dossier));
                }
            }
        }
    }
    reach.ask(&mut intents);
}

fn show_scene(position: Navigation, mut scenes: Query<&mut Visibility, With<ClassesScene>>) {
    let next = if position.workspace() == Some(Workspace::Classes) {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut shown in &mut scenes {
        shown.set_if_neq(next);
    }
}

/// Test support: the least application that holds the workspace.
#[cfg(test)]
pub(crate) mod support {
    use bevy::input::gamepad::GamepadButtonChangedEvent;
    use bevy::input::keyboard::KeyboardInput;
    use bevy::input::mouse::MouseWheel;
    use bevy::prelude::*;

    use super::ClassesPlugin;
    use crate::kit_surface::KitClientPlugin;
    use crate::navigation::{ClassesPlate, NavigationPlugin};
    use crate::observer_io::ObserverSet;

    /// The state tree, the kit and the Classes plugin on a headless base, before the first
    /// frame. The base holds the input messages the kit's focus reads, and no input plugin:
    /// nothing clears the keys, so a test presses a key for one frame itself.
    pub(crate) fn app() -> App {
        let mut app = App::new();
        app.configure_sets(
            Update,
            (
                ObserverSet::Input,
                ObserverSet::Receive,
                ObserverSet::Install,
                ObserverSet::Paint,
            )
                .chain(),
        )
        .add_plugins((MinimalPlugins, TransformPlugin))
        .init_resource::<ButtonInput<KeyCode>>()
        .add_message::<KeyboardInput>()
        .add_message::<GamepadButtonChangedEvent>()
        .add_message::<MouseWheel>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_plugins((NavigationPlugin, KitClientPlugin::headless(), ClassesPlugin));
        app
    }

    /// Turns the open plate from the topology to the county's body.
    pub(crate) fn turn_to_the_body(app: &mut App) {
        app.world_mut()
            .resource_mut::<NextState<ClassesPlate>>()
            .set(ClassesPlate::Economy);
        app.update();
    }
}

#[cfg(test)]
mod tests {
    use bevy::camera::visibility::RenderLayers;
    use bevy::prelude::*;

    use super::{support, ClassesCommand, ClassesScene, ENTRY_KEY, OPEN_LABEL};
    use crate::decision_surface::{DeclaredSurface, SurfaceId};
    use crate::navigation::{
        support as navigation, ClassesRail, NavigationSnapshot as At, Perspective, Place,
        PopoverKind,
    };
    use crate::observer_focus::ObserverKeyboardClaim;
    use crate::observer_map3d::CLASSES_LAYER;
    use crate::observer_ui::{ObserverCommand, ObserverFeedback};

    fn app_at(position: At) -> App {
        let mut app = support::app();
        app.update();
        navigation::put_at(&mut app, position);
        app
    }

    fn open(app: &mut App) -> At {
        app.world_mut()
            .resource_mut::<Messages<ClassesCommand>>()
            .write(ClassesCommand::Open);
        app.update();
        navigation::position(app)
    }

    #[test]
    fn the_command_enters_the_workspace_from_each_place_with_one_show() {
        for place in navigation::places() {
            let mut app = app_at(At::in_game_at(place));
            // In the workspace already, its rail stays.
            let expected = match place {
                Place::Classes(_) => place,
                _ => Place::CLASSES,
            };
            assert_eq!(open(&mut app), At::in_game_at(expected), "from {place:?}");
            assert_eq!(navigation::refusals(&app), 0, "from {place:?}");
        }
    }

    #[test]
    fn the_command_closes_the_popover_over_the_world() {
        let mut app = app_at(At::in_game_with_popover(PopoverKind::LensPicker));
        assert_eq!(open(&mut app), At::in_game_at(Place::CLASSES));
    }

    #[test]
    fn the_command_does_nothing_where_the_world_takes_no_input() {
        for position in [
            At::pause_menu(),
            At::game_settings(),
            At::interface_tour(),
            At::title_home(),
        ] {
            let mut app = app_at(position);
            assert_eq!(open(&mut app), position);
            assert_eq!(navigation::refusals(&app), 0, "at {position:?}");
        }
    }

    #[test]
    fn the_entry_key_sends_the_command_only_while_the_world_takes_input() {
        let mut app = app_at(At::in_game());
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(ENTRY_KEY);
        app.update();
        assert_eq!(navigation::position(&app), At::in_game_at(Place::CLASSES));

        let mut paused = app_at(At::pause_menu());
        paused
            .world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(ENTRY_KEY);
        paused.update();
        assert_eq!(navigation::position(&paused), At::pause_menu());
    }

    #[test]
    fn the_entry_key_answers_while_a_button_holds_the_focus_and_not_while_a_note_does() {
        for (note, expected) in [(false, Place::CLASSES), (true, Place::MAP)] {
            let mut app = app_at(At::in_game());
            let mut claim = ObserverKeyboardClaim::focused();
            if note {
                claim.claim(ENTRY_KEY);
            }
            app.insert_resource(claim);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(ENTRY_KEY);
            app.update();
            assert_eq!(navigation::position(&app), At::in_game_at(expected));
        }
    }

    #[test]
    fn the_shell_button_names_the_entry_key() {
        assert_eq!(ENTRY_KEY, KeyCode::KeyG);
        assert_eq!(OPEN_LABEL, "Classes [G]");
    }

    #[test]
    fn the_shell_button_enters_the_workspace_only_while_the_world_takes_input() {
        let press = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .write(ObserverCommand::Classes);
            app.update();
            navigation::position(app)
        };
        let mut app = app_at(At::in_game_with_popover(PopoverKind::LensPicker));
        assert_eq!(press(&mut app), At::in_game_at(Place::CLASSES));
        assert_eq!(navigation::refusals(&app), 0);

        for position in [At::pause_menu(), At::interface_tour(), At::title_home()] {
            let mut app = app_at(position);
            assert_eq!(press(&mut app), position);
        }
    }

    #[test]
    fn the_known_only_view_enters_the_workspace_and_refuses_nothing() {
        let mut app = app_at(At::in_game());
        app.init_resource::<ObserverFeedback>();
        navigation::view(&mut app, Perspective::PlayerKnowledge);
        assert_eq!(open(&mut app), At::in_game_at(Place::CLASSES));
        assert_eq!(navigation::perspective(&app), Perspective::PlayerKnowledge);
        assert_eq!(app.world().resource::<ObserverFeedback>().message, None);
        assert_eq!(navigation::refusals(&app), 0);
    }

    #[test]
    fn the_scene_root_declares_its_surface_and_shows_only_in_the_workspace() {
        let mut app = app_at(At::in_game());
        app.update();
        let world = app.world_mut();
        let mut roots = world.query_filtered::<(
            Entity,
            &DeclaredSurface,
            &RenderLayers,
            &Visibility,
        ), With<ClassesScene>>();
        let (root, declared, layers, shown) = roots.single(world).expect("one scene root");
        assert_eq!(declared.id, SurfaceId::ClassHypergraph);
        assert_eq!(*layers, RenderLayers::layer(CLASSES_LAYER));
        assert_eq!(*shown, Visibility::Hidden);

        for (place, expected) in [
            (Place::CLASSES, Visibility::Inherited),
            (Place::Classes(ClassesRail::History), Visibility::Inherited),
            (Place::MAP, Visibility::Hidden),
        ] {
            navigation::show(&mut app, place);
            app.update();
            assert_eq!(
                app.world().get::<Visibility>(root),
                Some(&expected),
                "at {place:?}"
            );
        }
    }
}
