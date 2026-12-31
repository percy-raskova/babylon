//! How the organization grows (ADR363, the Director's rulings of 2026-12-15).
//!
//! R1, "an organizing demand counts": a contact made at a county workplace the organization has
//! investigated declares a demand of one step of pay there. A slice there weighs a year of that
//! step on its own hours as what membership would bring, before any call. The demand stops
//! counting when a call is put there and a year after the organization's last contact there.
//!
//! R2, "members organize members": each member household of a slice gives the Designed contact
//! hours at its own workplace each period; the hours reach households of its fellow workers
//! there, which are invited as slices by the exact split, without readiness. The hours are
//! counted exactly, and the slices that gave them are named for City PD.

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    Detention, ForceKind, MemberSlice, MembershipDecision, OrganizationDetentions,
    OrganizationMemberId, OrganizationPoolFacts, OrganizationSliceFacts, OrganizationWorkplace,
    OrganizerChoice, OrganizerConfig, OrganizerCountyWorkplace, OrganizerInquiry,
    OrganizerMemberContactHours, OrganizerOrganizingDemand, OrganizerPeriodJournal, OrganizerState,
    OrganizerStrikeTerms, ResolvedOrganizerPeriod,
};

use super::slices::{HOURS_PER_WORKER, LARGE, PAY_A_HOUSEHOLD, SMALL};
use super::{agitation, organization, slices, support};

/// The county workplace the organization investigates and organizes at.
pub(super) const THERE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x33; 32],
    unit_id: [0x34; 32],
};

/// A step of pay at the national figures on a rate of $20 an hour: 50 cents.
const STEP_MICROS: i128 = 500_000;

/// The groups paid a wage at `THERE`: five thousand workers and a thousand.
pub(super) const POOLS: [OrganizationPoolFacts; 2] = [
    OrganizationPoolFacts {
        household: LARGE,
        site_id: THERE.site_id,
        unit_id: THERE.unit_id,
        workers: 5_000,
        hours_per_worker: HOURS_PER_WORKER,
    },
    OrganizationPoolFacts {
        household: SMALL,
        site_id: THERE.site_id,
        unit_id: THERE.unit_id,
        workers: 1_000,
        hours_per_worker: HOURS_PER_WORKER,
    },
];

/// The agitating dues campaign with `THERE` on its county list, whose member households give
/// `contact_hours` a period, two hours reaching one household.
pub(super) fn config(contact_hours: u64) -> OrganizerConfig {
    let mut config = slices::config();
    config.county_workplaces = vec![OrganizerCountyWorkplace {
        workplace: THERE,
        label: "Wayne County: business_services (3)".to_owned(),
    }];
    let terms = config.organization.as_mut().expect("the book's terms");
    terms.member_contact_hours = contact_hours;
    terms.member_contact_cost_hours = if contact_hours == 0 { 0 } else { 2 };
    practice_contract::validate_organizer_config(&config).expect("a valid campaign");
    config
}

const fn slice_there(households: u64, invited_period: u64) -> MemberSlice {
    MemberSlice {
        site_id: THERE.site_id,
        unit_id: THERE.unit_id,
        households,
        invited_period,
        apart: None,
    }
}

fn member(household: [u8; 32], slice: &MemberSlice) -> OrganizationMemberId {
    OrganizationMemberId::derive_slice(organization::ORGANIZATION, household, slice)
}

/// What a period's receipts show of one slice at work for `households` households' pay, with no
/// call standing: the step of pay an organizing demand asks, and `free` hours for contacts.
fn at_work(household: [u8; 32], slice: &MemberSlice, free: u64) -> OrganizationSliceFacts {
    OrganizationSliceFacts {
        member: member(household, slice),
        pay_per_period_micros: i128::from(slice.households) * PAY_A_HOUSEHOLD,
        offered: None,
        asked_rise_micros_per_hour: None,
        demand_step_micros_per_hour: Some(STEP_MICROS),
        off_the_job: None,
        contact_free_hours: free,
    }
}

const AGITATE: OrganizerChoice = OrganizerChoice::Agitate {
    site: agitation::HEXAGON,
};

/// One period of `choice` with `facts` shown of the slices and the groups at `THERE`.
fn period(
    config: &OrganizerConfig,
    state: &OrganizerState,
    journal: &mut OrganizerPeriodJournal,
    choice: OrganizerChoice,
    facts: &[OrganizationSliceFacts],
) -> ResolvedOrganizerPeriod {
    slices::period_at(
        config,
        state,
        journal,
        Some(&slices::choose(config, state, choice)),
        &OrganizationWorkplace {
            pools: &POOLS,
            slices: facts,
            strike_pay: &[],
            walked_out: &[],
            care: &[],
        },
    )
}

