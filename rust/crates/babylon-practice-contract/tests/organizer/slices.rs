//! Slices of a workplace's household groups (ADR348): readiness reaches a few households of each
//! group paid a wage at the organization's workplace, and each group's are invited as one slice;
//! a slice weighs a year of the dues the close takes, two percent of its pay, against what
//! membership brings it; a member slice gives no practice hours; a strike names the slices that walk out.

use babylon_kernel::clock::TICKS_PER_YEAR;
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    BenefitKind, MemberRole, MemberSlice, MembershipBenefit, MembershipDecision,
    OrganizationBrought, OrganizationContract, OrganizationDetentions, OrganizationMember,
    OrganizationMemberId, OrganizationPoolFacts, OrganizationSliceFacts, OrganizationWorkplace,
    OrganizerChoice, OrganizerCommitment, OrganizerConfig, OrganizerDuesTerms,
    OrganizerLeaverNotice, OrganizerMaterialSupport, OrganizerOutcome, OrganizerPeriodJournal,
    OrganizerPeriodTimeResources, OrganizerRefusal, OrganizerSliceNotice, OrganizerState,
    OrganizerStrikeCall, OrganizerStrikeTerms, ResolvedOrganizerPeriod,
};

use super::{agitation, aid, organization, support};

const ORGANIZATION: u64 = organization::ORGANIZATION;
pub(super) const SITE: [u8; 32] = [21; 32];
pub(super) const UNIT: [u8; 32] = [22; 32];
/// The workplace's large household group: five thousand workers.
pub(super) const LARGE: [u8; 32] = [0xa1; 32];
/// A smaller group at the same workplace: a thousand workers.
pub(super) const SMALL: [u8; 32] = [0xb2; 32];
pub(super) const HOURS_PER_WORKER: u64 = 160;
const DUES_BPS: u16 = 200;
/// A worker household's pay of a period at the workplace, net of the wage tax.
pub(super) const PAY_A_HOUSEHOLD: i128 = 3_000_000_000;

/// A year of the dues the close takes on `pay` of a period: two percent of it, thirteen times.
pub(super) const fn year_of_dues(pay: i128) -> i128 {
    pay * DUES_BPS as i128 / 10_000 * TICKS_PER_YEAR as i128
}

/// The agitating campaign with an organization book, a strike site and dues of two percent.
pub(super) fn config() -> OrganizerConfig {
    let mut config = agitation::agitating();
    config.organization = Some(organization::terms());
    config.strike = Some(OrganizerStrikeTerms {
        site_id: SITE,
        unit_id: UNIT,
    });
    config.dues = Some(OrganizerDuesTerms {
        share_bps: DUES_BPS,
    });
    practice_contract::validate_organizer_config(&config)
        .expect("the fixture agitates, keeps a book and takes dues at its strike site");
    config
}

fn pool(household: [u8; 32], workers: u64) -> OrganizationPoolFacts {
    OrganizationPoolFacts {
        household,
        site_id: SITE,
        unit_id: UNIT,
        workers,
        hours_per_worker: HOURS_PER_WORKER,
    }
}

const POOLS: [OrganizationPoolFacts; 2] = [
    OrganizationPoolFacts {
        household: LARGE,
        site_id: SITE,
        unit_id: UNIT,
        workers: 5_000,
        hours_per_worker: HOURS_PER_WORKER,
    },
    OrganizationPoolFacts {
        household: SMALL,
        site_id: SITE,
        unit_id: UNIT,
        workers: 1_000,
        hours_per_worker: HOURS_PER_WORKER,
    },
];

fn slice(households: u64, invited_period: u64) -> MemberSlice {
    MemberSlice {
        site_id: SITE,
        unit_id: UNIT,
        households,
        invited_period,
        apart: None,
    }
}

pub(super) fn slice_id(household: [u8; 32], slice: &MemberSlice) -> OrganizationMemberId {
    OrganizationMemberId::derive_slice(ORGANIZATION, household, slice)
}

fn resources(config: &OrganizerConfig, period: u64) -> OrganizerPeriodTimeResources {
    organization::resources(config, period)
}

