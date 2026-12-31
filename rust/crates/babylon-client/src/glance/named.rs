//! A name on a page that picks what it names (ADR570, UI-08).
//!
//! A page keeps no choice of its own, and its names lead nowhere of their own: a press picks the thing, and the bar
//! at the foot says what every screen has of it and goes there.

use babylon_interface::kit::{link, LinkChosen};
use babylon_interface::theme::ColorToken;
use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_persistence::money_journal::ShareLineKind;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use super::owner::Whose;
use crate::dossier;
use crate::observer_focus::{ObserverFocusTarget, ObserverKeyboardActivate};
use crate::selection::{Selection, Thing};

/// What a name on a page stands for.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Names {
    what: What,
    /// The county it is in. A region abroad is in none, and neither is a company, which is in many.
    at: Option<CountyGeoid>,
    /// The other end of the tie that the name opens, where it is one.
    tied_to: Option<FinalDemandPrincipalId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum What {
    /// The county itself.
    County,
    Thing(Thing),
    Company(ShareLineKind),
}

impl Names {
    pub(crate) const fn county(county: CountyGeoid) -> Self {
        Self {
            what: What::County,
            at: Some(county),
            tied_to: None,
        }
    }

    pub(crate) const fn company(line: ShareLineKind) -> Self {
        Self {
            what: What::Company(line),
            at: None,
            tied_to: None,
        }
    }

    /// A workplace of the county `at`.
    pub(crate) fn workplace(site: [u8; 32], at: CountyGeoid) -> Self {
        Self::site(dossier::hex_bytes(site), Some(at))
    }

    /// The workplace that the reader calls `id`. One abroad is in no county.
    pub(crate) const fn site(id: String, at: Option<CountyGeoid>) -> Self {
        Self {
            what: What::Thing(Thing::Site(id)),
            at,
            tied_to: None,
        }
    }

    /// `thing`, which is in the county `at`.
    pub(crate) const fn of(thing: Thing, at: CountyGeoid) -> Self {
        Self {
            what: What::Thing(thing),
            at: Some(at),
            tied_to: None,
        }
    }

    /// A country or a group of countries abroad.
    pub(crate) const fn region(region: ForeignCounterpart) -> Self {
        Self {
            what: What::Thing(Thing::Region(region)),
            at: None,
            tied_to: None,
        }
    }

    /// The tie between two groups of the county `at`, seen from the first.
    pub(crate) const fn tie([one, other]: [FinalDemandPrincipalId; 2], at: CountyGeoid) -> Self {
        Self {
            what: What::Thing(Thing::Group(one)),
            at: Some(at),
            tied_to: Some(other),
        }
    }

    pub(crate) fn is_picked(&self, selection: &Selection) -> bool {
        let tied_to = selection.tied().map(|[_, other]| other);
        match &self.what {
            What::County => selection.thing().is_none() && selection.county() == self.at,
            What::Company(line) => selection.company() == Some(*line),
            What::Thing(thing) => {
                selection.thing() == Some(thing)
                    && self.tied_to.is_none_or(|end| tied_to == Some(end))
            }
        }
    }

    /// Picks what the name stands for. `whose` says whether a picked workplace is of a company that is named.
    pub(crate) fn pick(&self, selection: &mut ResMut<Selection>, whose: &Whose) {
        let thing = match &self.what {
            What::County => {
                selection.let_go();
                selection.stand_in(self.at);
                return;
            }
            What::Company(line) => {
                whose.follow(selection, *line);
                return;
            }
            What::Thing(thing) => thing,
        };
        selection.pick(thing.clone(), self.at);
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
    in_ink(names, ColorToken::Print, ColorToken::PrintRed)
}

/// Makes a text node on a dark ground a name that picks what it `names`.
pub(crate) fn on_dark(names: Names) -> impl Bundle {
    in_ink(names, ColorToken::Ink, ColorToken::Gold)
}

fn in_ink(names: Names, rest: ColorToken, lit: ColorToken) -> impl Bundle {
    let mut reached = ObserverFocusTarget::action(None);
    // A pick changes nothing in the game, so the name can be pressed whenever it is seen.
    reached.available = true;
    (names, link::link(rest, lit), reached)
}

/// Picks what the pressed name stands for.
pub(super) fn pick(
    event: On<Activate>,
    names: Query<&Names>,
    whose: Whose,
    mut selection: ResMut<Selection>,
) {
    if let Ok(name) = names.get(event.entity) {
        name.pick(&mut selection, &whose);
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

/// Presses the names of a page for its tests.
#[cfg(test)]
pub(crate) mod support {
    use bevy::ecs::system::SystemState;
    use bevy::input_focus::{FocusCause, InputFocus};

    use super::*;

    /// Presses every name that the page shows, each once, and every name that a press brings. A pressed name is picked.
    ///
    /// Every press comes at the worst time. The lights are given before the page lays itself anew at the pick, and they
    /// come after it. So a page whose names can't be gone by then stops here, and not once in a hundred presses.
    pub(crate) fn press_each(app: &mut App) -> Vec<Names> {
        if !app.world().contains_resource::<Lit>() {
            app.init_resource::<Lit>()
                .init_resource::<Selection>()
                .add_observer(pick)
                .add_systems(Update, light);
        }
        let mut pressed: Vec<Names> = Vec::new();
        // Each name with the press that brought it. A card may leave with its other names at the next press.
        let mut brought: Vec<(Names, Option<Names>)> = Vec::new();
        let mut again = 0;
        loop {
            let shown = shown(app);
            for (_, names) in &shown {
                if !brought.iter().any(|(known, _)| known == names) {
                    brought.push((names.clone(), pressed.last().cloned()));
                }
            }
            let mut left = brought.iter().filter(|(names, _)| !pressed.contains(names));
            let at = |names: &Names| shown.iter().find(|(_, shown)| shown == names);
            let next = shown.iter().find(|(_, names)| !pressed.contains(names));
            let back = || left.find_map(|(_, by)| at(by.as_ref()?));
            let Some((entity, names)) = next.or_else(back) else {
                break;
            };
            press(app, *entity);
            let selection = app.world().resource::<Selection>();
            assert!(names.is_picked(selection), "a press picks {names:?}");
            if pressed.contains(names) {
                again += 1;
                assert!(again <= brought.len(), "a press no longer brings its names");
            } else {
                pressed.push(names.clone());
            }
        }
        assert_eq!(pressed.len(), brought.len(), "every name was pressed");
        pressed
    }

    fn shown(app: &mut App) -> Vec<(Entity, Names)> {
        let world = app.world_mut();
        let mut names = world.query::<(Entity, &Names)>();
        let names = names.iter(world);
        names.map(|(at, names)| (at, names.clone())).collect()
    }

    /// Whether the app picks and lights its names.
    #[derive(Resource, Default)]
    struct Lit;

    /// What [`light`] reads and writes.
    type Lights = (
        Res<'static, Selection>,
        Query<'static, 'static, (Entity, &'static Names, Has<LinkChosen>)>,
        Commands<'static, 'static>,
    );

    fn press(app: &mut App, entity: Entity) {
        let world = app.world_mut();
        if let Some(mut focus) = world.get_resource_mut::<InputFocus>() {
            focus.set(entity, FocusCause::Pressed);
        }
        world.trigger(Activate { entity });
        let mut late: SystemState<Lights> = SystemState::new(world);
        let (selection, names, commands) = late.get_mut(world).expect("the window's names");
        light(selection, names, commands);
        app.update();
        late.apply(app.world_mut());
        for _ in 0..3 {
            app.update();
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
