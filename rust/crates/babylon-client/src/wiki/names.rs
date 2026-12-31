//! What a page of the wiki lets the player pick: its own subject by its title, and the places, workplaces and companies
//! that its cards name (ADR570 S10).
//!
//! A card says what a name stands for and nothing of where it leads. The bar at the foot says what every screen has of
//! it, and goes there.

use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::SiteId;
use babylon_persistence::money_journal::ShareLineKind;
use babylon_persistence::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};
use babylon_persistence::ArchiveSubjectKind;

use super::card::{CardRequest, OrganizerKnowledge};
use crate::class_graph::read;
use crate::dossier;
use crate::glance::named::Names;
use crate::organizer::OurCounty;
use crate::production;
use crate::selection::Thing;
use crate::ui::dossier_compose::Named;

/// What the view on screen knows of the workplaces.
#[derive(Clone, Copy, Debug)]
pub(super) struct Known<'a> {
    pub(super) snapshot: Option<&'a ObserverEconomySnapshot>,
    pub(super) ours: Option<OurCounty<'a>>,
}

impl Known<'_> {
    /// What a press on `named` picks. A workplace that the view on screen doesn't know is no name to press (UI-09).
    pub(super) fn names(self, named: Named) -> Option<Names> {
        match named {
            Named::County(county) => Some(Names::county(county)),
            Named::Company(company) => {
                Some(Names::company(ShareLineKind::Company(company.as_bytes())))
            }
            Named::Workplace(site) => self.workplace(site),
            Named::OurWorkplace => self.workplace(SiteId::from_bytes(self.ours?.home()?)),
        }
    }

    /// What the title of the page picks. A page of something that no other screen shows, like an agency, has none, and a
    /// stoppage is at a workplace.
    pub(super) fn subject(self, request: &CardRequest) -> Option<Names> {
        let id = request.subject.id();
        match request.subject.kind() {
            ArchiveSubjectKind::County => CountyGeoid::try_from(id).ok().map(Names::county),
            ArchiveSubjectKind::Workplace => {
                let ours = || self.ours?.home_of(id.parse().ok()?);
                let site = request
                    .workplace_site
                    .or_else(|| ours().map(SiteId::from_bytes));
                self.workplace(site?)
            }
            ArchiveSubjectKind::Organization => {
                let ours = self.ours?.is_us(id.parse().ok()?);
                ours.then(|| Names::of(Thing::Organization, read::wayne()))
            }
            ArchiveSubjectKind::Stoppage => match &request.known {
                OrganizerKnowledge::Stoppage(facts) => self.names(facts.at),
                _ => None,
            },
            ArchiveSubjectKind::Agency | ArchiveSubjectKind::Class | ArchiveSubjectKind::Place => {
                None
            }
        }
    }

    fn workplace(self, site: SiteId) -> Option<Names> {
        let snapshot = self.snapshot?;
        let id = dossier::hex_bytes(site.as_bytes());
        let at = if snapshot.visibility == ObserverVisibility::FullObserver {
            let sites = &snapshot.production.as_ref()?.sites;
            production::county_of(sites.iter().find(|row| row.id.as_str() == id)?)
        } else {
            self.ours?.workplace(&id)?;
            Some(read::wayne())
        };
        Some(Names::site(id, at))
    }
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
