//! What the organization knows of one workplace of its county, for the bar at the foot (ADR360 R7, ADR570).
//!
//! It is what the cards of "Where to organize" say of the place, in a few words.

use super::{
    membership, organize_sites, pay_cuts, presentation, strike_fund, strike_sites, OrganizerClient,
};
use crate::cli;
use crate::dossier;
use crate::human_numbers;
use crate::observer::ObserverSession;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_persistence::money_journal::ShareLineKind;
use babylon_persistence::runtime_session::{CompanyThere, OrganizerView, PeopleThere};
use babylon_practice_contract::{OrganizerStrikeForecast, OrganizerStrikeTerms};
use std::collections::BTreeMap;

/// The organization's view of the turn on screen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OurCounty<'a> {
    view: &'a OrganizerView,
    people: &'a [PeopleThere],
    companies: &'a [CompanyThere],
}

/// A workplace as the organization knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KnownWorkplace {
    pub(crate) name: String,
    /// Everyone who worked there when the turn closed.
    pub(crate) at_work: Option<u64>,
    /// What it pays an hour, in millionths of a dollar.
    pub(crate) pays: Option<i128>,
    /// Who of ours is there, or whether we have looked into the place.
    pub(crate) ours: String,
}

/// A workplace of the county as the topology's two questions weigh it (ADR573).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OnTheRoll {
    pub(crate) site: [u8; 32],
    pub(crate) name: String,
    /// Whether we know it from the inside: we work there, our members do, or we have looked into it.
    pub(crate) inside: bool,
    /// The households there that are with us.
    pub(crate) with_us: u128,
    /// The least that a call would ask, in steps, for every hour there to be held back; `None` where the forecast has
    /// somebody at work through every call, and where there is no forecast.
    pub(crate) everybody_at: Option<u16>,
}

/// The households of one group that are ours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OurHomes {
    /// Those with a worker who joined at work.
    pub(crate) at_work: u64,
    /// Those where nobody is paid, which joined where they live because our care came (ADR190).
    pub(crate) through_care: u64,
}

impl OnTheRoll {
    /// Where do we have someone?
    pub(crate) const fn has_someone(&self) -> bool {
        self.with_us > 0
    }

    /// Where would everybody walk out? Only where we have someone to call them.
    pub(crate) const fn has_everybody(&self) -> bool {
        self.has_someone() && self.everybody_at.is_some()
    }
}

/// The least that a call would ask for every hour on the rolls there to be held back in some period of it.
fn everybody_at(row: &OrganizerStrikeForecast) -> Option<u16> {
    let all_out = |withheld: u64| row.hours > 0 && withheld >= row.hours;
    row.asks
        .iter()
        .filter(|ask| {
            ask.periods
                .iter()
                .any(|period| all_out(period.withheld_hours))
        })
        .map(|ask| ask.asked_steps)
        .min()
}

impl<'a> OurCounty<'a> {
    pub(crate) fn of(client: &'a OrganizerClient, session: &ObserverSession) -> Option<Self> {
        Some(Self {
            view: strike_fund::live_view(client, session)?,
            people: &client.people_there,
            companies: &client.companies_there,
        })
    }

    /// Test support: the county of an organization with this view.
    #[cfg(test)]
    pub(crate) const fn over(
        view: &'a OrganizerView,
        people: &'a [PeopleThere],
        companies: &'a [CompanyThere],
    ) -> Self {
        Self {
            view,
            people,
            companies,
        }
    }

    /// Our own workplace, once its people have been read.
    pub(super) fn own(self) -> Option<OrganizerStrikeTerms> {
        let mut places = self.people.iter().map(|row| row.workplace);
        places.find(|workplace| pay_cuts::is_own(self.view, *workplace))
    }

    /// The identity of our own workplace.
    pub(crate) fn home(self) -> Option<[u8; 32]> {
        self.own().map(|own| own.site_id)
    }

    /// The identity of the workplace whose page in the Archive is of `actor`, where that is our own.
    pub(crate) fn home_of(self, actor: u64) -> Option<[u8; 32]> {
        self.home().filter(|_| self.view.workplace_id == actor)
    }

    /// Whether `actor` is our organization.
    pub(crate) const fn is_us(self, actor: u64) -> bool {
        self.view.actor_id == actor
    }

