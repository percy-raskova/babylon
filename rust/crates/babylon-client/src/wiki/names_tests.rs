//! What the names on a page of the wiki pick, in both views.

use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{CompanyId, SiteId};
use babylon_persistence::money_journal::ShareLineKind;
use babylon_persistence::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};
use babylon_persistence::runtime_session::PeopleThere;
use babylon_persistence::{ArchivePageRef, ArchiveSubjectKind};
use babylon_practice_contract::OrganizerStrikeTerms;

use super::Known;
use crate::class_graph::read;
use crate::glance::named::Names;
use crate::organizer::{self, OurCounty};
use crate::selection::Thing;
use crate::ui::dossier_compose::Named;
use crate::wiki::card::{CardRequest, OrganizerKnowledge};
use crate::wiki::cards::business_identity::tests as mill;
use crate::wiki::cards::fixtures;

/// The workplace of the snapshot, which is in Wayne.
const MILL: [u8; 32] = [4; 32];

fn page(kind: ArchiveSubjectKind, id: &str) -> CardRequest {
    CardRequest {
        subject: ArchivePageRef::try_new(kind, id.to_owned()).expect("a page"),
        ..fixtures::stoppage_request(OrganizerKnowledge::NotAsked)
    }
}

fn county(code: &str) -> CountyGeoid {
    code.try_into().expect("a county")
}

#[test]
fn a_name_picks_the_county_the_company_or_the_workplace_it_stands_for() {
    let snapshot = mill::snapshot();
    let known = Known {
        snapshot: Some(&snapshot),
        ours: None,
    };
    let oakland = county("26125");
    let names = known.names(Named::County(oakland));
    assert_eq!(names, Some(Names::county(oakland)));
    let company = known.names(Named::Company(CompanyId::from_bytes([7; 32])));
    let line = ShareLineKind::Company([7; 32]);
    assert_eq!(company, Some(Names::company(line)));
    let mill = known.names(Named::Workplace(SiteId::from_bytes(MILL)));
    assert_eq!(mill, Some(Names::workplace(MILL, read::wayne())));
    let gone = known.names(Named::Workplace(SiteId::from_bytes([9; 32])));
    assert_eq!(gone, None, "no such workplace is in the turn on screen");
}

#[test]
fn a_page_of_the_full_view_picks_its_own_subject() {
    let snapshot = mill::snapshot();
    let known = Known {
        snapshot: Some(&snapshot),
        ours: None,
    };
    let oakland = page(ArchiveSubjectKind::County, "26125");
    assert_eq!(
        known.subject(&oakland),
        Some(Names::county(county("26125")))
    );
    let mill = CardRequest {
        workplace_site: Some(SiteId::from_bytes(MILL)),
        ..page(ArchiveSubjectKind::Workplace, "7")
    };
    assert_eq!(
        known.subject(&mill),
        Some(Names::workplace(MILL, read::wayne()))
    );
    assert_eq!(known.subject(&page(ArchiveSubjectKind::Agency, "7")), None);
}

/// The organization knows its own workplace and those of its county that it has heard of (UI-09).
#[test]
fn the_own_view_picks_only_the_workplaces_that_the_organization_knows() {
    let view = organizer::new_organization();
    let people = [PeopleThere {
        workplace: OrganizerStrikeTerms {
            site_id: MILL,
            unit_id: [12; 32],
        },
        at_work: 40,
        left_out: 0,
        met: 0,
        came_over: 0,
    }];
    let snapshot = ObserverEconomySnapshot {
        visibility: ObserverVisibility::KnownPreview,
        production: None,
        ..mill::snapshot()
    };
    let known = Known {
        snapshot: Some(&snapshot),
        ours: Some(OurCounty::over(&view, &people, &[])),
    };
    let ours = Some(Names::workplace(MILL, read::wayne()));
    assert_eq!(known.names(Named::OurWorkplace), ours);
    assert_eq!(
        known.names(Named::Workplace(SiteId::from_bytes([9; 32]))),
        None
    );
    // The pages of our workplace and of our organization are known by the numbers that the record gives them.
    let subject = |kind, id: u64| known.subject(&page(kind, &id.to_string()));
    let (home, us) = (view.workplace_id, view.actor_id);
    assert_eq!(subject(ArchiveSubjectKind::Workplace, home), ours);
    assert_eq!(subject(ArchiveSubjectKind::Workplace, home + 1), None);
    let organization = Names::of(Thing::Organization, read::wayne());
    let page = subject(ArchiveSubjectKind::Organization, us);
    assert_eq!(page, Some(organization));
    assert_eq!(subject(ArchiveSubjectKind::Organization, us + 1), None);
}