/// Periods 1 to 4: the organizer investigates `THERE` where `investigates` (and holds otherwise),
/// agitates twice at the campaign's hex and organizes at `THERE` with six units of readiness,
/// which invite five households of the large group and one of the small.
fn organized(
    config: &OrganizerConfig,
    investigates: bool,
) -> (ResolvedOrganizerPeriod, OrganizerPeriodJournal) {
    let opening = practice_contract::initial_organizer_state(config).expect("opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let first = if investigates {
        OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(THERE))
    } else {
        OrganizerChoice::PauseStanding
    };
    let one = period(config, &opening, &mut journal, first, &[]);
    let two = period(config, &one.state, &mut journal, AGITATE, &[]);
    let three = period(config, &two.state, &mut journal, AGITATE, &[]);
    let four = period(
        config,
        &three.state,
        &mut journal,
        OrganizerChoice::OrganizeAt { workplace: THERE },
        &[],
    );
    assert_eq!(
        slices::invitations(&four),
        vec![
            (LARGE, Some(slice_there(5, 4))),
            (SMALL, Some(slice_there(1, 4))),
        ]
    );
    (four, journal)
}

fn demands(resolved: &ResolvedOrganizerPeriod) -> Vec<OrganizerOrganizingDemand> {
    resolved
        .state
        .organization
        .as_ref()
        .expect("the book")
        .organizing_demands
        .clone()
}

fn decisions(resolved: &ResolvedOrganizerPeriod) -> Vec<([u8; 32], MembershipDecision)> {
    resolved
        .journal
        .meeting
        .as_ref()
        .expect("met")
        .membership
        .iter()
        .map(|row| (row.household, row.decision))
        .collect()
}

/// The facts of the two slices invited in period 4, at work, each with `free` hours for contacts.
pub(super) fn both(free: u64) -> [OrganizationSliceFacts; 2] {
    [
        at_work(LARGE, &slice_there(5, 4), free),
        at_work(SMALL, &slice_there(1, 4), free),
    ]
}

/// The Director's ruling of 2026-12-15, "an organizing demand counts": at a workplace the
/// organization has investigated, the one-step raise it is organizing for counts as what joining
/// brings, before any call. Five households at 160 hours and 50 cents a step are $5,200 a year
/// against $3,900 of dues (two percent of $15,000, thirteen times); one household's $1,040
/// against $780. So both slices join, and the organization has brought them nothing yet.
#[test]
fn an_organizing_demand_at_an_investigated_workplace_lets_a_slice_join_before_any_call() {
    let config = config(0);
    let (four, mut journal) = organized(&config, true);
    assert_eq!(
        demands(&four),
        vec![OrganizerOrganizingDemand {
            workplace: THERE,
            period: 4,
        }],
        "the contact at an investigated workplace declares the demand"
    );
    let five = period(
        &config,
        &four.state,
        &mut journal,
        OrganizerChoice::PauseStanding,
        &both(0),
    );
    assert_eq!(
        decisions(&five),
        vec![
            (LARGE, MembershipDecision::Join),
            (SMALL, MembershipDecision::Join),
        ]
    );
    assert!(
        five.journal
            .meeting
            .as_ref()
            .expect("met")
            .membership
            .iter()
            .all(|row| row.brought_micros == 0),
        "a demand is offered, never brought"
    );
    let view = practice_contract::organizer_view(
        &config,
        &five.state,
        &journal,
        config.controlled_actor_id,
    )
    .expect("the organizer sees its campaign");
    assert_eq!(view.organizing_demands, demands(&five));
}

/// A contact at a workplace the organization has not investigated declares nothing: it does not
/// know the pay there to demand a step of. Its slices weigh nothing against a year of dues and
/// decline, as before the ruling.
#[test]
fn a_contact_at_a_workplace_not_investigated_declares_no_demand() {
    let config = config(0);
    let (four, mut journal) = organized(&config, false);
    assert_eq!(demands(&four), vec![]);
    let five = period(
        &config,
        &four.state,
        &mut journal,
        OrganizerChoice::PauseStanding,
        &both(0),
    );
    assert_eq!(
        decisions(&five),
        vec![
            (LARGE, MembershipDecision::Decline),
            (SMALL, MembershipDecision::Decline),
        ]
    );
}