    /// Every workplace of the county that the organization has heard of, its own first.
    pub(crate) fn roll(self) -> Vec<OnTheRoll> {
        let own = self.own();
        let of = |terms: OrganizerStrikeTerms, listed: Option<OrganizerStrikeTerms>| OnTheRoll {
            site: terms.site_id,
            name: strike_sites::workplace_name(self.view, listed),
            inside: listed.is_none() || organize_sites::known_to_us(self.view, terms),
            with_us: organize_sites::members_at(self.view, terms).unwrap_or(0),
            everybody_at: self
                .view
                .strike_forecast
                .iter()
                .find(|row| row.workplace == terms)
                .and_then(everybody_at),
        };
        let others = self.view.county_workplaces.iter().map(|row| row.workplace);
        own.map(|own| of(own, None))
            .into_iter()
            .chain(
                others
                    .filter(|terms| Some(*terms) != own)
                    .map(|terms| of(terms, Some(terms))),
            )
            .collect()
    }

    /// The households of each group that are ours, by where they joined.
    pub(crate) fn homes(self) -> BTreeMap<FinalDemandPrincipalId, OurHomes> {
        let mut homes = BTreeMap::<_, OurHomes>::new();
        for slice in self.view.meeting.iter().flat_map(|meeting| &meeting.slices) {
            let group = FinalDemandPrincipalId::from_bytes(slice.household);
            let row = homes.entry(group).or_default();
            let joined = if membership::lives_there(OrganizerStrikeTerms {
                site_id: slice.site_id,
                unit_id: slice.unit_id,
            }) {
                &mut row.through_care
            } else {
                &mut row.at_work
            };
            *joined = joined.saturating_add(slice.households);
        }
        homes
    }

    /// What our hours went to in the period that closed, the most first.
    pub(crate) fn spent(self) -> Vec<(&'static str, u64)> {
        let mut spent: Vec<(&'static str, u64)> = Vec::new();
        let receipts = self.view.receipts.iter();
        for receipt in receipts.filter(|row| row.period == self.view.period && row.hours_spent > 0)
        {
            let act = presentation::choice_in(Some(self.view), receipt.choice);
            match spent.iter_mut().find(|(known, _)| *known == act) {
                Some((_, hours)) => *hours = hours.saturating_add(receipt.hours_spent),
                None => spent.push((act, receipt.hours_spent)),
            }
        }
        spent.sort_by_key(|(_, hours)| std::cmp::Reverse(*hours));
        spent
    }

    /// The workplaces that we know from the inside.
    pub(crate) fn inside(self) -> Vec<[u8; 32]> {
        let known = self.roll().into_iter().filter(|place| place.inside);
        known.map(|place| place.site).collect()
    }

    /// The company that holds `site`, where we know the workplace from the inside: our members work there, or we have
    /// looked into it.
    pub(crate) fn company_of(self, site: &str) -> Option<ShareLineKind> {
        let site = cli::identity_bytes(site)?;
        let mut rows = self.companies.iter();
        let row = rows.find(|row| row.workplace.site_id == site)?;
        Some(ShareLineKind::Company(row.company))
    }

    /// The workplaces of `company` that we know from the inside.
    pub(crate) fn places_of(self, company: ShareLineKind) -> Vec<([u8; 32], KnownWorkplace)> {
        self.companies
            .iter()
            .filter(|row| ShareLineKind::Company(row.company) == company)
            .filter_map(|row| {
                let site = row.workplace.site_id;
                Some((site, self.workplace(&dossier::hex_bytes(site))?))
            })
            .collect()
    }

    /// The workplace whose identity is `site`, where it is one of ours or one we may organize at.
    pub(crate) fn workplace(self, site: &str) -> Option<KnownWorkplace> {
        let site = cli::identity_bytes(site)?;
        let people = self.people.iter().find(|row| row.workplace.site_id == site);
        let listed = self
            .view
            .county_workplaces
            .iter()
            .map(|row| row.workplace)
            .chain(self.view.other_strike_workplaces.iter().copied())
            .find(|workplace| workplace.site_id == site);
        let own = people
            .map(|row| row.workplace)
            .filter(|workplace| pay_cuts::is_own(self.view, *workplace));
        if listed.is_none() && own.is_none() {
            return None;
        }
        Some(KnownWorkplace {
            name: strike_sites::workplace_name(self.view, listed),
            at_work: people.map(|row| row.at_work),
            pays: listed
                .or(own)
                .and_then(|place| organize_sites::pays(self.view, place)),
            ours: listed.map_or_else(|| "our workplace".to_owned(), |place| self.ours(place)),
        })
    }

    fn ours(self, workplace: OrganizerStrikeTerms) -> String {
        if let Some(households) = organize_sites::members_at(self.view, workplace) {
            let count = human_numbers::grouped(households);
            let word = if households == 1 {
                "household"
            } else {
                "households"
            };
            return format!("{count} {word} with us");
        }
        organize_sites::investigated(self.view, workplace).map_or_else(
            || "not looked into yet".to_owned(),
            |period| format!("looked into in period {period}"),
        )
    }
}
