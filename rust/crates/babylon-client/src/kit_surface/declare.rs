//! The declaration of a kit tree.

use bevy::prelude::{
    ChildOf, Commands, Component, Entity, ImageNode, Or, Query, Text, With, Without,
};

use crate::decision_surface::{DeclaredSurface, SurfaceId};

/// Put on the root of a kit tree the client spawns: every `Text` and `ImageNode`
/// under it that declares nothing is declared as this surface, in the frame the
/// part appears.
///
/// An entity outside such a tree is never touched, so a hand-built tree still
/// fails the declaration contract when one of its nodes declares nothing.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KitSurface(pub SurfaceId);

/// Which entities still need a declaration: text and images that declare nothing.
type Undeclared = (Or<(With<Text>, With<ImageNode>)>, Without<DeclaredSurface>);

/// Declares each undeclared `Text` and `ImageNode` that has a [`KitSurface`] at or above it.
pub(super) fn declare_kit_trees(
    mut commands: Commands,
    undeclared: Query<Entity, Undeclared>,
    parents: Query<&ChildOf>,
    roots: Query<&KitSurface>,
) {
    for entity in &undeclared {
        let root = std::iter::once(entity)
            .chain(parents.iter_ancestors(entity))
            .find_map(|candidate| roots.get(candidate).ok());
        if let Some(KitSurface(id)) = root {
            commands
                .entity(entity)
                .try_insert(DeclaredSurface::new(*id));
        }
    }
}

#[cfg(test)]
mod tests {
    use babylon_interface::kit::plate::{self, BodyPadding, PlateSpec};
    use babylon_interface::kit::PartState;
    use babylon_interface::theme::{InterfaceFonts, Theme};
    use bevy::prelude::{App, ChildOf, Entity, ImageNode, Text, World};

    use super::KitSurface;
    use crate::decision_surface::{DeclaredSurface, SurfaceId};
    use crate::kit_surface::support;

    fn spawn_titled_plate(app: &mut App, surface: Option<SurfaceId>) -> Entity {
        let slots = {
            let theme = *app.world().resource::<Theme>();
            let fonts = app.world().resource::<InterfaceFonts>().clone();
            let mut commands = app.world_mut().commands();
            plate::plate(
                &mut commands,
                &theme,
                &fonts,
                PlateSpec {
                    title: Some("Plate"),
                    state: PartState::Neutral,
                    body: BodyPadding::Padded,
                    footer: false,
                },
            )
        };
        app.world_mut().flush();
        if let Some(id) = surface {
            app.world_mut()
                .entity_mut(slots.root)
                .insert(KitSurface(id));
        }
        slots.root
    }

    fn visuals_under(world: &mut World, root: Entity) -> Vec<(Entity, Option<SurfaceId>)> {
        let mut query = world.query::<(
            Entity,
            Option<&DeclaredSurface>,
            Option<&Text>,
            Option<&ImageNode>,
        )>();
        let shown: Vec<_> = query
            .iter(world)
            .filter(|(_, _, text, image)| text.is_some() || image.is_some())
            .map(|(entity, declared, _, _)| (entity, declared.map(|d| d.id)))
            .collect();
        shown
            .into_iter()
            .filter(|(entity, _)| is_under(world, *entity, root))
            .collect()
    }

    fn is_under(world: &World, entity: Entity, root: Entity) -> bool {
        let mut cursor = Some(entity);
        while let Some(current) = cursor {
            if current == root {
                return true;
            }
            cursor = world.entity(current).get::<ChildOf>().map(ChildOf::parent);
        }
        false
    }

    #[test]
    fn a_kit_tree_under_a_declared_root_declares_every_text_and_image() {
        let mut app = support::kit_app();
        app.update();
        let root = spawn_titled_plate(&mut app, Some(SurfaceId::TitleLockup));
        app.update();
        let visuals = visuals_under(app.world_mut(), root);
        assert!(
            !visuals.is_empty(),
            "the plate shows its title and frame images"
        );
        assert!(visuals
            .iter()
            .all(|(_, id)| *id == Some(SurfaceId::TitleLockup)));
    }

    #[test]
    fn a_text_outside_a_kit_tree_is_left_undeclared() {
        let mut app = support::kit_app();
        app.update();
        let loose = app.world_mut().spawn(Text::new("loose")).id();
        let plain = spawn_titled_plate(&mut app, None);
        app.update();
        assert!(app.world().entity(loose).get::<DeclaredSurface>().is_none());
        let visuals = visuals_under(app.world_mut(), plain);
        assert_ne!(visuals.len(), 0);
        assert!(visuals.iter().all(|(_, id)| id.is_none()));
    }

    #[test]
    fn a_part_added_later_is_declared_in_the_frame_it_appears() {
        let mut app = support::kit_app();
        app.update();
        let root = spawn_titled_plate(&mut app, Some(SurfaceId::CountyDossier));
        app.update();
        let late = app
            .world_mut()
            .spawn((Text::new("late"), ChildOf(root)))
            .id();
        app.update();
        assert_eq!(
            app.world()
                .entity(late)
                .get::<DeclaredSurface>()
                .map(|d| d.id),
            Some(SurfaceId::CountyDossier)
        );
    }
}
