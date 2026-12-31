//! Joining through the members' care program (ADR190 point 2): who is asked, how many there is room for, what they
//! weigh, and that a home leaves when it was let down.
//!
//! Two crews of six households at `growth`'s workplace give 20 hours each, 120 in all, and an hour is two units of care.
//! A home needs 60 units a period, so the program could carry four homes that all went short.

use std::collections::BTreeMap;

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    BenefitKind, MemberSlice, MembershipDecision, OrganizationCareFacts, OrganizationInvitation,
    OrganizationMember, OrganizationMemberId, OrganizationSliceFacts, OrganizationWorkplace,
    OrganizerCareTerms, OrganizerChoice, OrganizerConfig, OrganizerMeetingOrder,
    OrganizerMeetingReceipt, OrganizerMemberHours, OrganizerMembersGive, OrganizerPeriodJournal,
    OrganizerState,
};

use super::organization::ORGANIZATION;
use super::slices::LARGE;
use super::{growth, slices, support};

const NOBODY_PAID: [u8; 32] = [0x71; 32];
const DOLLAR: i128 = 1_000_000;
/// An hour of care is half a unit's price of $10: a home's whole care of a period is $600.
const PRICE: i128 = 10 * DOLLAR;

fn config() -> OrganizerConfig {
    let mut config = growth::config(1);
    let terms = config.organization.as_mut().expect("the book's terms");
    terms.member_hours_most = 3;
    terms.care = Some(OrganizerCareTerms {
        good_id: [8; 32],
        unit_id: [9; 32],
        hours_per_household: 20,
        units: 2,
        units_take_hours: 1,
    });
    practice_contract::validate_organizer_config(&config).expect("a valid campaign");
    config
}

/// A thousand homes where nobody is paid, `short` units of whose care nobody gave.
const fn unpaid(short: u64) -> OrganizationCareFacts {
    OrganizationCareFacts {
        household: NOBODY_PAID,
        homes: 1_000,
        unpaid_homes: 1_000,
        needed: 60_000,
        short,
        given: 0,
        price_micros: PRICE,
    }
}

/// Five thousand homes of the group that works at `growth::THERE`, which the program gave `given` units.
const fn paid(given: u64) -> OrganizationCareFacts {
    OrganizationCareFacts {
        household: LARGE,
        homes: 5_000,
        unpaid_homes: 0,
        needed: 300_000,
        short: 0,
        given,
        price_micros: PRICE,
    }
}

struct Campaign {
    config: OrganizerConfig,
    state: OrganizerState,
    journal: OrganizerPeriodJournal,
    /// What the next order sets at the meeting.
    asks: OrganizerMeetingOrder,
}

impl Campaign {
    /// Two crews that joined at work and whose organization asks eight steps of pay, so that twenty hours pay.
    fn new() -> Self {
        let config = config();
        let (five, journal) = growth::joined(&config);
        Self {
            config,
            state: five.state,
            journal,
            asks: OrganizerMeetingOrder::default(),
        }
    }

    fn members(&self) -> Vec<OrganizationMember> {
        let book = self.state.organization.as_ref().expect("the book");
        book.roster.members().cloned().collect()
    }

    /// The member slices where they live, by the homes in each.
    fn at_home(&self) -> Vec<u64> {
        self.members()
            .iter()
            .filter_map(|member| member.slice.filter(MemberSlice::is_at_home))
            .map(|slice| slice.households)
            .collect()
    }

    /// What each member and each invited slice shows: `growth`'s two crews their pay, a home where nobody is paid none.
    fn slices(&self, free: u64) -> Vec<OrganizationSliceFacts> {
        let crews: BTreeMap<_, _> = growth::both(1_000)
            .into_iter()
            .map(|row| (row.member, row))
            .collect();
        let book = self.state.organization.as_ref().expect("the book");
        let members = book
            .roster
            .members()
            .map(|member| (member.id, member.slice));
        let invited = book
            .pending_invitations
            .iter()
            .map(|row| (row.member_id(ORGANIZATION), row.slice));
        let mut facts: Vec<_> = members
            .chain(invited)
            .filter_map(|(member, slice)| {
                let slice = slice?;
                let known = crews.values().next().expect("a crew");
                let mut row = crews.get(&member).copied().unwrap_or_else(|| {
                    let at_work = !slice.is_at_home();
                    OrganizationSliceFacts {
                        member,
                        pay_per_period_micros: if at_work {
                            i128::from(slice.households) * slices::PAY_A_HOUSEHOLD
                        } else {
                            0
                        },
                        demand_step_micros_per_hour: None,
                        contact_free_hours: free,
                        ..*known
                    }
                });
                row.demand_step_micros_per_hour =
                    row.demand_step_micros_per_hour.map(|step| step * 8);
                Some(row)
            })
            .collect();
        facts.sort_by_key(|row| row.member);
        facts
    }