/// A member slice counts the demand as it counted it to join, while it stands: for the year after
/// the organization's last contact at the workplace. The contact of period 4 counts in the
/// thirteen weighings of periods 5 to 17. In period 18 nothing outweighs a year of dues, and the
/// slices leave. A contact there in period 10 would have made it stand to period 23.
#[test]
fn the_demand_stands_for_a_year_after_the_last_contact_there() {
    let config = config(0);
    let (four, mut journal) = organized(&config, true);
    let mut state = four.state;
    let mut renewed = None;
    for at in 5..=17 {
        let resolved = period(
            &config,
            &state,
            &mut journal,
            OrganizerChoice::PauseStanding,
            &both(0),
        );
        let expected = if at == 5 {
            MembershipDecision::Join
        } else {
            MembershipDecision::Stay
        };
        assert!(
            decisions(&resolved)
                .iter()
                .all(|(_, decision)| *decision == expected),
            "period {at}: {:?}",
            decisions(&resolved)
        );
        assert_eq!(demands(&resolved).is_empty(), at == 17, "period {at}");
        if at == 9 {
            renewed = Some((resolved.state.clone(), journal.clone()));
        }
        state = resolved.state;
    }
    let lapsed = period(
        &config,
        &state,
        &mut journal,
        OrganizerChoice::PauseStanding,
        &both(0),
    );
    assert!(decisions(&lapsed)
        .iter()
        .all(|(_, decision)| *decision == MembershipDecision::Leave));

    // A contact there in period 10 is the organization organizing there again: the year runs
    // from it.
    let (state, mut journal) = renewed.expect("the state after period 9");
    let ten = period(
        &config,
        &state,
        &mut journal,
        OrganizerChoice::OrganizeAt { workplace: THERE },
        &both(0),
    );
    assert_eq!(
        demands(&ten),
        vec![OrganizerOrganizingDemand {
            workplace: THERE,
            period: 10,
        }]
    );
}

/// The demand stops counting when a call is put at its workplace: from then the call's own ask is
/// what membership would bring (ADR348 R10), and once the call ends no demand stands there until
/// the organization organizes there again. Here the receipts show no ask (the call is not yet
/// priced), so nothing counts and the slices leave.
#[test]
fn the_demand_ends_when_a_call_is_put_at_its_workplace() {
    let config = config(0);
    let (four, mut journal) = organized(&config, true);
    // The organizer agitates while the slices join, so the hex holds readiness for a call.
    let five = period(&config, &four.state, &mut journal, AGITATE, &both(0));
    assert_eq!(demands(&five).len(), 1);
    let six = period(
        &config,
        &five.state,
        &mut journal,
        OrganizerChoice::CallStrike {
            asked_steps: 1,
            workplace: Some(THERE),
        },
        &both(0),
    );
    assert!(
        six.state.strike_call.is_some(),
        "the call stands at the workplace"
    );
    assert!(
        demands(&six).is_empty(),
        "the call takes the demand's place"
    );
    assert!(
        decisions(&six)
            .iter()
            .all(|(_, decision)| *decision == MembershipDecision::Leave),
        "the demand does not count beside a call: {:?}",
        decisions(&six)
    );
}

fn contacts(resolved: &ResolvedOrganizerPeriod) -> Vec<(u64, Vec<OrganizerMemberContactHours>)> {
    resolved
        .journal
        .meeting
        .as_ref()
        .expect("met")
        .member_contacts
        .iter()
        .map(|row| {
            assert_eq!(row.workplace, THERE);
            (row.households_reached, row.hours.clone())
        })
        .collect()
}

/// Periods 1 to 5 of a campaign whose member households give an hour a period: the two slices
/// invited in period 4 join in period 5.
pub(super) fn joined(
    config: &OrganizerConfig,
) -> (ResolvedOrganizerPeriod, OrganizerPeriodJournal) {
    let (four, mut journal) = organized(config, true);
    let five = period(
        config,
        &four.state,
        &mut journal,
        OrganizerChoice::PauseStanding,
        &both(40),
    );
    assert_eq!(
        decisions(&five),
        vec![
            (LARGE, MembershipDecision::Join),
            (SMALL, MembershipDecision::Join),
        ]
    );
    (five, journal)
}

fn hours_of(household: [u8; 32], households: u64, hours: u64) -> OrganizerMemberContactHours {
    OrganizerMemberContactHours {
        member: member(household, &slice_there(households, 4)),
        household,
        hours,
    }
}

