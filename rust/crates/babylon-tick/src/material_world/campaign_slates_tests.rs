//! The organization's campaign feeds the county's count (ADR364; elections and government design,
//! F.3 step 3, B.2): a campaign that filed for a seat is a slate at the count of its election,
//! with its programme in force two periods after the seating and the households it reached. Its
//! doors land in its home district, spread over the positions there; its members' contacts at a
//! workplace fall in every district, on the positions of the crews at that workplace. A campaign
//! that filed for nothing, or whose election is not counted, is no slate.

use babylon_practice_contract::{
    Candidacy, CountyReviewConfig, CountyReviewState, EventId, Filing, OrganizationMemberId,
    OrganizerCampaign, OrganizerCandidacy, OrganizerMemberHours, OrganizerProgramme, OrganizerRate,
    OrganizerStrikeTerms, OrganizerWorkplaceReach, Road, Slate,
};

use super::county_government::{self, CampaignReach};
use super::county_government_tests;

/// The challenger. A fixture.
const CHALLENGER: u64 = 7;
/// A pledged county floor of $30 an hour.
const FLOOR_MICROS: i128 = 30_000_000;
/// The declaration's receipt, which enacts the pledge's rows.
const DECLARED_BY: [u8; 32] = [3; 32];

fn campaign(doors: u64, workplaces: Vec<OrganizerWorkplaceReach>) -> OrganizerCampaign {
    OrganizerCampaign {
        declared_period: 4,
        declared_by: DECLARED_BY,
        election_year: 2028,
        programme: OrganizerProgramme {
            county_pay_floor: Some(OrganizerRate {
                hourly_micros: FLOOR_MICROS,
            }),
            order_when_short: None,
            private_pay_floor: None,
        },
        candidacies: vec![OrganizerCandidacy {
            seat: 1,
            member: OrganizationMemberId::derive(CHALLENGER, [1; 32]),
            road: Road::WithoutAffiliation,
            filed_period: 10,
            receipt_id: [4; 32],
        }],
        members_to: OrganizerMemberHours::Workplaces,
        doors,
        workplaces,
    }
}

fn slates(
    config: &CountyReviewConfig,
    state: &CountyReviewState,
    campaign: &OrganizerCampaign,
    period: u64,
) -> Vec<Slate> {
    county_government::campaign_slate(
        &county_government_tests::terms(),
        config,
        &state.roster,
        &CampaignReach {
            organization: CHALLENGER,
            home_seat: 1,
            campaign,
            members: None,
        },
        period,
    )
    .expect("the campaign reads")
    .into_iter()
    .collect()
}

/// The households of the roster's positions in seat `seat`'s district, summed.
fn district_households(state: &CountyReviewState, seat: u16, crew: Option<u32>) -> u64 {
    let seats = county_government_tests::terms().terms.seats;
    state
        .roster
        .rows
        .iter()
        .filter(|row| crew.is_none() || row.key.crew == crew)
        .map(|row| {
            babylon_practice_contract::district_share(row.households, seats, seat)
                .expect("a district of the body")
        })
        .sum()
}

#[test]
fn a_campaign_that_filed_is_a_slate_at_its_count_and_its_doors_land_in_its_district() {
    let (config, state, facts) = county_government_tests::period(51);
    let doors = 5;
    let filed = campaign(doors, vec![]);
    let slates = slates(&config, &state, &filed, 51);
    let [taken] = slates.as_slice() else {
        panic!("one slate: {slates:?}");
    };
    assert_eq!(taken.organization, CHALLENGER);
    assert_eq!(taken.seats, vec![1]);
    assert_eq!(
        taken.programme,
        filed
            .programme
            .programme(*b"26163", 55, EventId(DECLARED_BY))
            .expect("the pledge"),
        "the pledge is in force two periods after the seating at 53"
    );
    assert!(taken.reach.rows.iter().all(|row| row.seat == 1));
    let reached: u64 = taken.reach.rows.iter().map(|row| row.households).sum();
    assert_eq!(reached, doors.min(district_households(&state, 1, None)));
    for row in &taken.reach.rows {
        let there = state
            .roster
            .rows
            .iter()
            .find(|roster| roster.key == row.key)
            .expect("a position of the roster");
        assert!(
            row.households
                <= babylon_practice_contract::district_share(there.households, 15, 1)
                    .expect("seat 1"),
            "no row reaches more than its district holds"
        );
    }
    let counted = county_government_tests::hold(
        &state,
        &config,
        &facts,
        &[Candidacy {
            organization: CHALLENGER,
            seat: 1,
            road: Road::WithoutAffiliation,
            filing: Filing::Filed { period: 10 },
        }],
        &slates,
    );
    assert!(
        counted
            .government
            .and_then(|government| government.waiting)
            .is_some_and(|waiting| {
                waiting.count.seats[0]
                    .slates
                    .iter()
                    .any(|slate| slate.organization == CHALLENGER)
            }),
        "the count takes the campaign's slate"
    );
}

#[test]
fn every_door_of_the_district_is_the_most_a_canvass_reaches() {
    let (config, state, _) = county_government_tests::period(51);
    let slates = slates(&config, &state, &campaign(u64::MAX / 2, vec![]), 51);
    let reached: u64 = slates[0].reach.rows.iter().map(|row| row.households).sum();
    assert_eq!(reached, district_households(&state, 1, None));
}

#[test]
fn a_workplaces_reach_falls_in_every_district_on_its_crews_positions() {
    let (config, state, _) = county_government_tests::period(51);
    let crew = &config.crews[0];
    let households: u64 = state
        .roster
        .rows
        .iter()
        .filter(|row| row.key.crew == Some(0))
        .map(|row| row.households)
        .sum();
    assert!(households > 0, "the fixture's crew has households");
    let filed = campaign(
        0,
        vec![OrganizerWorkplaceReach {
            workplace: OrganizerStrikeTerms {
                site_id: crew.site_id,
                unit_id: crew.unit_id,
            },
            households,
        }],
    );
    let slates = slates(&config, &state, &filed, 51);
    let rows = &slates[0].reach.rows;
    assert!(rows.iter().all(|row| row.key.crew == Some(0)));
    let reached: u64 = rows.iter().map(|row| row.households).sum();
    assert_eq!(reached, households, "every household of the crew knows it");
    for seat in 1..=15 {
        let in_district: u64 = rows
            .iter()
            .filter(|row| row.seat == seat)
            .map(|row| row.households)
            .sum();
        assert_eq!(in_district, district_households(&state, seat, Some(0)));
    }
}

#[test]
fn a_campaign_that_filed_for_nothing_or_is_not_counted_is_no_slate() {
    let (config, state, _) = county_government_tests::period(51);
    let mut unfiled = campaign(5, vec![]);
    unfiled.candidacies.clear();
    assert_eq!(slates(&config, &state, &unfiled, 51), vec![]);
    let filed = campaign(5, vec![]);
    assert_eq!(
        slates(&config, &state, &filed, 50),
        vec![],
        "before its count"
    );
    assert_eq!(
        slates(&config, &state, &filed, 103),
        vec![],
        "the count of 2032 is not the 2028 campaign's"
    );
    assert_eq!(
        county_government::campaign_slates(
            Some(&county_government_tests::terms()),
            &config,
            &state.roster,
            None,
            51
        )
        .expect("no organizer"),
        vec![],
        "a game without an organizer files nothing"
    );
}
