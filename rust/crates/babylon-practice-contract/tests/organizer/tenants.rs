//! The organization at a landlord's homes (ADR430): it meets the tenants of one of the county's landlords, calls a
//! rent strike where some are organized and ends it, and the act stands on its record for the next collection.

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    OrganizerChoice, OrganizerConfig, OrganizerCountyLandlord, OrganizerCountyLender,
    OrganizerDoorTerms, OrganizerLandlord, OrganizerLender, OrganizerOutcome, OrganizerRefusal,
    OrganizerState, OrganizerTenantAct, OrganizerTenantActKind, OrganizerWithoutHomes, PracticeId,
    PracticeTargetTag,
};

use super::{agitation, slices};

const HERE: u64 = 0x21;
const MANY: u64 = 0x22;
const LENDERS: u64 = 0x24;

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
    config.county_lender = Some(OrganizerCountyLender {
        lender: LENDERS,
        label: "The county's home lenders".to_owned(),
    });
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
        stopped: 0,
        closed_to_a_record: 23,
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
            hours: 0,
        })
    );
    let after = agitation::resolve(&config, &resolved.state, None, 8);
    assert_eq!(after.state.tenant_act, None);
}

fn lender(behind: u64, leaving: u64) -> OrganizerLender {
    OrganizerLender {
        lender: LENDERS,
        loans: 1_000,
        behind,
        noticed: 0,
        foreclosed: 0,
        leaving,
        put_out: 0,
        stopped: 0,
        organized: 0,
        under_water: 0,
        unsold: 0,
        price_micros: 178_500_000_000,
        owed_micros: 100_000_000_000_000,
    }
}

#[test]
fn owners_are_met_once_some_are_behind_and_a_door_needs_someone_to_put_out() {
    let config = config();
    let meet = OrganizerChoice::MeetOwners { lender: LENDERS };
    let doors = OrganizerChoice::StandAtDoors { at: LENDERS };
    for (known, met, held) in [
        (None, false, false),
        (Some(lender(0, 0)), false, false),
        (Some(lender(40, 0)), true, false),
        (Some(lender(40, 5)), true, true),
    ] {
        let mut state = opening(&config, None);
        state.lender = known;
        let refused = |choice| agitation::refusal(&config, &state, choice);
        assert_eq!(
            refused(meet),
            (!met).then_some(OrganizerRefusal::NobodyBehind)
        );
        assert_eq!(
            refused(doors),
            (!held).then_some(OrganizerRefusal::NoDoorsToHold)
        );
    }
    // The tenants of the many small landlords have doors too, though no one meeting covers them.
    let mut state = opening(&config, None);
    let mut many = landlord(0, 0);
    many.landlord = MANY;
    state.landlords.push(many);
    assert_eq!(
        agitation::refusal(&config, &state, OrganizerChoice::StandAtDoors { at: MANY }),
        None
    );
}

#[test]
fn the_hours_given_at_the_doors_stand_on_the_act() {
    let config = config();
    let mut state = opening(&config, None);
    state.lender = Some(lender(40, 5));
    let doors = OrganizerChoice::StandAtDoors { at: LENDERS };
    let resolved = agitation::resolve(&config, &state, Some(doors), 8);
    assert_eq!(
        resolved.journal.receipts[0].outcome,
        OrganizerOutcome::DoorsHeld
    );
    let act = resolved.state.tenant_act.expect("the act stands");
    assert_eq!(act.landlord, LENDERS);
    assert_eq!(act.kind, OrganizerTenantActKind::Doors);
    assert_eq!(act.hours, config.contact_hours);
}

#[test]
fn a_door_takes_more_hours_than_the_officers_have() {
    let terms = OrganizerDoorTerms {
        officer_hours: 4,
        neighbor_hours: 2,
        host_hours: 10,
    };
    assert_eq!(terms.held(2, 0), 0, "one organizer alone holds none");
    assert_eq!(terms.held(5, 0), 1);
    assert_eq!(terms.held(2, 12), 5, "one meeting's committee holds five");
}

#[test]
fn people_are_taken_in_with_the_hours_everyone_gives() {
    let mut config = config();
    let terms = OrganizerDoorTerms {
        officer_hours: 4,
        neighbor_hours: 2,
        host_hours: 10,
    };
    assert_eq!((terms.taken_in(9), terms.taken_in(25)), (0, 2));
    let nobody = OrganizerDoorTerms {
        host_hours: 0,
        ..terms
    };
    assert_eq!(nobody.taken_in(25), 0);
    let mut state = opening(&config, None);
    let refused = |config: &OrganizerConfig, state: &OrganizerState| {
        agitation::refusal(config, state, OrganizerChoice::TakeIn)
    };
    config.county_doors = Some(nobody);
    assert_eq!(
        refused(&config, &state),
        Some(OrganizerRefusal::TenantsUnavailable)
    );
    config.county_doors = Some(terms);
    assert_eq!(
        refused(&config, &state),
        Some(OrganizerRefusal::NobodyToTakeIn)
    );
    let sheltered = OrganizerWithoutHomes {
        with_others: 300,
        with_members: 0,
        in_shelters: 40,
        outside: 0,
        a_year: 0,
        priced_out: 0,
        put_out: 0,
        housed: 0,
        refused: 0,
        on_record: 0,
    };
    state.without_homes = Some(sheltered);
    assert_eq!(refused(&config, &state), None);
    let resolved = agitation::resolve(&config, &state, Some(OrganizerChoice::TakeIn), 8);
    assert_eq!(
        resolved.journal.receipts[0].outcome,
        OrganizerOutcome::TakenIn
    );
    let act = resolved.state.tenant_act.expect("the act stands");
    assert_eq!(
        (act.landlord, act.kind),
        (0, OrganizerTenantActKind::TakenIn)
    );
    assert_eq!(act.hours, config.contact_hours);
}