/// The givers of a period in member order, as the meeting writes them.
fn in_member_order(mut rows: Vec<OrganizerMemberContactHours>) -> Vec<OrganizerMemberContactHours> {
    rows.sort_by_key(|row| row.member);
    rows
}

/// The Director's ruling of 2026-12-15, "members organize members": the six member households at
/// the workplace give an hour each in period 6, the period after they joined. Two hours reach one
/// household, so six hours reach three households of their fellow workers: two of the large
/// group and one of the small, by the exact split over the 4,995 and 999 workers there who are
/// not members. No readiness is spent, and the period they joined in they gave nothing.
#[test]
fn member_households_give_contact_hours_that_reach_their_fellow_workers() {
    let config = config(1);
    let (five, mut journal) = joined(&config);
    assert!(
        contacts(&five).is_empty(),
        "a slice gives no hours in the period it joins"
    );
    assert_eq!(slices::invitations(&five), vec![]);
    let readiness = slices::workplace_readiness(&config, &five.state);
    let six = period(
        &config,
        &five.state,
        &mut journal,
        OrganizerChoice::PauseStanding,
        &both(40),
    );
    assert_eq!(
        contacts(&six),
        vec![(
            3,
            in_member_order(vec![hours_of(LARGE, 5, 5), hours_of(SMALL, 1, 1)])
        )]
    );
    assert_eq!(
        slices::invitations(&six),
        vec![
            (LARGE, Some(slice_there(2, 6))),
            (SMALL, Some(slice_there(1, 6))),
        ]
    );
    let meeting = six.journal.meeting.as_ref().expect("met");
    let made = &meeting.member_contacts[0];
    assert!(
        meeting
            .invitations
            .iter()
            .all(|row| row.reached_by == made.receipt_id),
        "the invitations name the members' contacts"
    );
    // Faded from the stock period 5 left, never spent.
    let mut faded = five.state.agitation.clone().expect("the stock");
    faded.fade();
    assert_eq!(
        slices::workplace_readiness(&config, &six.state),
        faded.units(
            agitation::cell(agitation::HEXAGON),
            agitation::class(&config)
        ),
        "the members' contacts spend no readiness (it held {readiness} before the fade)"
    );
    // Each slice that gave hours is named by the meeting's receipt, for City PD's file.
    let book = six.state.organization.as_ref().expect("the book");
    for giver in &made.hours {
        assert!(book
            .roster
            .member(giver.member)
            .expect("a member")
            .named_by
            .contains(&meeting.receipt_id));
    }
}

/// The hours are counted exactly. Only whole contacts are made, and only their hours are taken,
/// in member order: five hours make two contacts and take four. A slice gives no more than its
/// households' free hours: with three free the large slice gives three, and with the small
/// slice's one that is four hours and two contacts.
#[test]
fn only_the_hours_of_whole_contacts_are_taken_and_never_more_than_the_free_hours() {
    let config = config(1);
    let (five, journal) = joined(&config);
    let large = at_work(LARGE, &slice_there(5, 4), 40);
    let small = at_work(SMALL, &slice_there(1, 4), 40);

    // The small slice has no free hour: the large slice's five hours make two contacts.
    let mut kept = journal.clone();
    let alone = period(
        &config,
        &five.state,
        &mut kept,
        OrganizerChoice::PauseStanding,
        &[
            large,
            OrganizationSliceFacts {
                off_the_job: None,
                contact_free_hours: 0,
                ..small
            },
        ],
    );
    assert_eq!(contacts(&alone), vec![(2, vec![hours_of(LARGE, 5, 4)])]);

    let mut kept = journal.clone();
    let short = period(
        &config,
        &five.state,
        &mut kept,
        OrganizerChoice::PauseStanding,
        &[
            OrganizationSliceFacts {
                off_the_job: None,
                contact_free_hours: 3,
                ..large
            },
            small,
        ],
    );
    assert_eq!(
        contacts(&short),
        vec![(
            2,
            in_member_order(vec![hours_of(LARGE, 5, 3), hours_of(SMALL, 1, 1)])
        )]
    );

    // A campaign whose members give no hours reaches no one through them.
    let quiet = self::config(0);
    let (five, mut journal) = joined(&quiet);
    let six = period(
        &quiet,
        &five.state,
        &mut journal,
        OrganizerChoice::PauseStanding,
        &both(40),
    );
    assert!(contacts(&six).is_empty() && slices::invitations(&six).is_empty());
}

