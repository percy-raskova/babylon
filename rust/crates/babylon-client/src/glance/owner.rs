//! Which company holds the picked plant, where the plants of that company stand and where its owners live.
//!
//! It follows the loader pattern of rule UI-07. A company's plants and its owners aren't in the papers, so the full
//! view alone reads them (UI-09). In its own view the organization knows whose the workplaces are that it knows from
//! the inside, and [`line`] goes by that.

use babylon_persistence::money_journal::{
    CompanyOwners, CompanyPlant, JournalError, ShareLineKind,
};
use babylon_persistence::observer_reader::ObserverEconomyReader;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::cli;
use crate::errand::Errand;
use crate::navigation::{Navigation, Perspective, WorldLive};
use crate::observer::ObserverSession;
use crate::observer_io::{ObservationCache, ObserverSet};
use crate::observer_ui::ObserverFrame;
use crate::organizer::{OrganizerClient, OurCounty};
use crate::selection::Selection;
use crate::turn_money;
use crate::turn_on_screen::TurnOnScreen;

/// The wait before a read asks again for a turn that is still being written down, in seconds.
const RETRY: f64 = 3.0;

/// What the read begins at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    Plant([u8; 32]),
    Company(ShareLineKind),
}

impl Asked {
    /// The picked plant, else the plants of owners here in the picked region, else the company the player follows;
    /// `None` where none is picked.
    fn of(selection: &Selection) -> Option<Self> {
        match selection.site() {
            Some(site) => cli::identity_bytes(site).map(Self::Plant),
            None => followed(selection).map(Self::Company),
        }
    }
}

/// What the market has of a picked region: the plants there that owners here hold. Else the company the player follows.
fn followed(selection: &Selection) -> Option<ShareLineKind> {
    let abroad = selection.region().map(ShareLineKind::PlantsAbroad);
    abroad.or_else(|| selection.company())
}

/// A company, its plants and its owners by the place where they live.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Company {
    pub(crate) line: ShareLineKind,
    pub(crate) plants: Vec<CompanyPlant>,
    pub(crate) owners: Vec<CompanyOwners>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    turn: TurnOnScreen,
    asked: Asked,
}

/// No company holds a plant that answers `None`.
type Answer = Result<Option<Company>, JournalError>;

/// The company of what is picked, as the last read left it.
#[derive(Resource, Debug, Default)]
pub(crate) struct Owner {
    key: Option<Key>,
    result: Option<Answer>,
}

/// What the bar knows of the company of what is picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Known<'a> {
    /// The papers don't print it, or nothing is picked that a company could hold.
    Not,
    Reading,
    Refused,
    /// No company holds the picked plant.
    Nobody,
    Company(&'a Company),
}

impl Owner {
    /// Test support: the full view has read this company.
    #[cfg(test)]
    pub(crate) fn of_company(company: Company) -> Self {
        Self::read(Asked::Company(company.line), Ok(Some(company)))
    }

    #[cfg(test)]
    pub(super) fn read(asked: Asked, result: Answer) -> Self {
        Self {
            key: Some(Key {
                turn: TurnOnScreen::at(3),
                asked,
            }),
            result: Some(result),
        }
    }

    pub(crate) const fn known(&self) -> Known<'_> {
        match (&self.key, &self.result) {
            (None, _) => Known::Not,
            (Some(_), None) => Known::Reading,
            (Some(_), Some(Err(_))) => Known::Refused,
            (Some(_), Some(Ok(None))) => Known::Nobody,
            (Some(_), Some(Ok(Some(company)))) => Known::Company(company),
        }
    }

    pub(crate) const fn company(&self) -> Option<&Company> {
        match self.known() {
            Known::Company(company) => Some(company),
            _ => None,
        }
    }
}

/// The company of what is picked, as far as the view on screen may know it: whose the picked workplace is, the plants of
/// owners here in the picked region, or the company the player follows where neither is picked. A followed company is never told as a workplace's owner.
pub(crate) fn line(
    owner: &Owner,
    ours: Option<OurCounty>,
    selection: &Selection,
) -> Option<ShareLineKind> {
    let read = owner.company().map(|company| company.line);
    match selection.site() {
        Some(site) => read.or_else(|| ours?.company_of(site)),
        None => followed(selection).or(read),
    }
}

/// Whose what is picked is, for a system of another screen.
#[derive(SystemParam)]
pub(crate) struct Whose<'w> {
    owner: Option<Res<'w, Owner>>,
    organizer: Option<Res<'w, OrganizerClient>>,
    session: Option<Res<'w, ObserverSession>>,
}

impl Whose<'_> {
    /// The company of what is picked.
    pub(crate) fn line(&self, selection: &Selection) -> Option<ShareLineKind> {
        let ours = self
            .organizer
            .as_deref()
            .zip(self.session.as_deref())
            .and_then(|(client, session)| OurCounty::of(client, session));
        match &self.owner {
            Some(owner) => line(owner, ours, selection),
            None => line(&Owner::default(), ours, selection),
        }
    }

    /// Follows `company`. A picked workplace that the company doesn't hold is let go, so that one thing is picked and
    /// not two. The plants abroad of a region are what the market has of it, so the region is picked with them.
    pub(crate) fn follow(&self, selection: &mut ResMut<Selection>, company: ShareLineKind) {
        if self.line(selection) != Some(company) {
            selection.let_go();
        }
        if let ShareLineKind::PlantsAbroad(region) = company {
            if selection.region() != Some(region) {
                selection.pick_region(region);
            }
        }
        if selection.company() != Some(company) {
            selection.pick_company(Some(company));
        }
    }

    pub(crate) fn is_changed(&self) -> bool {
        self.owner.as_ref().is_some_and(DetectChanges::is_changed)
            || self
                .organizer
                .as_ref()
                .is_some_and(DetectChanges::is_changed)
    }
}