/// One period with what its receipts show of the workplace.
pub(super) fn period_at(
    config: &OrganizerConfig,
    opening: &OrganizerState,
    journal: &mut OrganizerPeriodJournal,
    accepted: Option<&OrganizerCommitment>,
    workplace: &OrganizationWorkplace<'_>,
) -> ResolvedOrganizerPeriod {
    let next = opening.period + 1;
    let resources = resources(config, next);
    let practice = practice_contract::resolve_organizer_period_with_time(
        config,
        opening,
        &support::facts(next, 160),
        accepted,
        &resources,
        OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the practice of the period resolves");
    let resolved = practice_contract::resolve_organization_period(
        config,
        opening,
        journal,
        accepted,
        practice,
        &resources,
        &[],
        workplace,
        &OrganizationDetentions::none(),
        &[],
    )
    .expect("the organization's period resolves");
    journal
        .append(resolved.journal.clone())
        .expect("the period extends the journal");
    resolved
}

pub(super) fn choose(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> OrganizerCommitment {
    organization::accept(config, state, choice)
}

/// Agitate at the workplace in periods 1 and 2, then reinforce its contact in period 3 with the
/// workplace's groups shown. Returns period 3 and the journal.
fn contact_at_a_ready_workplace(
    config: &OrganizerConfig,
) -> (ResolvedOrganizerPeriod, OrganizerPeriodJournal) {
    let opening = practice_contract::initial_organizer_state(config).expect("opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let agitate = OrganizerChoice::Agitate {
        site: agitation::HEXAGON,
    };
    let quiet = OrganizationWorkplace::none();
    let first = period_at(
        config,
        &opening,
        &mut journal,
        Some(&choose(config, &opening, agitate)),
        &quiet,
    );
    let second = period_at(
        config,
        &first.state,
        &mut journal,
        Some(&choose(config, &first.state, agitate)),
        &quiet,
    );
    let shown = OrganizationWorkplace {
        pools: &POOLS,
        ..OrganizationWorkplace::none()
    };
    let third = period_at(
        config,
        &second.state,
        &mut journal,
        Some(&choose(config, &second.state, OrganizerChoice::Reinforce)),
        &shown,
    );
    (third, journal)
}

pub(super) fn invitations(
    resolved: &ResolvedOrganizerPeriod,
) -> Vec<([u8; 32], Option<MemberSlice>)> {
    resolved
        .state
        .organization
        .as_ref()
        .expect("the book")
        .pending_invitations
        .iter()
        .map(|row| (row.household, row.slice))
        .collect()
}

pub(super) fn workplace_readiness(config: &OrganizerConfig, state: &OrganizerState) -> u32 {
    state
        .agitation
        .as_ref()
        .expect("the campaign keeps a stock of readiness")
        .units(
            agitation::cell(agitation::HEXAGON),
            agitation::class(config),
        )
}

#[test]
fn a_ready_workplace_invites_a_few_households_of_each_group_there_as_one_slice_each() {
    let config = config();
    let (third, _) = contact_at_a_ready_workplace(&config);
    // Four units, faded to three and raised to seven, faded to six before the contact. The
    // contact reached the partner's household; three bound households took a unit each; the
    // three left went to the workplace's groups by their workers, 5,000 and 1,000: two and one.
    assert_eq!(
        invitations(&third),
        vec![
            (LARGE, Some(slice(2, 3))),
            (SMALL, Some(slice(1, 3))),
            (organization::household(202), None),
            (organization::household(203), None),
            (organization::household(204), None),
            (organization::household(205), None),
        ]
    );
    assert_eq!(workplace_readiness(&config, &third.state), 0);
    let contact = third
        .journal
        .receipts
        .iter()
        .find(|row| row.outcome == OrganizerOutcome::ContactCompleted)
        .expect("the contact completed");
    assert!(third
        .journal
        .meeting
        .as_ref()
        .expect("met")
        .invitations
        .iter()
        .all(|row| row.reached_by == contact.receipt_id));
}

#[test]
fn a_campaign_that_shows_no_workplace_group_invites_no_slice() {
    let config = config();
    let opening = practice_contract::initial_organizer_state(&config).expect("opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let quiet = OrganizationWorkplace::none();
    let agitate = OrganizerChoice::Agitate {
        site: agitation::HEXAGON,
    };
    let first = period_at(
        &config,
        &opening,
        &mut journal,
        Some(&choose(&config, &opening, agitate)),
        &quiet,
    );
    let second = period_at(
        &config,
        &first.state,
        &mut journal,
        Some(&choose(&config, &first.state, agitate)),
        &quiet,
    );
    let third = period_at(
        &config,
        &second.state,
        &mut journal,
        Some(&choose(&config, &second.state, OrganizerChoice::Reinforce)),
        &quiet,
    );
    assert!(invitations(&third).iter().all(|(_, slice)| slice.is_none()));
    assert_eq!(
        workplace_readiness(&config, &third.state),
        3,
        "the units no household took stay at the hex"
    );
}

/// What the receipts of period 4 show of the two invited slices.
fn invited_facts(
    large_pay: i128,
    large_offer: Option<i128>,
    small_offer: Option<i128>,
) -> [OrganizationSliceFacts; 2] {
    let offer = |money: Option<i128>, receipt: u8| {
        money.map(|money_micros| MembershipBenefit {
            source_receipt: [receipt; 32],
            period: 5,
            kind: BenefitKind::StrikePay,
            money_micros,
        })
    };
    [
        OrganizationSliceFacts {
            member: slice_id(LARGE, &slice(2, 3)),
            pay_per_period_micros: large_pay,
            offered: offer(large_offer, 0x71),
            asked_rise_micros_per_hour: None,
            demand_step_micros_per_hour: None,
            off_the_job: None,
            contact_free_hours: 0,
        },
        OrganizationSliceFacts {
            member: slice_id(SMALL, &slice(1, 3)),
            pay_per_period_micros: PAY_A_HOUSEHOLD,
            offered: offer(small_offer, 0x72),
            asked_rise_micros_per_hour: None,
            demand_step_micros_per_hour: None,
            off_the_job: None,
            contact_free_hours: 0,
        },
    ]
}

/// Period 4 after the contact at a ready workplace: the invited slices weigh with `facts`.
fn the_slices_decide(
    config: &OrganizerConfig,
    third: &ResolvedOrganizerPeriod,
    journal: &mut OrganizerPeriodJournal,
    facts: &[OrganizationSliceFacts],
) -> ResolvedOrganizerPeriod {
    let workplace = OrganizationWorkplace {
        pools: &POOLS,
        slices: facts,
        strike_pay: &[],
        walked_out: &[],
        care: &[],
    };
    period_at(
        config,
        &third.state,
        journal,
        Some(&choose(
            config,
            &third.state,
            OrganizerChoice::PauseStanding,
        )),
        &workplace,
    )
}

#[test]
fn an_invited_slice_joins_when_its_strike_pay_is_more_than_a_year_of_its_dues() {
    let config = config();
    let (third, mut journal) = contact_at_a_ready_workplace(&config);
    let large_pay = 2 * PAY_A_HOUSEHOLD;
    let facts = invited_facts(
        large_pay,
        Some(year_of_dues(large_pay) + 1),
        Some(year_of_dues(PAY_A_HOUSEHOLD)),
    );
    let fourth = the_slices_decide(&config, &third, &mut journal, &facts);
    let receipt = fourth.journal.meeting.as_ref().expect("met");
    let decided: Vec<_> = receipt
        .membership
        .iter()
        .map(|row| (row.household, row.slice, row.decision))
        .collect();
    assert_eq!(
        decided,
        vec![
            (LARGE, Some(slice(2, 3)), MembershipDecision::Join),
            (SMALL, Some(slice(1, 3)), MembershipDecision::Decline),
        ],
        "the larger offer is one micro more than a year of dues; the smaller is equal to it, \
         and the bound households have no receipts, so their invitations lapse"
    );
    let book = fourth.state.organization.as_ref().expect("the book");
    let joined = book
        .roster
        .member(slice_id(LARGE, &slice(2, 3)))
        .expect("the slice joined");
    assert_eq!(joined.household, LARGE);
    assert_eq!(joined.slice, Some(slice(2, 3)));
    assert_eq!(joined.role, MemberRole::Supporter);
    assert_eq!(joined.available_hours, 0);
    assert_eq!(joined.joined_period, 4);
    assert!(book.roster.member(slice_id(SMALL, &slice(1, 3))).is_none());
    assert_eq!(
        book.roster.shares(),
        Some([((LARGE, SITE, UNIT), 2)].into_iter().collect())
    );
    let view = practice_contract::organizer_view(
        &config,
        &fourth.state,
        &journal,
        config.controlled_actor_id,
    )
    .expect("the view of the period");
    let notice = view.meeting.expect("the meeting's notice");
    assert_eq!(notice.member_count, 2);
    assert_eq!(
        notice.slices,
        vec![OrganizerSliceNotice {
            member: slice_id(LARGE, &slice(2, 3)),
            household: LARGE,
            site_id: SITE,
            unit_id: UNIT,
            households: 2,
            joined_period: 4,
        }],
        "the player sees the slice by its households"
    );
}

#[test]
fn an_invited_slice_with_nothing_offered_declines_a_year_of_its_dues() {
    let config = config();
    let (third, mut journal) = contact_at_a_ready_workplace(&config);
    let fourth = the_slices_decide(
        &config,
        &third,
        &mut journal,
        &invited_facts(2 * PAY_A_HOUSEHOLD, None, None),
    );
    let receipt = fourth.journal.meeting.as_ref().expect("met");
    assert!(receipt
        .membership
        .iter()
        .all(|row| row.decision == MembershipDecision::Decline));
    assert_eq!(
        fourth
            .state
            .organization
            .as_ref()
            .expect("the book")
            .roster
            .len(),
        1,
        "the organizer alone"
    );
}

#[test]
fn a_contract_the_organization_won_brings_its_rise_on_a_slices_own_hours() {
    let config = config();
    let (mut third, mut journal) = contact_at_a_ready_workplace(&config);
    // The won rate has held from period 2: a dollar an hour on the slice's 2 * 160 hours, in
    // periods 2 and 3 of the last year, is $640; a year of dues on $1,000 of pay is $260.
    let pay = 1_000_000_000;
    let book = third.state.organization.as_mut().expect("the book");
    book.contracts = vec![OrganizationContract::won(SITE, UNIT, 2, 1_000_000).expect("a term")];
    practice_contract::validate_organizer_pair(&config, &third.state)
        .expect("a book with a won contract is valid");
    let mut facts = invited_facts(pay, None, None);
    facts[1].pay_per_period_micros = 3_000_000_000;
    let fourth = the_slices_decide(&config, &third, &mut journal, &facts);
    let receipt = fourth.journal.meeting.as_ref().expect("met");
    let large = receipt
        .membership
        .iter()
        .find(|row| row.household == LARGE)
        .expect("the large slice decided");
    assert_eq!(large.decision, MembershipDecision::Join);
    assert_eq!(large.brought_micros, 640_000_000);
    let small = receipt
        .membership
        .iter()
        .find(|row| row.household == SMALL)
        .expect("the small slice decided");
    assert_eq!(
        (small.decision, small.brought_micros),
        (MembershipDecision::Decline, 320_000_000),
        "one household's $320 is less than a year of dues on $3,000 of pay, $780"
    );
}

/// A step of pay at the national figures on a rate of $20 an hour: 250 basis points of it, 50
/// cents.
const STEP_MICROS: i128 = 500_000;

/// What each invited slice decides in period 4 with dues of `dues_bps` of its pay, while a call
/// asking `steps` steps stands at its workplace (none for no call), and what the slices were
/// brought. Each holds the pay of two households and one, $6,000 and $3,000 a period.
fn decided_with_a_call(
    dues_bps: u16,
    steps: Option<i128>,
) -> Vec<([u8; 32], MembershipDecision, i128)> {
    let mut config = config();
    config.dues = Some(OrganizerDuesTerms {
        share_bps: dues_bps,
    });
    let (third, mut journal) = contact_at_a_ready_workplace(&config);
    let mut facts = invited_facts(2 * PAY_A_HOUSEHOLD, None, None);
    for row in &mut facts {
        row.asked_rise_micros_per_hour = steps.map(|steps| steps * STEP_MICROS);
    }
    let fourth = the_slices_decide(&config, &third, &mut journal, &facts);
    fourth
        .journal
        .meeting
        .as_ref()
        .expect("met")
        .membership
        .iter()
        .filter(|row| row.slice.is_some())
        .map(|row| (row.household, row.decision, row.brought_micros))
        .collect()
}

/// The Director's ruling of 2026-12-13: "The raise being fought for: while a call stands, the
/// pay rise it asks counts as what membership would bring. Slices join during a live fight, more
/// for bigger asks." A slice that declines a year of its dues with no call joins while a call
/// asking four steps stands at its workplace: a year of the rise on its own hours, 2 × 160 hours
/// at $2 an hour for thirteen periods, $8,320, is more than a year of two percent of its $6,000,
/// $1,560. What it is asked to join for is not what it was brought.
#[test]
fn a_slice_that_declines_with_no_call_joins_while_a_four_step_call_stands() {
    assert_eq!(
        decided_with_a_call(DUES_BPS, None),
        vec![
            (LARGE, MembershipDecision::Decline, 0),
            (SMALL, MembershipDecision::Decline, 0),
        ],
        "no call stands, nothing is offered"
    );
    assert_eq!(
        decided_with_a_call(DUES_BPS, Some(4)),
        vec![
            (LARGE, MembershipDecision::Join, 0),
            (SMALL, MembershipDecision::Join, 0),
        ],
        "the ask counts as what membership would bring, and brings nothing yet"
    );
}

/// The ask is valued as a won contract's rise is, on the slice's own hours over the year its dues
/// are counted over: a year of k steps on two households' 320 hours is $2,080 k, and on one
/// household's 160 hours $1,040 k. So the dues a slice's ask outweighs grow with the ask. At ten
/// percent dues a year of them is $7,800 and $3,900: three steps ($6,240 and $3,120) are not
/// more and four ($8,320 and $4,160) are.
#[test]
fn the_dues_an_ask_outweighs_scale_with_the_ask() {
    let decisions = |steps| {
        decided_with_a_call(1_000, Some(steps))
            .into_iter()
            .map(|(household, decision, _)| (household, decision))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        decisions(3),
        vec![
            (LARGE, MembershipDecision::Decline),
            (SMALL, MembershipDecision::Decline)
        ]
    );
    assert_eq!(
        decisions(4),
        vec![
            (LARGE, MembershipDecision::Join),
            (SMALL, MembershipDecision::Join)
        ]
    );
    // At two percent one step is already more: $2,080 against $1,560, $1,040 against $780.
    assert!(decided_with_a_call(DUES_BPS, Some(1))
        .iter()
        .all(|(_, decision, _)| *decision == MembershipDecision::Join));
}

/// Period 5 or later for a state whose large slice joined in period 4, with no call standing at
/// its workplace.
fn member_period(
    config: &OrganizerConfig,
    state: &OrganizerState,
    journal: &mut OrganizerPeriodJournal,
    pay: i128,
    strike_pay: Option<i128>,
) -> ResolvedOrganizerPeriod {
    member_period_asked(config, state, journal, pay, strike_pay, None)
}

/// Period 5 or later for a state whose large slice joined in period 4, while a call asking
/// `asked` micros an hour above its rate stands at its workplace (none for no call).
fn member_period_asked(
    config: &OrganizerConfig,
    state: &OrganizerState,
    journal: &mut OrganizerPeriodJournal,
    pay: i128,
    strike_pay: Option<i128>,
    asked: Option<i128>,
) -> ResolvedOrganizerPeriod {
    let member = slice_id(LARGE, &slice(2, 3));
    let paid: Vec<OrganizationBrought> = strike_pay
        .into_iter()
        .map(|money_micros| OrganizationBrought {
            member,
            benefit: MembershipBenefit {
                source_receipt: [0x90 + u8::try_from(state.period).expect("small"); 32],
                period: state.period + 1,
                kind: BenefitKind::StrikePay,
                money_micros,
            },
        })
        .collect();
    let facts = [OrganizationSliceFacts {
        member,
        pay_per_period_micros: pay,
        offered: None,
        asked_rise_micros_per_hour: asked,
        demand_step_micros_per_hour: None,
        off_the_job: None,
        contact_free_hours: 0,
    }];
    let workplace = OrganizationWorkplace {
        pools: &POOLS,
        slices: &facts,
        strike_pay: &paid,
        walked_out: &[],
        care: &[],
    };
    period_at(
        config,
        state,
        journal,
        Some(&choose(config, state, OrganizerChoice::PauseStanding)),
        &workplace,
    )
}

/// "Slices join during a live fight" (the Director's ruling of 2026-12-13), and stay while it
/// lasts: a member slice weighing whether to stay counts the rise a call standing at its workplace
/// asks, by the same valuation as an invited slice, beside what the organization brought it
/// (ADR348 R10, amended). The large slice joins in period 4 while a call asks four steps. In
/// period 5 it is at work, paid $6,000 and brought nothing: while the call stands, a year of the
/// ask on its 320 hours, $8,320, outweighs a year of its dues, $1,560, and it stays; where the
/// call has ended without a gain, nothing outweighs them and it leaves.
#[test]
fn a_slice_that_joined_during_a_call_stays_while_it_stands_and_may_leave_once_it_ends() {
    let config = config();
    let (third, mut journal) = contact_at_a_ready_workplace(&config);
    let pay = 2 * PAY_A_HOUSEHOLD;
    let mut facts = invited_facts(pay, None, None);
    for row in &mut facts {
        row.asked_rise_micros_per_hour = Some(4 * STEP_MICROS);
    }
    let fourth = the_slices_decide(&config, &third, &mut journal, &facts);
    let joined = fourth.journal.meeting.as_ref().expect("met");
    assert!(
        joined
            .membership
            .iter()
            .any(|row| row.household == LARGE && row.decision == MembershipDecision::Join),
        "the large slice joins during the fight"
    );
    let mut kept = journal.clone();
    let standing = member_period_asked(
        &config,
        &fourth.state,
        &mut kept,
        pay,
        None,
        Some(4 * STEP_MICROS),
    );
    let row = standing.journal.meeting.as_ref().expect("met").membership[0];
    assert_eq!(
        (row.decision, row.brought_micros),
        (MembershipDecision::Stay, 0),
        "it stays while the call stands, though the fight has brought it nothing yet"
    );
    let ended = member_period(&config, &fourth.state, &mut journal, pay, None);
    assert_eq!(
        ended.journal.meeting.as_ref().expect("met").membership[0].decision,
        MembershipDecision::Leave,
        "once the call has ended without a gain, it may leave"
    );
}

/// A member slice that won its call counts the raise it signed for as long as the contract runs, as
/// it counted the ask before (ADR348 R10, amended 2026-12-24). In period 5 the large slice, paid
/// $6,000, has been brought nothing: 50 cents an hour on its 320 hours, $160 a period and $2,080 in
/// the coming year, outweighs a year of its dues, $1,560. In the played strike that showed this,
/// five of six slices left the period after they won.
#[test]
fn a_member_slice_stays_after_a_win_while_the_contract_runs() {
    let config = config();
    let (third, mut journal) = contact_at_a_ready_workplace(&config);
    let pay = 2 * PAY_A_HOUSEHOLD;
    let mut facts = invited_facts(pay, None, None);
    for row in &mut facts {
        row.asked_rise_micros_per_hour = Some(4 * STEP_MICROS);
    }
    let fourth = the_slices_decide(&config, &third, &mut journal, &facts);
    let decided = |from_period, last_period, rise| {
        let mut state = fourth.state.clone();
        state.organization.as_mut().expect("the book").contracts = vec![OrganizationContract {
            last_period,
            ..OrganizationContract::won(SITE, UNIT, from_period, rise).expect("a term")
        }];
        let fifth = member_period(&config, &state, &mut journal.clone(), pay, None);
        let row = fifth.journal.meeting.as_ref().expect("met").membership[0];
        (row.decision, row.brought_micros)
    };
    assert_eq!(decided(5, 62, STEP_MICROS), (MembershipDecision::Stay, 0));
    assert_eq!(
        decided(5, 62, STEP_MICROS / 2),
        (MembershipDecision::Leave, 0),
        "$1,040 in the coming year is less than its dues"
    );
    assert_eq!(
        decided(5, 13, STEP_MICROS),
        (MembershipDecision::Leave, 0),
        "a contract with nine periods to run brings $1,440"
    );
    assert_eq!(
        decided(2, 3, STEP_MICROS),
        (MembershipDecision::Leave, 320_000_000),
        "a contract that has ended counts the two periods it ran and none after"
    );
}

#[test]
fn a_member_slice_paid_strike_pay_stays_while_it_covers_a_year_of_its_dues_and_gives_no_hours() {
    let config = config();
    let (third, mut journal) = contact_at_a_ready_workplace(&config);
    let large_pay = 2 * PAY_A_HOUSEHOLD;
    let fourth = the_slices_decide(
        &config,
        &third,
        &mut journal,
        &invited_facts(large_pay, Some(year_of_dues(large_pay) + 1), None),
    );
    let member = slice_id(LARGE, &slice(2, 3));
    // Period 5: the slice was out, so it had no pay and owes nothing; the fund paid it.
    let fifth = member_period(
        &config,
        &fourth.state,
        &mut journal,
        0,
        Some(year_of_dues(large_pay)),
    );
    let receipt = fifth.journal.meeting.as_ref().expect("met");
    assert_eq!(receipt.membership.len(), 1);
    assert_eq!(receipt.membership[0].decision, MembershipDecision::Stay);
    assert!(
        receipt.assigned_work.iter().all(|row| row.member != member),
        "a slice gives the organization no practice hours, so it is never assigned"
    );
    let book = fifth.state.organization.as_ref().expect("the book");
    assert_eq!(
        book.brought.len(),
        1,
        "the book keeps what the fund paid it"
    );
    // Period 6: back at work, it weighs a year of dues against the strike pay of period 5.
    let mut kept = journal.clone();
    let stays = member_period(&config, &fifth.state, &mut kept, large_pay, None);
    assert_eq!(
        stays.journal.meeting.as_ref().expect("met").membership[0].decision,
        MembershipDecision::Stay,
        "strike pay equal to a year of dues is not less than it"
    );
    // The same period with one micro less paid in period 5 makes it leave.
    let mut short_journal = journal;
    let mut short = fifth.state.clone();
    short.organization.as_mut().expect("the book").brought[0]
        .benefit
        .money_micros -= 1;
    let leaves = member_period(&config, &short, &mut short_journal, large_pay, None);
    assert_eq!(
        leaves.journal.meeting.as_ref().expect("met").membership[0].decision,
        MembershipDecision::Leave
    );
    let book = leaves.state.organization.as_ref().expect("the book");
    assert!(book.roster.member(member).is_none());
    assert!(
        book.brought.is_empty(),
        "what the fund paid a member that left is not kept"
    );
    // The player is told who left and both sides of the weighing, in that period alone.
    let left = |state: &OrganizerState, journal: &OrganizerPeriodJournal| {
        practice_contract::organizer_view(&config, state, journal, config.controlled_actor_id)
            .expect("the view of the period")
            .meeting
            .expect("the meeting's notice")
            .left
    };
    assert_eq!(
        left(&leaves.state, &short_journal),
        [OrganizerLeaverNotice {
            member,
            slice: Some(slice(2, 3)),
            year_of_dues_micros: year_of_dues(large_pay),
            brought_micros: year_of_dues(large_pay) - 1,
        }]
    );
    assert!(left(&stays.state, &kept).is_empty(), "nobody left");
}

/// Percy, 2026-12-29: "City PD identifies members only through their public contacts." The call is the organization's
/// act; a member is seen when their hours are withheld where it stands (ADR509).
#[test]
fn a_strike_names_who_walks_out_and_not_who_only_works_there() {
    let (config, mut first, mut journal, at_strike, elsewhere) = slices_at_two_workplaces();
    let book = first.state.organization.as_mut().expect("the book");
    let beside = slice(2, 1);
    book.roster = book
        .roster
        .with_member(OrganizationMember::slice_of(
            ORGANIZATION,
            [0xc3; 32],
            beside,
            1,
        ))
        .expect("a second crew at the struck workplace");
    practice_contract::validate_organizer_pair(&config, &first.state).expect("a valid book");
    let [out, stays, away] = [
        slice_id(LARGE, &at_strike),
        slice_id([0xc3; 32], &beside),
        slice_id(SMALL, &elsewhere),
    ];
    let quiet = OrganizationWorkplace::none();
    let call = choose(&config, &first.state, call_at(None));
    let called = period_at(&config, &first.state, &mut journal, Some(&call), &quiet);
    let receipt = called
        .journal
        .receipts
        .iter()
        .find(|row| row.outcome == OrganizerOutcome::StrikeCalled)
        .expect("the call stands")
        .receipt_id;
    let named = |state: &OrganizerState| {
        let roster = &state.organization.as_ref().expect("the book").roster;
        [out, stays, away].map(|id| {
            let member = roster.member(id).expect("on the roster");
            member.named_by.contains(&receipt)
        })
    };
    assert_eq!(
        named(&called.state),
        [false; 3],
        "nobody has walked out yet"
    );
    let struck = OrganizationWorkplace {
        walked_out: &[out],
        care: &[],
        ..quiet
    };
    let next = period_at(&config, &called.state, &mut journal, None, &struck);
    assert_eq!(named(&next.state), [true, false, false]);
    // A call taken back in the period of the walkout still stood when they went out.
    let everyone = OrganizationWorkplace {
        walked_out: &[out, stays],
        care: &[],
        ..quiet
    };
    let back = choose(&config, &next.state, OrganizerChoice::WithdrawStrike);
    let last = period_at(&config, &next.state, &mut journal, Some(&back), &everyone);
    assert_eq!(last.state.strike_call, None);
    assert_eq!(named(&last.state), [true, true, false]);
}

/// A strike at two workplaces names each member who walks out by the call at their own workplace, and nobody before
/// (ADR506, ADR509).
#[test]
fn a_strike_that_spread_names_who_walks_out_by_the_call_at_their_own_workplace() {
    let (config, first, mut journal, at_home, elsewhere) = slices_at_two_workplaces();
    let crew = [slice_id(LARGE, &at_home), slice_id(SMALL, &elsewhere)];
    let quiet = OrganizationWorkplace::none();
    let mut state = first.state;
    let calls = [None, Some(ELSEWHERE)].map(|workplace| {
        let put = choose(&config, &state, call_at(workplace));
        let closed = period_at(&config, &state, &mut journal, Some(&put), &quiet);
        state = closed.state;
        let mut receipts = closed.journal.receipts.iter();
        let call = receipts.find(|row| row.outcome == OrganizerOutcome::StrikeCalled);
        call.expect("the call stands").receipt_id
    });
    // By member, then by call.
    let named = |state: &OrganizerState| {
        let roster = &state.organization.as_ref().expect("the book").roster;
        crew.map(|id| {
            let member = roster.member(id).expect("on the roster");
            calls.map(|call| member.named_by.contains(&call))
        })
    };
    assert_eq!(named(&state), [[false; 2]; 2], "nobody has walked out yet");
    let struck = OrganizationWorkplace {
        walked_out: &crew,
        care: &[],
        ..quiet
    };
    let next = period_at(&config, &state, &mut journal, None, &struck);
    assert_eq!(named(&next.state), [[true, false], [false, true]]);
}

/// A workplace other than the organization's own, where the fixture puts a slice of `SMALL`.
pub(super) const ELSEWHERE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x33; 32],
    unit_id: UNIT,
};

type TwoWorkplaces = (
    OrganizerConfig,
    ResolvedOrganizerPeriod,
    OrganizerPeriodJournal,
    MemberSlice,
    MemberSlice,
);

/// The dues campaign after its first period, with a slice of `LARGE` at its own workplace and one
/// of `SMALL` at `ELSEWHERE`.
fn slices_at_two_workplaces() -> TwoWorkplaces {
    slices_at_two_workplaces_of(organization::dues_config())
}

/// `config` after its first period, with the same two slices.
pub(super) fn slices_at_two_workplaces_of(config: OrganizerConfig) -> TwoWorkplaces {
    let opening = practice_contract::initial_organizer_state(&config).expect("opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let quiet = OrganizationWorkplace::none();
    let mut first = period_at(&config, &opening, &mut journal, None, &quiet);
    let book = first.state.organization.as_mut().expect("the book");
    let at_home = slice(3, 1);
    let elsewhere = MemberSlice {
        site_id: ELSEWHERE.site_id,
        ..slice(2, 1)
    };
    for (household, slice) in [(LARGE, at_home), (SMALL, elsewhere)] {
        book.roster = book
            .roster
            .with_member(OrganizationMember::slice_of(
                ORGANIZATION,
                household,
                slice,
                1,
            ))
            .expect("a slice joins the roster");
    }
    book.pending_invitations.clear();
    practice_contract::validate_organizer_pair(&config, &first.state)
        .expect("the patched book is a valid book");
    (config, first, journal, at_home, elsewhere)
}

pub(super) fn call_at(workplace: Option<OrganizerStrikeTerms>) -> OrganizerChoice {
    OrganizerChoice::CallStrike {
        asked_steps: 1,
        workplace,
    }
}

#[test]
fn the_organization_may_call_only_where_its_roster_holds_members() {
    let (config, first, journal, _, _) = slices_at_two_workplaces();
    let state = &first.state;
    let own = config.strike.expect("the campaign offers a call");
    assert_eq!(
        practice_contract::strike_workplaces(&config, state),
        vec![own, ELSEWHERE],
        "its own workplace first, then each workplace where a slice works"
    );
    assert_eq!(
        practice_contract::organizer_view(&config, state, &journal, ORGANIZATION)
            .expect("the view")
            .other_strike_workplaces,
        vec![ELSEWHERE]
    );
    let refusal = |choice| {
        practice_contract::preview_organizer(
            &config,
            state,
            &support::command(&config, state, choice),
        )
        .expect("the choice previews")
        .refusal
    };
    assert_eq!(refusal(call_at(None)), None);
    assert_eq!(refusal(call_at(Some(ELSEWHERE))), None);
    let nowhere = OrganizerStrikeTerms {
        site_id: [0x44; 32],
        unit_id: UNIT,
    };
    assert_eq!(
        refusal(call_at(Some(nowhere))),
        Some(OrganizerRefusal::StrikeWorkplaceWithoutMembers),
        "no member works there"
    );
    assert_eq!(
        refusal(call_at(Some(own))),
        Some(OrganizerRefusal::InvalidCommand),
        "the organization's own workplace is named by naming none"
    );
    // A call at the organization's own workplace keeps its bytes; a call elsewhere names its place.
    assert_eq!(
        serde_json::to_string(&call_at(None)).expect("encodes"),
        r#"{"call_strike":{"asked_steps":1}}"#
    );
    assert!(serde_json::to_string(&call_at(Some(ELSEWHERE)))
        .expect("encodes")
        .contains(r#""workplace":{"site_id":"#));
}

/// Until a contract's last period the organization calls no stoppage at the workplace it covers
/// (PF11, ADR323 F6): a call that would resolve in the contract's term is refused with a reason the
/// player sees; a call elsewhere is not; once the last period has passed, it may call there again.
#[test]
fn the_organization_calls_no_stoppage_where_its_contract_runs() {
    let (config, mut first, journal, _, _) = slices_at_two_workplaces();
    let own = config.strike.expect("the campaign offers a call");
    let resolves = practice_contract::preview_organizer(
        &config,
        &first.state,
        &support::command(&config, &first.state, call_at(None)),
    )
    .expect("the call previews")
    .resolves_period;
    let refusal = |state: &OrganizerState, choice| {
        practice_contract::preview_organizer(
            &config,
            state,
            &support::command(&config, state, choice),
        )
        .expect("the choice previews")
        .refusal
    };
    let book = first.state.organization.as_mut().expect("the book");
    let mut contract =
        OrganizationContract::won(own.site_id, own.unit_id, 1, 1_000_000).expect("a term");
    assert_eq!(
        contract.last_period,
        practice_contract::CONTRACT_TERM_PERIODS,
        "a term of 58 four-week periods from its first"
    );
    contract.last_period = resolves;
    book.contracts = vec![contract];
    practice_contract::validate_organizer_pair(&config, &first.state)
        .expect("a book with a running contract is valid");
    assert_eq!(
        practice_contract::organizer_view(&config, &first.state, &journal, ORGANIZATION)
            .expect("the view")
            .won_contracts,
        vec![contract],
        "the organization sees what its call won"
    );
    assert_eq!(
        refusal(&first.state, call_at(None)),
        Some(OrganizerRefusal::StrikeUnderContract),
        "the call would resolve in the contract's last period"
    );
    assert_eq!(
        refusal(&first.state, call_at(Some(ELSEWHERE))),
        None,
        "the contract covers its own workplace only"
    );
    let book = first.state.organization.as_mut().expect("the book");
    book.contracts[0].last_period = resolves - 1;
    assert_eq!(
        refusal(&first.state, call_at(None)),
        None,
        "the contract has ended: the organization may call"
    );
}

/// A workplace where a whole member group is paid a wage, as the close writes it into the book.
const WHOLE_ELSEWHERE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x55; 32],
    unit_id: UNIT,
};

#[test]
fn the_organization_may_call_where_a_whole_member_group_is_paid() {
    let (config, mut first, journal, _, _) = slices_at_two_workplaces();
    let own = config.strike.expect("the campaign offers a call");
    let book = first.state.organization.as_mut().expect("the book");
    book.whole_member_workplaces = vec![ELSEWHERE, WHOLE_ELSEWHERE];
    let state = &first.state;
    practice_contract::validate_organizer_pair(&config, state)
        .expect("a book may keep where its whole members are paid");
    assert_eq!(
        practice_contract::strike_workplaces(&config, state),
        vec![own, ELSEWHERE, WHOLE_ELSEWHERE],
        "a workplace with a slice and a whole member's comes once, in site order"
    );
    assert_eq!(
        practice_contract::organizer_view(&config, state, &journal, ORGANIZATION)
            .expect("the view")
            .other_strike_workplaces,
        vec![ELSEWHERE, WHOLE_ELSEWHERE]
    );
    let refusal = practice_contract::preview_organizer(
        &config,
        state,
        &support::command(&config, state, call_at(Some(WHOLE_ELSEWHERE))),
    )
    .expect("the choice previews")
    .refusal;
    assert_eq!(refusal, None, "a whole member group is paid there");
    // The book never keeps its own workplace there, nor a workplace twice or out of order.
    for places in [
        vec![own],
        vec![WHOLE_ELSEWHERE, ELSEWHERE],
        vec![WHOLE_ELSEWHERE, WHOLE_ELSEWHERE],
    ] {
        let mut wrong = first.state.clone();
        wrong
            .organization
            .as_mut()
            .expect("the book")
            .whole_member_workplaces = places;
        assert!(practice_contract::validate_organizer_pair(&config, &wrong).is_err());
    }
    // A book with none keeps its bytes: the list is written only when it holds a workplace.
    let mut none = first.state.clone();
    none.organization
        .as_mut()
        .expect("the book")
        .whole_member_workplaces
        .clear();
    assert!(!serde_json::to_string(&none)
        .expect("encodes")
        .contains("whole_member_workplaces"));
}

#[test]
fn a_call_elsewhere_stands_there_and_names_only_those_who_gave_it_time() {
    let (config, first, journal, at_home, elsewhere) = slices_at_two_workplaces();
    let quiet = OrganizationWorkplace::none();
    let mut time = aid::time(&config, 201, 16);
    time.period = 2;
    let call = choose(&config, &first.state, call_at(Some(ELSEWHERE)));
    let practice = practice_contract::resolve_organizer_period_with_time(
        &config,
        &first.state,
        &support::facts(2, 160),
        Some(&call),
        &time,
        OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the call's period resolves");
    let second = practice_contract::resolve_organization_period(
        &config,
        &first.state,
        &journal,
        Some(&call),
        practice,
        &time,
        &[],
        &quiet,
        &OrganizationDetentions::none(),
        &[],
    )
    .expect("the organization's period resolves");
    let standing = second.state.strike_call.expect("the call stands");
    assert_eq!(standing.workplace, Some(ELSEWHERE));
    assert_eq!(
        practice_contract::standing_call_workplace(&config, &second.state),
        Some(ELSEWHERE)
    );
    let called = second
        .journal
        .receipts
        .iter()
        .find(|row| row.outcome == OrganizerOutcome::StrikeCalled)
        .expect("the call stands");
    let roster = &second.state.organization.as_ref().expect("the book").roster;
    let named = |id| {
        roster
            .member(id)
            .expect("on the roster")
            .named_by
            .contains(&called.receipt_id)
    };
    assert!(
        !named(slice_id(SMALL, &elsewhere)),
        "a slice that has not walked out is not named"
    );
    assert!(
        !named(slice_id(LARGE, &at_home)),
        "a slice at the organization's own workplace is not"
    );
    assert!(
        named(roster.organizer().id),
        "the organizer, who gave the call its time, is named"
    );
    // While it stands no second call is put there, and one at another workplace takes the strike there (ADR506).
    let refusal_of = |workplace| {
        practice_contract::preview_organizer(
            &config,
            &second.state,
            &support::command(&config, &second.state, call_at(workplace)),
        )
        .expect("the choice previews")
        .refusal
    };
    assert_eq!(
        refusal_of(Some(ELSEWHERE)),
        Some(OrganizerRefusal::StrikeAlreadyCalled)
    );
    assert_eq!(refusal_of(None), None);
    // A record that names the organization's own workplace is not canonical.
    let mut named_home = second.state.clone();
    named_home.strike_call = Some(OrganizerStrikeCall {
        workplace: config.strike,
        ..standing
    });
    assert!(practice_contract::validate_organizer_pair(&config, &named_home).is_err());
}

/// The turn after `state` in which the organization puts `choice`.
fn turn(
    config: &OrganizerConfig,
    state: &OrganizerState,
    journal: &mut OrganizerPeriodJournal,
    choice: OrganizerChoice,
) -> OrganizerState {
    let command = choose(config, state, choice);
    period_at(
        config,
        state,
        journal,
        Some(&command),
        &OrganizationWorkplace::none(),
    )
    .state
}

#[test]
fn a_standing_strike_spreads_to_a_second_workplace_and_is_withdrawn_whole() {
    let (config, first, mut journal, ..) = slices_at_two_workplaces();
    let one = turn(
        &config,
        &first.state,
        &mut journal,
        call_at(Some(ELSEWHERE)),
    );
    assert_eq!(
        practice_contract::strike_stands_at(&config, &one),
        vec![ELSEWHERE]
    );
    let both = turn(&config, &one, &mut journal, call_at(None));
    let own = config.strike.expect("the campaign offers a call");
    assert_eq!(
        practice_contract::strike_stands_at(&config, &both),
        vec![ELSEWHERE, own],
        "one strike, the first workplace first"
    );
    assert_eq!(both.standing_strike_began(), Some(one.period));
    practice_contract::validate_organizer_pair(&config, &both).expect("a strike at two workplaces");
    let view = practice_contract::organizer_view(&config, &both, &journal, ORGANIZATION)
        .expect("the view");
    assert_eq!(view.strike.and_then(|notice| notice.call), one.strike_call);
    assert_eq!(view.strike_spread, both.strike_spread);
    let after = turn(
        &config,
        &both,
        &mut journal,
        OrganizerChoice::WithdrawStrike,
    );
    assert_eq!(after.standing_calls().count(), 0);
    assert_eq!(after.standing_strike_began(), None);
}

#[test]
fn a_strike_won_where_it_began_goes_on_where_it_spread_and_keeps_its_beginning() {
    let (config, first, mut journal, ..) = slices_at_two_workplaces();
    let one = turn(
        &config,
        &first.state,
        &mut journal,
        call_at(Some(ELSEWHERE)),
    );
    let began = one.period;
    let mut both = turn(&config, &one, &mut journal, call_at(None));
    let ended = both
        .end_call(&config, Some(ELSEWHERE))
        .expect("it stood there");
    assert_eq!(ended.workplace, Some(ELSEWHERE));
    assert_eq!(both.standing_calls().count(), 1);
    assert_eq!(both.standing_strike_began(), Some(began), "the same strike");
    practice_contract::validate_organizer_pair(&config, &both).expect("the strike goes on");
    assert_eq!(
        both.end_call(&config, Some(ELSEWHERE)),
        None,
        "it no longer stands there"
    );
    both.end_call(&config, None).expect("it stood here");
    assert_eq!(both.standing_strike_began(), None);
}

#[test]
fn a_strike_that_is_not_one_strike_is_refused_and_one_that_never_spread_keeps_its_bytes() {
    let (config, first, mut journal, ..) = slices_at_two_workplaces();
    let one = turn(
        &config,
        &first.state,
        &mut journal,
        call_at(Some(ELSEWHERE)),
    );
    let text = serde_json::to_string(&one).expect("encodes");
    assert!(!text.contains("strike_spread") && !text.contains("strike_began"));
    let both = turn(&config, &one, &mut journal, call_at(None));
    let call = both.strike_spread[0];
    let wrong = |change: fn(&mut OrganizerState)| {
        let mut state = both.clone();
        change(&mut state);
        assert!(practice_contract::validate_organizer_pair(&config, &state).is_err());
    };
    wrong(|state| state.strike_call = None);
    wrong(|state| state.strike_spread[0].workplace = Some(ELSEWHERE));
    wrong(|state| state.strike_spread[0].called_period -= 1);
    wrong(|state| state.strike_began = state.strike_call.map(|first| first.called_period));
    assert_eq!(call.called_period, one.period + 1);
}

#[test]
fn a_group_that_is_a_member_whole_is_never_invited_in_slices() {
    let config = config();
    let pools = [pool(LARGE, 5_000), pool(organization::household(201), 4)];
    let opening = practice_contract::initial_organizer_state(&config).expect("opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let quiet = OrganizationWorkplace::none();
    let agitate = OrganizerChoice::Agitate {
        site: agitation::HEXAGON,
    };
    let first = period_at(
        &config,
        &opening,
        &mut journal,
        Some(&choose(&config, &opening, agitate)),
        &quiet,
    );
    let second = period_at(
        &config,
        &first.state,
        &mut journal,
        Some(&choose(&config, &first.state, agitate)),
        &quiet,
    );
    let shown = OrganizationWorkplace {
        pools: &pools,
        ..OrganizationWorkplace::none()
    };
    let third = period_at(
        &config,
        &second.state,
        &mut journal,
        Some(&choose(&config, &second.state, OrganizerChoice::Reinforce)),
        &shown,
    );
    // The organizer's own group (201) is a member whole: the three units left all go to LARGE.
    assert_eq!(invitations(&third)[0], (LARGE, Some(slice(3, 3))));
    assert!(invitations(&third)
        .iter()
        .all(|(household, _)| *household != organization::household(201)));
}

#[test]
fn strike_pay_a_year_old_at_the_opening_holds_while_the_meeting_is_pending() {
    let config = config();
    let (third, mut journal) = contact_at_a_ready_workplace(&config);
    let large_pay = 2 * PAY_A_HOUSEHOLD;
    let fourth = the_slices_decide(
        &config,
        &third,
        &mut journal,
        &invited_facts(large_pay, Some(year_of_dues(large_pay) + 1), None),
    );
    // Strike pay in period 5, then twelve periods out with no pay: no dues owed, so it stays.
    let mut state = member_period(&config, &fourth.state, &mut journal, 0, Some(1_000_000)).state;
    while state.period < 5 + TICKS_PER_YEAR - 1 {
        state = member_period(&config, &state, &mut journal, 0, None).state;
    }
    let kept =
        |state: &OrganizerState| state.organization.as_ref().expect("the book").brought.len();
    assert_eq!(kept(&state), 1, "the year of the pay ends with period 17");
    // Period 18's practice resolves with the state's period advanced and period 17's book; the
    // pay is a year old for that book, and the meeting of period 18 lets it go.
    let eighteenth = member_period(&config, &state, &mut journal, 0, None);
    assert_eq!(eighteenth.state.period, 5 + TICKS_PER_YEAR);
    assert_eq!(kept(&eighteenth.state), 0);
    assert_eq!(
        eighteenth.journal.meeting.as_ref().expect("met").membership[0].decision,
        MembershipDecision::Stay
    );
}

#[test]
fn the_workplace_groups_come_once_each_in_principal_order() {
    let config = config();
    let opening = practice_contract::initial_organizer_state(&config).expect("opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let agitate = OrganizerChoice::Agitate {
        site: agitation::HEXAGON,
    };
    let quiet = OrganizationWorkplace::none();
    let first = period_at(
        &config,
        &opening,
        &mut journal,
        Some(&choose(&config, &opening, agitate)),
        &quiet,
    );
    let second = period_at(
        &config,
        &first.state,
        &mut journal,
        Some(&choose(&config, &first.state, agitate)),
        &quiet,
    );
    let accepted = choose(&config, &second.state, OrganizerChoice::Reinforce);
    let resources = resources(&config, 3);
    // Out of principal order, twice, and a later workplace's groups before an earlier one's: the
    // receipts show the groups of several workplaces, one row each, in workplace and principal
    // order (ADR363 R2).
    for pools in [
        vec![POOLS[1], POOLS[0]],
        vec![POOLS[0], POOLS[0]],
        vec![
            OrganizationPoolFacts {
                site_id: [0x33; 32],
                ..POOLS[0]
            },
            POOLS[0],
        ],
    ] {
        let practice = practice_contract::resolve_organizer_period_with_time(
            &config,
            &second.state,
            &support::facts(3, 160),
            Some(&accepted),
            &resources,
            OrganizerMaterialSupport {
                aid: &[],
                collection: None,
                funds_micros: 0,
            },
        )
        .expect("the practice of the period resolves");
        let workplace = OrganizationWorkplace {
            pools: &pools,
            ..OrganizationWorkplace::none()
        };
        assert_eq!(
            practice_contract::resolve_organization_period(
                &config,
                &second.state,
                &journal,
                Some(&accepted),
                practice,
                &resources,
                &[],
                &workplace,
                &OrganizationDetentions::none(),
                &[],
            )
            .map(|_| ()),
            Err(practice_contract::OrganizerError::InvalidState),
            "{pools:?}"
        );
    }
}

fn one_cadre_elsewhere(off: Option<practice_contract::OffTheJob>) -> OrganizationMember {
    let one = MemberSlice {
        site_id: ELSEWHERE.site_id,
        ..slice(1, 1)
    };
    let mut cadre = OrganizationMember::slice_of(ORGANIZATION, [0xc3; 32], one, 1);
    cadre.role = MemberRole::Cadre;
    cadre.off_the_job = off;
    cadre
}

#[test]
fn only_the_cadre_working_there_is_named_by_a_walkout() {
    use practice_contract::OffTheJob;
    for off in [
        None,
        Some(OffTheJob::FullTime { since: 3 }),
        Some(OffTheJob::Looking { since: 3 }),
    ] {
        let (config, mut first, mut journal, _, crew) = slices_at_two_workplaces();
        let book = first.state.organization.as_mut().expect("the book");
        let cadre = one_cadre_elsewhere(off);
        let id = cadre.id;
        book.roster = book
            .roster
            .with_member(cadre)
            .expect("a cadre beside the crew");
        practice_contract::validate_organizer_pair(&config, &first.state).expect("a valid book");
        let call = choose(&config, &first.state, call_at(Some(ELSEWHERE)));
        let second = period_at(
            &config,
            &first.state,
            &mut journal,
            Some(&call),
            &OrganizationWorkplace::none(),
        );
        let called = second
            .journal
            .receipts
            .iter()
            .find(|receipt| receipt.outcome == OrganizerOutcome::StrikeCalled)
            .expect("a strike call");
        let struck = OrganizationWorkplace {
            walked_out: &[slice_id(SMALL, &crew), id],
            care: &[],
            ..OrganizationWorkplace::none()
        };
        let third = period_at(&config, &second.state, &mut journal, None, &struck);
        let roster = &third.state.organization.as_ref().expect("the book").roster;
        let named = |who| {
            roster
                .member(who)
                .expect("remains a member")
                .named_by
                .contains(&called.receipt_id)
        };
        assert!(named(slice_id(SMALL, &crew)), "the crew is working");
        assert_eq!(named(id), off.is_none(), "work status {off:?}");
    }
}

#[test]
fn a_cadre_away_from_a_job_cannot_open_a_strike_there_alone() {
    use practice_contract::OffTheJob;
    let (config, mut first, _, _, crew) = slices_at_two_workplaces();
    let book = first.state.organization.as_mut().expect("the book");
    let cadre = one_cadre_elsewhere(None);
    let id = cadre.id;
    book.roster = book
        .roster
        .without_member(slice_id(SMALL, &crew))
        .expect("the crew leaves")
        .with_member(cadre)
        .expect("one cadre");
    for off in [
        Some(OffTheJob::FullTime { since: 2 }),
        Some(OffTheJob::Looking { since: 2 }),
        None,
    ] {
        let book = first.state.organization.as_mut().expect("the book");
        book.roster = book.roster.with_off_the_job(&[(id, off)].into());
        let choice = call_at(Some(ELSEWHERE));
        let preview = practice_contract::preview_organizer(
            &config,
            &first.state,
            &support::command(&config, &first.state, choice),
        )
        .expect("a preview");
        assert_eq!(
            preview.refusal,
            off.map(|_| OrganizerRefusal::StrikeWorkplaceWithoutMembers)
        );
        assert_eq!(
            practice_contract::strike_workplaces(&config, &first.state).contains(&ELSEWHERE),
            off.is_none()
        );
    }
}