/// A slice City PD holds gives no hours (ADR344 R1): with the large slice held in period 6, the
/// small slice's one hour makes no contact.
#[test]
fn a_held_slice_gives_no_contact_hours() {
    let config = config(1);
    let (five, journal) = joined(&config);
    let held = [Detention {
        participant_id: member(LARGE, &slice_there(5, 4)).to_bytes(),
        organization_id: organization::ORGANIZATION,
        from_period: 6,
        periods: 2,
        supported_at: None,
        force: None,
    }];
    let accepted = slices::choose(&config, &five.state, OrganizerChoice::PauseStanding);
    let resources = organization::resources(&config, 6);
    let practice = practice_contract::resolve_organizer_period_with_time(
        &config,
        &five.state,
        &support::facts(6, 160),
        Some(&accepted),
        &resources,
        practice_contract::OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the practice of the period resolves");
    let six = practice_contract::resolve_organization_period(
        &config,
        &five.state,
        &journal,
        Some(&accepted),
        practice,
        &resources,
        &[],
        &OrganizationWorkplace {
            pools: &POOLS,
            slices: &both(40),
            strike_pay: &[],
            walked_out: &[],
            care: &[],
        },
        &OrganizationDetentions {
            in_force: &held,
            taken_in_fights: &[],
            support_hourly_micros: 0,
            state_support_hourly_micros: None,
            support_funds_micros: 0,
        },
        &[],
    )
    .expect("the organization's period resolves");
    assert_eq!(contacts(&six), vec![]);
    assert_eq!(slices::invitations(&six), vec![]);
}

/// The organization's period 6 of the joined campaign with the large slice held from period 6
/// by `force`, City PD's support at `city_hourly` and the state force's at `state_hourly`.
fn with_the_large_slice_held(
    force: Option<ForceKind>,
    city_hourly: i128,
    state_hourly: Option<i128>,
) -> (OrganizerState, ResolvedOrganizerPeriod) {
    let config = config(1);
    let (five, journal) = joined(&config);
    let held = [Detention {
        participant_id: member(LARGE, &slice_there(5, 4)).to_bytes(),
        organization_id: organization::ORGANIZATION,
        from_period: 6,
        periods: 2,
        supported_at: None,
        force,
    }];
    let accepted = slices::choose(&config, &five.state, OrganizerChoice::PauseStanding);
    let resources = organization::resources(&config, 6);
    let practice = practice_contract::resolve_organizer_period_with_time(
        &config,
        &five.state,
        &support::facts(6, 160),
        Some(&accepted),
        &resources,
        practice_contract::OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the practice of the period resolves");
    let six = practice_contract::resolve_organization_period(
        &config,
        &five.state,
        &journal,
        Some(&accepted),
        practice,
        &resources,
        &[],
        &OrganizationWorkplace {
            pools: &POOLS,
            slices: &both(40),
            strike_pay: &[],
            walked_out: &[],
            care: &[],
        },
        &OrganizationDetentions {
            in_force: &held,
            taken_in_fights: &[],
            support_hourly_micros: city_hourly,
            state_support_hourly_micros: state_hourly,
            support_funds_micros: 0,
        },
        &[],
    )
    .expect("the organization's period resolves");
    (five.state, six)
}

/// A held slice is bailed per household (the Director's ruling of 2026-12-16): each of its five
/// households at the hours a household that joins whole gives, at the going wage of the force
/// that holds it, as a whole member's bail is its own hours at that wage. A federal detention
/// still allows none.
#[test]
fn a_held_slice_is_bailed_at_each_of_its_households_hours() {
    let city = 5_000_000;
    let state = 7_000_000;
    let (opening, _) = with_the_large_slice_held(None, city, Some(state));
    let cap = opening
        .organization
        .as_ref()
        .expect("the book")
        .roster
        .hours_cap();
    assert!(cap > 0, "a household that joins whole gives hours");
    let price = |force| -> i128 {
        let (_, six) = with_the_large_slice_held(force, city, Some(state));
        let book = six.state.organization.as_ref().expect("the book");
        let [item] = book.detentions.as_slice() else {
            panic!("the slice's detention comes to the next meeting");
        };
        assert_eq!(item.meeting_period, 7);
        assert_eq!(contacts(&six), vec![], "the held slice makes no contact");
        item.support_micros
    };
    let hours = i128::from(5 * cap);
    assert_eq!(
        price(None),
        city * hours,
        "City PD's price on each household"
    );
    assert_eq!(
        price(Some(ForceKind::StatePolice)),
        state * hours,
        "the state force's own price on each household"
    );
    assert_eq!(price(Some(ForceKind::Federal)), 0, "no federal bail");
}