    fn turn(
        &mut self,
        choice: OrganizerChoice,
        care: &[OrganizationCareFacts],
    ) -> OrganizerMeetingReceipt {
        let mut order = support::command(&self.config, &self.state, choice);
        order.meeting = std::mem::take(&mut self.asks);
        let command = practice_contract::admit_organizer(&self.config, &self.state, &order)
            .expect("the order is admitted");
        let facts = self.slices(1_000);
        let closed = slices::period_at(
            &self.config,
            &self.state,
            &mut self.journal,
            Some(&command),
            &OrganizationWorkplace {
                pools: &growth::POOLS,
                slices: &facts,
                strike_pay: &[],
                walked_out: &[],
                care,
            },
        );
        practice_contract::validate_organizer_pair(&self.config, &closed.state)
            .expect("a valid state");
        self.state = closed.state;
        closed.journal.meeting.expect("met")
    }

    fn care(&mut self, care: &[OrganizationCareFacts]) -> OrganizerMeetingReceipt {
        let to = OrganizerMemberHours::Care;
        self.turn(OrganizerChoice::SendMembers { to }, care)
    }

    fn hold(&mut self, care: &[OrganizationCareFacts]) -> OrganizerMeetingReceipt {
        self.turn(OrganizerChoice::PauseStanding, care)
    }
}

fn asked(meeting: &OrganizerMeetingReceipt) -> Vec<([u8; 32], bool, u64)> {
    let slices = meeting.invitations.iter().filter_map(|row| {
        let slice = row.slice?;
        Some((row.household, slice.is_at_home(), slice.households))
    });
    slices.collect()
}

fn decided(meeting: &OrganizerMeetingReceipt, household: [u8; 32]) -> Vec<MembershipDecision> {
    let rows = meeting.membership.iter();
    rows.filter(|row| row.household == household)
        .map(|row| row.decision)
        .collect()
}

#[test]
fn a_program_asks_as_many_homes_with_nobody_paid_as_it_could_carry_together() {
    let mut campaign = Campaign::new();
    let first = campaign.care(&[unpaid(0)]);
    assert_eq!(asked(&first), [(NOBODY_PAID, true, 4)]);
    let care = first.invitations[0].care.expect("the care that asks them");
    assert_eq!(
        (care.kind, care.money_micros),
        (BenefitKind::CareGiven, 4 * 60 * PRICE)
    );
    let second = campaign.hold(&[unpaid(0)]);
    assert_eq!(decided(&second, NOBODY_PAID), [MembershipDecision::Join]);
    assert_eq!(campaign.at_home(), [4]);
    assert_eq!(
        asked(&second),
        [],
        "the crews have no more hours, so there is no more room"
    );
    // A period later the four give twenty hours each as well: 200 hours carry six homes, so two more are asked.
    assert_eq!(
        asked(&campaign.hold(&[unpaid(0)])),
        [(NOBODY_PAID, true, 2)]
    );
}

#[test]
fn nobody_is_asked_through_a_program_that_gives_no_hours() {
    let mut campaign = Campaign::new();
    let met = campaign.hold(&[unpaid(30_000), paid(3_000)]);
    let at_home = |row: &OrganizationInvitation| row.care.is_some();
    assert!(!met.invitations.iter().any(at_home));
}

#[test]
fn homes_with_nobody_paid_owe_nothing_and_stay_through_a_year_in_which_nobody_goes_short() {
    let mut campaign = Campaign::new();
    campaign.care(&[unpaid(0)]);
    campaign.hold(&[unpaid(0)]);
    campaign.turn(
        OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::Workplaces,
        },
        &[unpaid(0)],
    );
    let joined = campaign.at_home();
    for _ in 0..15 {
        let met = campaign.hold(&[unpaid(0)]);
        assert!(!decided(&met, NOBODY_PAID).contains(&MembershipDecision::Leave));
    }
    assert_eq!(campaign.at_home(), joined);
}

#[test]
fn of_the_members_the_part_that_leaves_is_the_part_of_the_group_that_was_let_down() {
    let mut campaign = Campaign::new();
    campaign.care(&[unpaid(0)]);
    campaign.hold(&[unpaid(0)]);
    assert_eq!(campaign.at_home(), [4]);
    // One home in ten went short: four tenths of a home, so nobody leaves yet.
    let mild = campaign.hold(&[unpaid(6_000)]);
    assert_eq!(decided(&mild, NOBODY_PAID), [MembershipDecision::Stay]);
    assert_eq!(campaign.at_home(), [4]);
    // Half the group went short. The home screen says beforehand how many of the four would leave.
    let book = campaign.state.organization.as_ref().expect("the book");
    let foretold = practice_contract::homes_let_down(&book.roster, &[unpaid(30_000)]);
    assert_eq!(foretold, Ok((4, 2)));
    let half = campaign.turn(
        OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::Workplaces,
        },
        &[unpaid(30_000)],
    );
    let gone: u64 = half.membership.iter().map(|row| row.let_down).sum();
    assert_eq!(gone, 2);
    assert_eq!(
        campaign.at_home().iter().sum::<u64>(),
        2 + 2,
        "two more had been asked"
    );
    // Nobody of the group had any care: everybody goes, by their own decision.
    let none = campaign.hold(&[unpaid(60_000)]);
    assert!(decided(&none, NOBODY_PAID)
        .iter()
        .all(|decision| *decision == MembershipDecision::Leave));
    assert_eq!(campaign.at_home(), [0_u64; 0]);
}

