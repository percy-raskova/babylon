//! The Classes workspace: the class hypergraph of Wayne County (ADR342).
//!
//! This module holds the entry to the workspace and the root of its scene. The scene is not
//! built yet: the root is empty, and nothing is drawn under it.

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;

use crate::class_graph;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::{Navigate, Navigation, NavigationSet, Perspective, Reach, Workspace};
use crate::observer_focus::ObserverKeyboardClaim;
use crate::observer_io::ObserverSet;
use crate::observer_map3d::CLASSES_LAYER;
use crate::observer_ui::ObserverFeedback;

/// The key that opens the workspace from the live world.
pub(crate) const ENTRY_KEY: KeyCode = KeyCode::KeyG;

/// What the known-only view says in place of the class values (rule UI-09).
pub(crate) const KNOWN_ONLY_REFUSAL: &str =
    "KNOWN ONLY · The class hypergraph is a full-view reading. Switch the view to read its values.";

/// What the player asks of the Classes workspace.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassesCommand {
    /// Enter the workspace.
    Open,
}

/// The root of the scene of the class hypergraph. It stays spawned and hides by state.
#[derive(Component)]
pub(crate) struct ClassesScene;

/// Registers the entry to the Classes workspace and the root of its scene.
pub struct ClassesPlugin;

impl Plugin for ClassesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ObserverFeedback>()
            .add_message::<ClassesCommand>()
            .add_systems(Startup, setup)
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
    }
}

fn setup(mut commands: Commands) {
    commands.spawn((
        ClassesScene,
        DeclaredSurface::new(SurfaceId::ClassHypergraph),
        Transform::default(),
        Visibility::Hidden,
        RenderLayers::layer(CLASSES_LAYER),
    ));
}

fn inputs(
    keys: Res<ButtonInput<KeyCode>>,
    position: Navigation,
    claim: Option<Res<ObserverKeyboardClaim>>,
    mut commands: MessageWriter<ClassesCommand>,
) {
    if position.world_takes_input()
        && !claim.is_some_and(|claim| claim.blocks_world_shortcuts())
        && keys.just_pressed(ENTRY_KEY)
    {
        commands.write(ClassesCommand::Open);
    }
}

fn navigate(
    mut commands: MessageReader<ClassesCommand>,
    position: Navigation,
    time: Res<Time>,
    mut feedback: ResMut<ObserverFeedback>,
    mut intents: MessageWriter<Navigate>,
) {
    // The reducer applies an intent after this system, so the commands of one frame follow
    // the place in this value, and the last one is asked for once.
    let mut reach = Reach::from(&position);
    for command in commands.read() {
        if !position.world_takes_input() {
            continue;
        }
        match command {
            ClassesCommand::Open => {
                reach.enter(Workspace::Classes);
                intents.write(Navigate::ClosePopover);
                if position.perspective() == Perspective::PlayerKnowledge {
                    feedback.reject(KNOWN_ONLY_REFUSAL, time.elapsed_secs_f64());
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

#[cfg(test)]
mod tests {
    use bevy::camera::visibility::RenderLayers;
    use bevy::prelude::*;

    use super::{ClassesCommand, ClassesPlugin, ClassesScene, ENTRY_KEY, KNOWN_ONLY_REFUSAL};
    use crate::decision_surface::{DeclaredSurface, SurfaceId};
    use crate::navigation::{
        support, ClassesRail, NavigationPlugin, NavigationSnapshot as At, Perspective, Place,
        PopoverKind,
    };
    use crate::observer_io::ObserverSet;
    use crate::observer_map3d::CLASSES_LAYER;
    use crate::observer_ui::ObserverFeedback;

    /// The state tree and this plugin, before the first frame: `Startup` spawns the root.
    fn app_at(position: At) -> App {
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
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<Time>()
        .add_plugins((NavigationPlugin, ClassesPlugin));
        app.update();
        support::put_at(&mut app, position);
        app
    }

    fn open(app: &mut App) -> At {
        app.world_mut()
            .resource_mut::<Messages<ClassesCommand>>()
            .write(ClassesCommand::Open);
        app.update();
        support::position(app)
    }

    #[test]
    fn the_command_enters_the_workspace_from_each_place_with_one_show() {
        for place in support::places() {
            let mut app = app_at(At::in_game_at(place));
            // In the workspace already, its rail stays.
            let expected = match place {
                Place::Classes(_) => place,
                _ => Place::CLASSES,
            };
            assert_eq!(open(&mut app), At::in_game_at(expected), "from {place:?}");
            assert_eq!(support::refusals(&app), 0, "from {place:?}");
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
            assert_eq!(support::refusals(&app), 0, "at {position:?}");
        }
    }

    #[test]
    fn the_entry_key_sends_the_command_only_while_the_world_takes_input() {
        let mut app = app_at(At::in_game());
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(ENTRY_KEY);
        app.update();
        assert_eq!(support::position(&app), At::in_game_at(Place::CLASSES));

        let mut paused = app_at(At::pause_menu());
        paused
            .world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(ENTRY_KEY);
        paused.update();
        assert_eq!(support::position(&paused), At::pause_menu());
    }

    #[test]
    fn the_known_only_view_reaches_the_workspace_and_names_what_it_does_not_show() {
        let mut app = app_at(At::in_game());
        support::view(&mut app, Perspective::PlayerKnowledge);
        assert_eq!(open(&mut app), At::in_game_at(Place::CLASSES));
        assert_eq!(
            app.world().resource::<ObserverFeedback>().message,
            Some(KNOWN_ONLY_REFUSAL)
        );

        let mut full = app_at(At::in_game());
        assert_eq!(support::perspective(&full), Perspective::FullObserver);
        open(&mut full);
        assert_eq!(full.world().resource::<ObserverFeedback>().message, None);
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
            support::show(&mut app, place);
            app.update();
            assert_eq!(
                app.world().get::<Visibility>(root),
                Some(&expected),
                "at {place:?}"
            );
        }
    }
}
