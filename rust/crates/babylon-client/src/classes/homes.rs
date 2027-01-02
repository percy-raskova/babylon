//! The household groups of the county where the player stands, for the sheet of everybody's hours (ADR573).
//!
//! The plate's own reading is of Wayne County. The full view on screen holds a page of every county, so the groups of
//! another county come from there when the player looks at them, and nothing more is asked of the save. Nobody publishes
//! what a household group does with its hours, so in the own view no county is read.

use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::{GroupDay, ObserverEconomyError};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::day::Level;
use crate::class_graph::read::{self, Held};
use crate::cli;
use crate::errand::Errand;
use crate::navigation::{ClassesPlate, Navigation, Perspective, WorldLive};
use crate::observer::ObserverSession;
use crate::observer_io::{ObservationCache, ObserverSet};
use crate::observer_ui::ObserverFrame;
use crate::selection::Selection;
use crate::turn_on_screen::TurnOnScreen;

const COMING: &str = "Reading this county's household groups…";
const NOT_KEPT: &str =
    "What this county's household groups did with their hours wasn't kept for this turn.";
const REFUSED: &str = "This county's household groups couldn't be read.";

/// One closed turn of a county that isn't Wayne.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HomesKey {
    turn: TurnOnScreen,
    county: CountyGeoid,
}

/// The groups' days, or the words that stand in their place.
type Answer = Result<Vec<GroupDay>, &'static str>;

/// The groups of the county where the player stands, once they are read.
#[derive(Resource, Debug, Default)]
pub(crate) struct Homes {
    key: Option<HomesKey>,
    read: Option<Answer>,
}

impl Homes {
    /// The groups of `county` in the turn on screen, or why there are none.
    pub(crate) fn of(&self, county: CountyGeoid) -> Result<&[GroupDay], &'static str> {
        let asked = self.key.as_ref().is_some_and(|key| key.county == county);
        match self.read.as_ref().filter(|_| asked) {
            Some(Ok(groups)) => Ok(groups),
            Some(Err(why)) => Err(why),
            None => Err(COMING),
        }
    }

    /// The county asked for, as a read of it would leave it, for a test that reads nothing.
    #[cfg(test)]
    pub(crate) fn answer(&mut self, read: Answer) {
        self.read = Some(read);
    }

    /// A county as its read left it, for a test that reads nothing.
    #[cfg(test)]
    pub(crate) fn read_as(turn: TurnOnScreen, county: CountyGeoid, read: Answer) -> Self {
        Self {
            key: Some(HomesKey { turn, county }),
            read: Some(read),
        }
    }
}

/// The groups of the key's county from what the full view on screen holds.
fn groups(held: &Held, key: &HomesKey) -> Answer {
    let digests = key.turn.closed().and_then(|(foundation, close)| {
        cli::identity_bytes(foundation).zip(cli::identity_bytes(close))
    });
    let (foundation, close) = digests.ok_or(NOT_KEPT)?;
    let of = &key.turn.context;
    let day =
        held.evidence()
            .county_day_for_frame(of.campaign, of.tick, key.county, foundation, close);
    match day {
        Ok(Some(day)) => Ok(day.groups),
        Ok(None) | Err(ObserverEconomyError::SourceChanged) => Err(NOT_KEPT),
        Err(_) => Err(REFUSED),
    }
}

/// What is on screen, and the full view that holds it.
#[derive(SystemParam)]
struct Shows<'w> {
    session: Option<Res<'w, ObserverSession>>,
    frame: Option<Res<'w, ObserverFrame>>,
    cache: Option<Res<'w, ObservationCache>>,
    position: Navigation<'w>,
    level: Res<'w, Level>,
    selection: Res<'w, Selection>,
}

impl Shows<'_> {
    /// The county where the player stands, unless that is Wayne, in the full view's turn on screen.
    fn county(&self) -> Option<HomesKey> {
        let county = self.selection.place();
        if self.position.perspective() != Perspective::FullObserver || county == read::wayne() {
            return None;
        }
        let (session, frame) = (self.session.as_deref()?, self.frame.as_deref()?);
        let turn = TurnOnScreen::of(session, frame)?;
        (turn.context.perspective == Perspective::FullObserver).then_some(HomesKey { turn, county })
    }

    /// What the full view of `campaign` holds, while the player looks at the groups of a county.
    fn held(&self, campaign: CampaignId) -> Option<Held> {
        let looks = self.position.classes_plate() == Some(ClassesPlate::Day)
            && *self.level == Level::County;
        Held::of(self.cache.as_deref().filter(|_| looks)?, campaign)
    }
}

/// Keeps the reading on the county where the player stands, and reads it once the player looks at its groups.
fn follow(shows: Shows, mut homes: ResMut<Homes>, mut errand: ResMut<Errand<HomesKey, Answer>>) {
    let wanted = shows.county();
    if homes.key != wanted {
        *homes = Homes {
            key: wanted,
            read: None,
        };
    }
    if let Some((asked, answer)) = errand.back() {
        if homes.key.as_ref() == Some(&asked) {
            homes.read = Some(answer);
        }
    }
    let (false, Some(key), None) = (errand.is_out(), &homes.key, &homes.read) else {
        return;
    };
    if let Some(held) = shows.held(key.turn.context.campaign) {
        errand.send(key, move |key| groups(&held, key));
    }
}

/// Registers the reading.
pub(super) fn install(app: &mut App) {
    app.init_resource::<Homes>()
        .init_resource::<Errand<HomesKey, Answer>>()
        .add_systems(
            Update,
            follow
                .after(ObserverSet::Install)
                .before(ObserverSet::Paint)
                .run_if(in_state(WorldLive)),
        );
}