fn bring(reader: Option<ObserverEconomyReader>, key: &Key) -> Answer {
    let frame = key.turn.closed().ok_or(JournalError::SourceChanged)?;
    let reader = match reader {
        Some(reader) => reader,
        None => ObserverEconomyReader::from_observer_env().map_err(JournalError::Observer)?,
    };
    let (campaign, period) = (key.turn.context.campaign, key.turn.context.tick);
    let line = match key.asked {
        Asked::Company(line) => Some(line),
        Asked::Plant(site) => reader.company_of_plant_for_frame(campaign, period, frame, &site)?,
    };
    line.map(|line| {
        Ok(Company {
            line,
            plants: reader.company_plants_for_frame(campaign, period, frame, line)?,
            owners: reader.company_owners_for_frame(campaign, period, frame, line)?,
        })
    })
    .transpose()
}

/// What to read; `None` where the view may not read it, before a turn has closed, and where nothing is picked.
fn wanted(session: &ObserverSession, frame: &ObserverFrame, selection: &Selection) -> Option<Key> {
    // The view that may read who paid whom may read whose the plants are.
    let turn = turn_money::wanted(session, frame)?.ok()?;
    Some(Key {
        turn,
        asked: Asked::of(selection)?,
    })
}

fn follow(
    time: Res<Time<Real>>,
    (session, frame): (Option<Res<ObserverSession>>, Option<Res<ObserverFrame>>),
    cache: Option<Res<ObservationCache>>,
    selection: Res<Selection>,
    position: Navigation,
    mut owner: ResMut<Owner>,
    mut worker: ResMut<Errand<Key, Answer>>,
) {
    let (Some(session), Some(frame)) = (session, frame) else {
        return;
    };
    // Nothing of the full view stays when that view ends.
    let key = wanted(&session, &frame, &selection)
        .filter(|_| position.perspective() == Perspective::FullObserver);
    if owner.key != key {
        *owner = Owner { key, result: None };
        worker.rouse();
    }
    let now = time.elapsed_secs_f64();
    match worker
        .back()
        .filter(|(asked, _)| owner.key.as_ref() == Some(asked))
    {
        Some((_, Err(JournalError::CoverageAbsent))) => worker.rest_until(now + RETRY),
        Some((_, answer)) => owner.result = Some(answer),
        None => {}
    }
    if let (Some(key), None, true) = (&owner.key, &owner.result, worker.is_free(now)) {
        let reader = cache.as_deref().and_then(ObservationCache::full_reader);
        worker.send(key, |key| bring(reader, key));
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Owner>()
        .init_resource::<Errand<Key, Answer>>()
        .add_systems(
            Update,
            follow
                .after(ObserverSet::Install)
                .before(ObserverSet::Paint)
                .run_if(in_state(WorldLive)),
        );
}

#[cfg(test)]
mod tests {
    use babylon_kernel::economic_location::ForeignCounterpart;
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    #[test]
    fn a_picked_plant_is_asked_about_before_the_company_the_player_follows() {
        let mut selection = Selection::default();
        assert_eq!(Asked::of(&selection), None);
        let company = ShareLineKind::Company([3; 32]);
        selection.pick_company(Some(company));
        assert_eq!(Asked::of(&selection), Some(Asked::Company(company)));
        selection.pick_here(&"07".repeat(32));
        assert_eq!(Asked::of(&selection), Some(Asked::Plant([7; 32])));
    }

    /// What the market has of a region is one thing with it, so a press on either picks both.
    #[test]
    fn a_region_goes_with_the_plants_there_that_owners_here_hold() {
        let plants = ShareLineKind::PlantsAbroad(ForeignCounterpart::India);
        let bread = ShareLineKind::Company([3; 32]);
        let mut selection = Selection::default();
        selection.pick_company(Some(bread));
        selection.pick_region(ForeignCounterpart::India);
        assert_eq!(Asked::of(&selection), Some(Asked::Company(plants)));
        assert_eq!(line(&Owner::default(), None, &selection), Some(plants));
        let mut app = App::new();
        app.init_resource::<Selection>();
        let mut follow = |company| {
            app.world_mut()
                .run_system_once(move |whose: Whose, mut selection: ResMut<Selection>| {
                    whose.follow(&mut selection, company);
                })
                .expect("the press is taken");
            let selection = app.world().resource::<Selection>();
            (selection.region(), selection.company())
        };
        let india = Some(ForeignCounterpart::India);
        assert_eq!(follow(plants), (india, Some(plants)));
        assert_eq!(follow(bread), (None, Some(bread)), "one thing and not two");
    }

    #[test]
    fn a_plant_nobody_holds_is_told_apart_from_one_not_read() {
        assert_eq!(Owner::default().known(), Known::Not);
        let plant = Asked::Plant([7; 32]);
        assert_eq!(Owner::read(plant, Ok(None)).known(), Known::Nobody);
        let refused = Owner::read(plant, Err(JournalError::SourceChanged));
        assert_eq!((refused.known(), refused.company()), (Known::Refused, None));
    }
}
