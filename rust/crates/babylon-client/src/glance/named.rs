//! A name on a page that picks what it names (ADR570, UI-08).
//!
//! A page keeps no choice of its own, and its names lead nowhere of their own: a press picks the thing, and the bar
//! at the foot says what every screen has of it and goes there.

use babylon_interface::kit::{link, LinkChosen};
use babylon_interface::theme::ColorToken;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::FinalDemandPrincipalId;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use crate::dossier;
use crate::observer_focus::{ObserverFocusTarget, ObserverKeyboardActivate};
use crate::selection::{Selection, Thing};

/// What a name on a page stands for.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Names {
    thing: Thing,
    at: CountyGeoid,
    /// The other end of the tie that the name opens, where it is one.
    tied_to: Option<FinalDemandPrincipalId>,
}

impl Names {
    /// A workplace of the county `at`.
    pub(crate) fn workplace(site: [u8; 32], at: CountyGeoid) -> Self {
        Self::of(Thing::Site(dossier::hex_bytes(site)), at)
    }

    /// `thing`, which is in the county `at`.
    pub(crate) const fn of(thing: Thing, at: CountyGeoid) -> Self {
        Self {
            thing,
            at,
            tied_to: None,
        }
    }

    /// The tie between two groups of the county `at`, seen from the first.
    pub(crate) const fn tie([one, other]: [FinalDemandPrincipalId; 2], at: CountyGeoid) -> Self {
        Self {
            thing: Thing::Group(one),
            at,
            tied_to: Some(other),
        }
    }

    pub(crate) fn is_picked(&self, selection: &Selection) -> bool {
        let tied_to = selection.tied().map(|[_, other]| other);
        selection.thing() == Some(&self.thing)
            && self.tied_to.is_none_or(|end| tied_to == Some(end))
    }

    /// Picks what the name stands for.
    pub(crate) fn pick(&self, selection: &mut Selection) {
        selection.pick(self.thing.clone(), Some(self.at));
        if let Some(end) = self.tied_to {
            selection.follow(end);
        } else if selection.tied().is_some() {
            // The name of a group leads back from its tie to the group.
            selection.unfollow();
        }
    }
}

/// Makes a text node on printed paper a name that picks what it `names`.
pub(crate) fn on_paper(names: Names) -> impl Bundle {
    let mut reached = ObserverFocusTarget::action(None);
    // A pick changes nothing in the game, so the name can be pressed whenever it is seen.
    reached.available = true;
    (
        names,
        link::link(ColorToken::Print, ColorToken::PrintRed),
        reached,
    )
}

/// Picks what the pressed name stands for.
pub(super) fn pick(event: On<Activate>, names: Query<&Names>, mut selection: ResMut<Selection>) {
    if let Ok(name) = names.get(event.entity) {
        name.pick(&mut selection);
    }
}

/// Enter and Space on a name are a press.
pub(super) fn press_by_key(
    event: On<ObserverKeyboardActivate>,
    names: Query<(), With<Names>>,
    mut commands: Commands,
) {
    let entity = event.entity;
    if names.contains(entity) {
        commands.trigger(Activate { entity });
    }
}

/// Keeps the names of what is picked lit. A page may lay itself anew at a pick, so a name can be gone by the time that
/// its light comes.
pub(super) fn light(
    selection: Res<Selection>,
    names: Query<(Entity, &Names, Has<LinkChosen>)>,
    mut commands: Commands,
) {
    for (entity, name, lit) in &names {
        let picked = name.is_picked(&selection);
        if picked && !lit {
            commands.entity(entity).try_insert(LinkChosen);
        } else if !picked && lit {
            commands.entity(entity).try_remove::<LinkChosen>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::support as counties;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Selection>()
            .add_observer(pick)
            .add_observer(press_by_key)
            .add_systems(Update, light);
        app
    }

    #[test]
    fn a_press_on_a_name_picks_what_it_names_and_lights_every_name_of_it() {
        let mut app = app();
        let mut spawn = |site| {
            let names = Names::workplace([site; 32], counties::macomb());
            app.world_mut()
                .spawn((Text::new("A mill"), on_paper(names)))
                .id()
        };
        let [mill, again, bakery] = [7, 7, 8].map(&mut spawn);
        app.update();
        let lit = |app: &App| {
            [mill, again, bakery].map(|name| app.world().entity(name).contains::<LinkChosen>())
        };
        assert_eq!(lit(&app), [false; 3]);
        app.world_mut().trigger(Activate { entity: mill });
        app.update();
        let selection = app.world().resource::<Selection>();
        assert_eq!(selection.site(), Some("07".repeat(32).as_str()));
        assert!(selection.is_in(counties::macomb()));
        assert_eq!(lit(&app), [true, true, false]);
        app.world_mut().trigger(ObserverKeyboardActivate {
            entity: bakery,
            context: None,
        });
        app.update();
        assert_eq!(lit(&app), [false, false, true]);
    }

    /// The sheet of the day lays its rows anew at a pick, in the frame in which the names light.
    #[test]
    fn a_page_that_lays_itself_anew_at_a_pick_takes_its_names_along() {
        fn lay_anew(
            selection: Res<Selection>,
            names: Query<Entity, With<Names>>,
            mut commands: Commands,
        ) {
            if selection.site().is_some() {
                names
                    .iter()
                    .for_each(|name| commands.entity(name).despawn());
            }
        }
        let mut app = App::new();
        app.init_resource::<Selection>().add_observer(pick);
        app.add_systems(Update, (lay_anew, light).chain_ignore_deferred());
        let names = Names::workplace([7; 32], counties::macomb());
        let mill = app
            .world_mut()
            .spawn((Text::new("A mill"), on_paper(names)))
            .id();
        app.update();
        app.world_mut().trigger(Activate { entity: mill });
        app.update();
        assert!(app.world().get_entity(mill).is_err());
        assert!(app.world().resource::<Selection>().site().is_some());
    }
}
