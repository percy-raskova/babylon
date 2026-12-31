//! What the organization knows of one workplace of its county, for the bar at the foot (ADR360 R7, ADR570).
//!
//! It is what the cards of "Where to organize" say of the place, in a few words.

use super::{organize_sites, pay_cuts, strike_fund, strike_sites, OrganizerClient};
use crate::cli;
use crate::dossier;
use crate::human_numbers;
use crate::observer::ObserverSession;
use babylon_persistence::money_journal::ShareLineKind;
use babylon_persistence::runtime_session::{CompanyThere, OrganizerView, PeopleThere};
use babylon_practice_contract::OrganizerStrikeTerms;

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
