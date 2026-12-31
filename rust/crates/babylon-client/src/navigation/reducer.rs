//! The reducer: the only code that writes a `NextState` of the tree.

use bevy::ecs::message::Messages;
use bevy::prelude::*;
use bevy::state::state::FreelyMutableState;
use bevy::state::state::StateTransition;

use super::god_mode::GodMode;
use super::intent::Navigate;
use super::place::Place;
use super::snapshot::NavigationSnapshot;
use super::state::{ClassesPlate, MarketPlate, Perspective};
use super::table::{self, Move, PlateTurn, SessionFacts};
use crate::observer::ObserverSession;
use crate::observer_title;

/// The points of a frame where the reducer runs, so that a transition is true for every later system.
///
/// Today a write is seen at once by every later system of the frame, so the
/// reducer runs after each of the first three observer sets. A system that
/// must see the position after a set orders itself `.after` the matching
/// point. Each point drains the intents, so an intent applies once.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NavigationSet {
    /// After `ObserverSet::Input` and before `ObserverSet::Receive`.
    AfterInput,
    /// After `ObserverSet::Receive` and before `ObserverSet::Install`.
    AfterReceive,
    /// After `ObserverSet::Install` and before `ObserverSet::Paint`.
    AfterInstall,
}

/// An intent that no row of the table allowed, with the position it met.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The refused intent.
    pub intent: Navigate,
    /// The position at which the table refused it.
    pub position: NavigationSnapshot,
}

/// What the reducer refused. A test reads it to see why a move did not happen.
#[derive(Resource, Debug, Default)]
pub struct NavigationRefusals {
    count: u64,
    last: Option<Refusal>,
}

impl NavigationRefusals {
    /// How many intents the reducer has refused.
    #[must_use]
    pub const fn count(&self) -> u64 {
        self.count
    }

    /// The most recent refusal.
    #[must_use]
    pub const fn last(&self) -> Option<Refusal> {
        self.last
    }

    fn record(&mut self, refusal: Refusal) {
        self.count = self.count.saturating_add(1);
        self.last = Some(refusal);
    }
}

/// Takes the intents sent so far, in the order sent, and applies each one.
///
/// Each intent is decided from the position as it is now. An allowed move
/// writes its next states and runs the `StateTransition` schedule, so the
/// position is true before the next intent is decided and before any later
/// system runs. A move that crosses a parent and names a sub-state ends at its
/// target in that one run: `register_sub_state_systems_in_schedule` in
/// `bevy_state::state::state_set` takes the sub-state's `NextState` ahead of
/// the default that the new parent gives it.
pub(super) fn reduce(world: &mut World) {
    let intents: Vec<Navigate> = world.resource_mut::<Messages<Navigate>>().drain().collect();
    for intent in intents {
        apply(world, intent);
    }
    follow_session(world);
}

/// Whether a point of the reducer has work: an intent waits, or the `Perspective` state
/// differs from the view the session is keyed to.
pub(super) fn due(
    mut intents: MessageReader<Navigate>,
    session: Option<Res<ObserverSession>>,
    view: Option<Res<State<Perspective>>>,
) -> bool {
    let waiting = intents.read().count() > 0;
    let behind = match (session, view) {
        (Some(session), Some(view)) => session.context().perspective != *view.get(),
        _ => false,
    };
    waiting || behind
}

/// Brings the `Perspective` state into line with the view the session is keyed to.
///
/// This is the one place that writes the state. The session changes its own view when a
/// campaign is admitted or left, in the middle of `receive`, and the player's switch re-keys
/// the session in [`apply`]. Each reducer point ends here, so the state and the session's
/// view agree after every point.
pub(super) fn follow_session(world: &mut World) {
    let Some(view) = world
        .get_resource::<ObserverSession>()
        .map(|session| session.context().perspective)
    else {
        return;
    };
    if world
        .get_resource::<State<Perspective>>()
        .is_some_and(|state| *state.get() != view)
    {
        set_next(world, Some(view));
        world.run_schedule(StateTransition);
    }
}

fn apply(world: &mut World, intent: Navigate) {
    let position = NavigationSnapshot::read(world);
    // A world without a session has nothing to continue.
    let session = world.get_resource::<ObserverSession>();
    let facts = SessionFacts {
        can_continue: session.is_some_and(observer_title::can_continue),
        organizer: session.is_some_and(|session| session.organizer_enabled),
        god_mode: world.get_resource::<GodMode>().copied().unwrap_or_default(),
        full_view: session
            .is_some_and(|session| session.context().perspective == Perspective::FullObserver),
    };
    let Some(step) = table::decide(position, facts, intent) else {
        log::debug!("Navigation refused {intent:?} at {position:?}");
        world
            .resource_mut::<NavigationRefusals>()
            .record(Refusal { intent, position });
        return;
    };
    if step.switch_view {
        if let Some(mut session) = world.get_resource_mut::<ObserverSession>() {
            let other = session.context().perspective.other();
            session.set_perspective(other);
        }
    }
    write_next_states(world, step);
    world.run_schedule(StateTransition);
}

fn write_next_states(world: &mut World, step: Move) {
    set_next(world, step.screen);
    set_next(world, step.title_page);
    set_next(world, step.launch);
    set_next(world, step.overlay);
    set_next(world, step.popover);
    set_next(world, step.map_level);
    if let Some(place) = step.place {
        set_next(world, Some(place.workspace()));
        match place {
            Place::Map(rail) => set_next(world, Some(rail)),
            Place::Production(rail) => set_next(world, Some(rail)),
            Place::Organizer(inspector) => set_next(world, Some(inspector)),
            Place::Classes(rail) => set_next(world, Some(rail)),
            Place::Circulation(rail) => set_next(world, Some(rail)),
            Place::Market(rail) => set_next(world, Some(rail)),
        }
    }
    match step.plate {
        None => {}
        Some(PlateTurn::Next) => {
            let side = world
                .get_resource::<State<ClassesPlate>>()
                .map(|plate| plate.get().turned());
            set_next(world, side);
        }
        Some(PlateTurn::Ties) => set_next(world, Some(ClassesPlate::Ties)),
        Some(PlateTurn::Company) => set_next(world, Some(MarketPlate::Company)),
        Some(PlateTurn::Everybody) => set_next(world, Some(MarketPlate::Everybody)),
    }
}

fn set_next<S: FreelyMutableState>(world: &mut World, next: Option<S>) {
    if let Some(state) = next {
        world.resource_mut::<NextState<S>>().set_if_different(state);
    }
}