#[test]
fn the_worker_of_a_carried_home_joins_where_they_work_and_weighs_the_care_with_the_dues() {
    let mut campaign = Campaign::new();
    // 660 units are the whole care of eleven homes. A year of dues is $780 a household here, and the care of one was $600.
    let first = campaign.care(&[paid(660)]);
    assert_eq!(asked(&first), [(LARGE, false, 11)]);
    let second = campaign.hold(&[paid(0)]);
    let new: Vec<_> = second
        .membership
        .iter()
        .filter(|row| row.slice.is_some_and(|slice| slice.households == 11))
        .map(|row| (row.decision, row.brought_micros))
        .collect();
    assert_eq!(
        new,
        [(MembershipDecision::Decline, 11 * 60 * PRICE)],
        "care worth less than a year of dues wins nobody"
    );
    let dear = OrganizationCareFacts {
        price_micros: 2 * PRICE,
        ..paid(660)
    };
    campaign.hold(&[dear]);
    let third = campaign.hold(&[paid(0)]);
    let joined = third
        .membership
        .iter()
        .find(|row| row.decision == MembershipDecision::Join)
        .expect("$1,200 of care outweighs $780 of dues");
    let slice = joined.slice.expect("a slice");
    let id = OrganizationMemberId::of(ORGANIZATION, LARGE, Some(&slice));
    assert_eq!(
        (slice.site_id, slice.households),
        (growth::THERE.site_id, 11)
    );
    let book = campaign.state.organization.as_ref().expect("the book");
    let kept = book.brought.iter().find(|row| row.member == id);
    assert_eq!(
        kept.map(|row| (row.benefit.kind, row.benefit.money_micros)),
        Some((BenefitKind::CareGiven, 11 * 60 * 2 * PRICE)),
        "the care counts for a year, as strike pay does"
    );
}

/// Those who joined where they live have nobody to talk with at work, so all their hours are left over: they keep them
/// while the others talk, and are named to nobody, until the organization sends them to doors.
#[test]
fn members_with_no_workplace_keep_their_hours_while_the_others_talk_unless_sent_to_doors() {
    let while_the_others_talk = |left_over_to_doors: bool| {
        let mut campaign = Campaign::new();
        campaign.care(&[unpaid(0)]);
        campaign.hold(&[unpaid(0)]);
        campaign.asks.members_give = vec![OrganizerMembersGive {
            to: None,
            hours: 1,
            left_over_to_doors,
        }];
        let to = OrganizerMemberHours::Workplaces;
        let met = campaign.turn(OrganizerChoice::SendMembers { to }, &[unpaid(0)]);
        let went: Vec<_> = met
            .member_contacts
            .iter()
            .map(|row| (row.at_doors, row.households_reached))
            .collect();
        let named = campaign
            .members()
            .iter()
            .filter(|row| row.slice.is_some_and(|slice| slice.is_at_home()))
            .any(|row| row.named_by.contains(&met.receipt_id));
        (went, met.hours_left_over, named)
    };
    // The six at work reach three others with an hour each. The four homes have four hours, enough for two doors.
    assert_eq!(while_the_others_talk(false), (vec![(false, 3)], 4, false));
    assert_eq!(
        while_the_others_talk(true),
        (vec![(true, 2), (false, 3)], 4, true)
    );
}

/// The program is out in the open, so the meeting's receipt names the crews that gave it their hours, like members who
/// talk at work. A home that joined through it is not named for joining, but once it gives hours itself.
#[test]
fn the_record_names_who_gave_a_program_hours_and_not_who_joined_through_it() {
    let named = |campaign: &Campaign, record: [u8; 32]| -> Vec<(bool, u64)> {
        let members = campaign.members();
        let named = members.iter().filter(|row| row.named_by.contains(&record));
        named
            .filter_map(|row| row.slice)
            .map(|slice| (slice.is_at_home(), slice.households))
            .collect()
    };
    let mut campaign = Campaign::new();
    campaign.care(&[]);
    campaign.hold(&[unpaid(60)]);
    let joined = campaign.hold(&[unpaid(60)]);
    assert_eq!(decided(&joined, NOBODY_PAID), [MembershipDecision::Join]);
    assert_eq!(
        named(&campaign, joined.receipt_id),
        [(false, 1), (false, 5)]
    );
    let gave = campaign.hold(&[unpaid(60)]);
    assert!(named(&campaign, gave.receipt_id).contains(&(true, 4)));
}
