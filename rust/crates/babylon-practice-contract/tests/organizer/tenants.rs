//! The organization at a landlord's homes (ADR430): it meets the tenants of one of the county's landlords, calls a
//! rent strike where some are organized and ends it, and the act stands on its record for the next collection.

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    OrganizerChoice, OrganizerConfig, OrganizerCountyLandlord, OrganizerLandlord, OrganizerOutcome,
    OrganizerRefusal, OrganizerState, OrganizerTenantAct, OrganizerTenantActKind, PracticeId,
    PracticeTargetTag,
};

use super::{agitation, slices};

const HERE: u64 = 0x21;
const MANY: u64 = 0x22;

fn config() -> OrganizerConfig {
    let mut config = slices::config();
    config.county_landlords = vec![
        OrganizerCountyLandlord {
            landlord: HERE,
            label: "Linwood Avenue Apartments".to_owned(),
            many: false,
        },
        OrganizerCountyLandlord {
            landlord: MANY,
            label: "Other companies with mortgages".to_owned(),
            many: true,
        },
    ];
    practice_contract::validate_organizer_config(&config).expect("two landlords of the county");
    config
}

fn landlord(organized: u64, striking: u64) -> OrganizerLandlord {
    OrganizerLandlord {
        landlord: HERE,
        homes: 48,
        let_homes: 45,
        behind: 3,
        filed: 1,
        ordered: 0,
        evicted: 0,
        organized,
        striking,
        strike_periods: 0,
        strike_end: None,
        sitting_rent_micros: 780_000_000,
        asking_rent_micros: 780_000_000,
        mortgage_due_micros: 28_000_000_000,
        homes_to_win: Some(22),
        withheld_micros: 0,
        receiver: false,
    }
}

fn opening(config: &OrganizerConfig, known: Option<OrganizerLandlord>) -> OrganizerState {
    let mut state = practice_contract::initial_organizer_state(config).expect("the campaign opens");
    state.landlords.extend(known);
    practice_contract::validate_organizer_pair(config, &state).expect("the state is the config's");
    state
}

#[test]
fn an_act_names_one_landlord_of_the_county() {
    let config = config();
    let state = opening(&config, None);
    let meet = |landlord| OrganizerChoice::MeetTenants { landlord };
    assert_eq!(agitation::refusal(&config, &state, meet(HERE)), None);
    for elsewhere in [MANY, 0x23] {
        assert_eq!(
            agitation::refusal(&config, &state, meet(elsewhere)),
            Some(OrganizerRefusal::NotACountyLandlord)
        );
    }
    let none = slices::config();
    assert_eq!(
        agitation::refusal(&none, &opening(&none, None), meet(HERE)),
        Some(OrganizerRefusal::TenantsUnavailable)
    );
}

#[test]
fn a_rent_strike_needs_organized_tenants_and_ends_only_where_it_stands() {
    let config = config();
    let call = OrganizerChoice::CallRentStrike { landlord: HERE };
    let end = OrganizerChoice::EndRentStrike { landlord: HERE };
    for (known, called, ended) in [
        (
            None,
            Some(OrganizerRefusal::NoOrganizedTenants),
            Some(OrganizerRefusal::NoRentStrike),
        ),
        (
            Some(landlord(0, 0)),
            Some(OrganizerRefusal::NoOrganizedTenants),
            Some(OrganizerRefusal::NoRentStrike),
        ),
        (
            Some(landlord(24, 0)),
            None,
            Some(OrganizerRefusal::NoRentStrike),
        ),
        (
            Some(landlord(24, 24)),
            Some(OrganizerRefusal::RentStrikeStands),
            None,
        ),
    ] {
        let state = opening(&config, known);
        assert_eq!(agitation::refusal(&config, &state, call), called);
        assert_eq!(agitation::refusal(&config, &state, end), ended);
    }
}

#[test]
fn the_acts_file_their_verbs_against_the_landlord() {
    let config = config();
    let organized = opening(&config, Some(landlord(24, 0)));
    let striking = opening(&config, Some(landlord(24, 24)));
    let intent = |state: &OrganizerState, choice| {
        let commitment = slices::choose(&config, state, choice);
        practice_contract::organizer_practice_intent(&config, state, &commitment)
            .expect("an admitted choice binds its intent")
    };
    let met = intent(&organized, OrganizerChoice::MeetTenants { landlord: HERE });
    let called = intent(
        &organized,
        OrganizerChoice::CallRentStrike { landlord: HERE },
    );
    let ended = intent(&striking, OrganizerChoice::EndRentStrike { landlord: HERE });
    assert_eq!(met.practice_id, PracticeId::Organize);
    assert_eq!(called.practice_id, PracticeId::Organize);
    assert_eq!(ended.practice_id, PracticeId::Organize);
    assert_eq!(met.target.tag, PracticeTargetTag::SocialClass);
    assert_eq!(called.target.tag, PracticeTargetTag::SocialClass);
    assert_eq!(ended.target.tag, PracticeTargetTag::Organization);
    assert_ne!(met.target.identity, called.target.identity);
}

#[test]
fn an_act_stands_on_the_record_for_one_collection() {
    let config = config();
    let state = opening(&config, Some(landlord(24, 0)));
    let meet = OrganizerChoice::MeetTenants { landlord: HERE };
    let resolved = agitation::resolve(&config, &state, Some(meet), 8);
    assert_eq!(
        resolved.journal.receipts[0].outcome,
        OrganizerOutcome::TenantsMet
    );
    assert_eq!(
        resolved.state.tenant_act,
        Some(OrganizerTenantAct {
            landlord: HERE,
            kind: OrganizerTenantActKind::Met,
        })
    );
    let after = agitation::resolve(&config, &resolved.state, None, 8);
    assert_eq!(after.state.tenant_act, None);
}
