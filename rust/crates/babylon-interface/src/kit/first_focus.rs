//! The first focus of a page or a dialog.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::input_focus::{AutoFocus, InputFocusVisible};
use bevy::prelude::Component;

/// Marks the one entity of a page or a dialog that holds keyboard focus when it
/// opens, and shows the focus.
///
/// A screen puts it on its menu list's root, or on one key (the primary key of a
/// statement, say): the entity must be able to take keyboard focus, so it
/// carries a `TabIndex` under an ancestor `TabGroup`, as every kit widget that
/// takes focus does. One entity per page and one per dialog: a dialog panics
/// when it holds none, and on a page the last one added takes the focus.
///
/// Bevy's `AutoFocus`, which this component requires, sets `InputFocus` when it
/// is added; this component also makes the focus indicator visible, which Bevy
/// leaves to the navigation solution. Keyboard focus is what a menu list's and
/// a key's own keys answer, so the opening shows it. A dialog restores focus to
/// its `FirstFocus` entity whenever focus leaves the dialog.
#[derive(Clone, Copy, Component, Debug, Default)]
#[require(AutoFocus)]
#[component(on_add = show_first_focus)]
pub struct FirstFocus;

/// Makes the focus indicator visible when a `FirstFocus` is added.
fn show_first_focus(mut world: DeferredWorld, _context: HookContext) {
    world.resource_mut::<InputFocusVisible>().0 = true;
}

#[cfg(test)]
mod tests {
    use bevy::input_focus::tab_navigation::TabGroup;
    use bevy::input_focus::{InputFocus, InputFocusVisible};
    use bevy::prelude::{InheritedVisibility, Outline};

    use super::FirstFocus;
    use crate::kit::menu_list::{self, MenuListSpec, MenuRowSpec};
    use crate::kit::test_support;
    use crate::kit::{key, KeyKind};

    #[test]
    fn a_list_root_spawned_with_first_focus_holds_focus_after_one_update_with_the_ring_visible() {
        let mut app = test_support::kit_plugin_app();
        let page = app.world_mut().spawn(TabGroup::new(0)).id();
        let spec = MenuListSpec::new(vec![MenuRowSpec::new("One"), MenuRowSpec::new("Two")]);
        let slots = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            menu_list::menu_list(commands, theme, fonts, &spec)
        });
        app.world_mut()
            .entity_mut(slots.root)
            .insert((FirstFocus, InheritedVisibility::VISIBLE));
        app.world_mut().entity_mut(page).add_child(slots.root);
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(slots.root));
        assert!(app.world().resource::<InputFocusVisible>().0);
    }

    #[test]
    fn a_key_spawned_with_first_focus_holds_focus_and_wears_its_ring_after_one_update() {
        let mut app = test_support::kit_plugin_app();
        let page = app.world_mut().spawn(TabGroup::new(0)).id();
        let entity = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            key::key(commands, theme, fonts, KeyKind::Primary, "Begin")
        });
        app.world_mut()
            .entity_mut(entity)
            .insert((FirstFocus, InheritedVisibility::VISIBLE));
        app.world_mut().entity_mut(page).add_child(entity);
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(entity));
        assert!(app.world().entity(entity).contains::<Outline>());
    }
}
