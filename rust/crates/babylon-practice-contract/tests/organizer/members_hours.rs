//! How many hours a turn a member household gives (R261231): set at a meeting, up to the game's most, and weighed with
//! its dues at its own pay after tax.
//!
//! At `growth`'s workplace a year of dues is $780 a household, an hour a turn is $243.75 a year at $18.75, and the
//! one-step raise asked there brings it $1,040. So a crew that is only being organized stays at one hour and leaves at
//! two.

use std::collections::{BTreeMap, BTreeSet};

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    MemberSlice, MembershipDecision, OrganizationMemberId, OrganizationPoolFacts,
    OrganizationWorkplace, OrganizerChoice, OrganizerCommand, OrganizerConfig, OrganizerCrewWeighs,
    OrganizerMeetingOrder, OrganizerMemberHours, OrganizerMembersGive, OrganizerMembersHours,
    OrganizerMembershipRow, OrganizerPeriodJournal, OrganizerRefusal, OrganizerState,
    ResolvedOrganizerPeriod,
};

use super::cadre::Game;
use super::slices::{LARGE, SMALL};
use super::{growth, slices, support};

const MOST: u64 = 3;
const DOLLAR: i128 = 1_000_000;

/// A campaign whose member households give an hour a period and can be asked for up to three.
fn config() -> OrganizerConfig {
    let mut config = growth::config(1);
    let terms = config.organization.as_mut().expect("the book's terms");
    terms.member_hours_most = MOST;
    practice_contract::validate_organizer_config(&config).expect("a valid campaign");
    config
}

fn hours(hours: u64) -> OrganizerMeetingOrder {
    asked(hours, false)
}

fn asked(hours: u64, left_over_to_doors: bool) -> OrganizerMeetingOrder {
    OrganizerMeetingOrder {
        members_give: vec![OrganizerMembersGive {
            to: None,
            hours,
            left_over_to_doors,
        }],
        ..OrganizerMeetingOrder::default()
    }
}

/// A campaign two crews joined: five households of one group and one of another.
struct Joined {
    config: OrganizerConfig,
    state: OrganizerState,
    journal: OrganizerPeriodJournal,
    /// The steps of pay the organization asks where the crews work.
    steps_asked: i128,
    pools: [OrganizationPoolFacts; 2],
}

impl Joined {
    fn new() -> Self {
        let config = config();
        let (five, journal) = growth::joined(&config);
        Self {
            config,
            state: five.state,
            journal,
            steps_asked: 1,
            pools: growth::POOLS,
        }
    }

    fn command(&self, choice: OrganizerChoice, meeting: OrganizerMeetingOrder) -> OrganizerCommand {
        let mut command = support::command(&self.config, &self.state, choice);
        command.meeting = meeting;
        command
    }

    fn refusal(&self, meeting: OrganizerMeetingOrder) -> Option<OrganizerRefusal> {
        let command = self.command(OrganizerChoice::PauseStanding, meeting);
        practice_contract::preview_organizer(&self.config, &self.state, &command)
            .expect("the order previews")
            .refusal
    }

    fn turn(
        &mut self,
        choice: OrganizerChoice,
        meeting: OrganizerMeetingOrder,
    ) -> ResolvedOrganizerPeriod {
        let command = self.command(choice, meeting);
        let accepted = practice_contract::admit_organizer(&self.config, &self.state, &command)
            .expect("admits");
        let mut facts = growth::both(1_000);
        for row in &mut facts {
            let asked = row.demand_step_micros_per_hour.take();
            row.demand_step_micros_per_hour = asked
                .map(|step| step * self.steps_asked)
                .filter(|rise| *rise > 0);
        }
        let closed = slices::period_at(
            &self.config,
            &self.state,
            &mut self.journal,
            Some(&accepted),
            &OrganizationWorkplace {
                pools: &self.pools,
                slices: &facts,
                strike_pay: &[],
                walked_out: &[],
                care: &[],
            },
        );
        practice_contract::validate_organizer_pair(&self.config, &closed.state)
            .expect("a valid state");
        self.state = closed.state.clone();
        closed
    }

    fn notice(&self) -> OrganizerMembersHours {
        practice_contract::organizer_view(
            &self.config,
            &self.state,
            &self.journal,
            self.config.controlled_actor_id,
        )
        .expect("the view")
        .members_hours
        .expect("the members can be asked for other hours")
    }
}

fn given(closed: &ResolvedOrganizerPeriod) -> BTreeMap<[u8; 32], u64> {
    let meeting = closed.journal.meeting.as_ref().expect("met");
    let rows = meeting.member_contacts.iter().flat_map(|row| &row.hours);
    rows.map(|row| (row.household, row.hours)).collect()
}

fn decided(closed: &ResolvedOrganizerPeriod) -> Vec<MembershipDecision> {
    let meeting = closed.journal.meeting.as_ref().expect("met");
    meeting.membership.iter().map(|row| row.decision).collect()
}

#[test]
fn a_crew_that_is_only_being_organized_stays_at_one_hour_and_leaves_at_two() {
    use MembershipDecision::{Leave, Stay};
    let mut campaign = Joined::new();
    let first = campaign.turn(OrganizerChoice::PauseStanding, hours(1));
    assert_eq!(decided(&first), [Stay, Stay]);
    assert_eq!(given(&first), BTreeMap::from([(LARGE, 5), (SMALL, 1)]));
    let asked_too_much = campaign.turn(OrganizerChoice::PauseStanding, hours(2));
    assert_eq!(decided(&asked_too_much), [Leave, Leave]);
    assert_eq!(
        given(&asked_too_much),
        BTreeMap::new(),
        "they left at the meeting that asked"
    );
    let meeting = asked_too_much.journal.meeting.expect("met");
    let rows = meeting.membership.iter();
    let weighed: Vec<_> = rows
        .map(|row| (row.hours_given, row.hour_micros, row.hours_given_micros()))
        .collect();
    let (one, five) = (18_750_000, 5 * 18_750_000);
    let mut want = vec![(2, five, Some(2 * five)), (2, one, Some(2 * one))];
    want.sort_unstable();
    let mut weighed = weighed;
    weighed.sort_unstable();
    assert_eq!(weighed, want, "at each crew's own pay for an hour");
    let left = practice_contract::organizer_view(
        &campaign.config,
        &campaign.state,
        &campaign.journal,
        campaign.config.controlled_actor_id,
    )
    .expect("the view")
    .meeting
    .expect("a book")
    .left;
    let mut costs: Vec<_> = left.iter().map(|row| row.year_of_dues_micros).collect();
    costs.sort_unstable();
    let a_household = 780 * DOLLAR + 2 * 13 * 18_750_000;
    assert_eq!(costs, [a_household, 5 * a_household]);
}

#[test]
fn the_hours_stand_until_a_meeting_sets_others_and_the_window_sees_what_they_weigh() {
    let mut campaign = Joined::new();
    let before = campaign.notice();
    assert_eq!((before.gives, before.most), (1, MOST));
    campaign.turn(OrganizerChoice::PauseStanding, hours(0));
    let quiet = campaign.turn(
        OrganizerChoice::PauseStanding,
        OrganizerMeetingOrder::default(),
    );
    assert_eq!(given(&quiet), BTreeMap::new(), "nobody gives an hour");
    let now = campaign.notice();
    assert_eq!(now.gives, 0);
    let mut crews: Vec<_> = now
        .crews
        .iter()
        .map(|row| (row.dues_micros, row.hour_micros, row.brings_micros))
        .collect();
    crews.sort_unstable();
    let hour = 13 * 18_750_000;
    assert_eq!(
        crews,
        [
            (780 * DOLLAR, hour, 1_040 * DOLLAR),
            (5 * 780 * DOLLAR, 5 * hour, 5 * 1_040 * DOLLAR),
        ]
    );
    assert!(now.crews.iter().all(|row| row.stays_at(MOST) == Some(1)));
}

/// Common land takes up to 20 hours of a household (ADR441), whatever everybody is asked for elsewhere. A crew takes on as
/// many as it still comes out ahead with, and stays: at the one step asked for it that is one, and at five steps 18.
#[test]
fn a_crew_takes_on_as_many_hours_of_a_program_as_it_comes_out_ahead_with() {
    let mut campaign = Joined::new();
    let terms = campaign.config.organization.as_mut().expect("the terms");
    terms.common_land_hours = 20;
    let to = OrganizerMemberHours::CommonLand;
    let tended = campaign.turn(OrganizerChoice::SendMembers { to }, hours(0));
    assert_eq!(given(&tended), BTreeMap::from([(LARGE, 5), (SMALL, 1)]));
    assert!(decided(&tended)
        .iter()
        .all(|row| *row == MembershipDecision::Stay));
    campaign.steps_asked = 5;
    let tended = campaign.turn(
        OrganizerChoice::PauseStanding,
        OrganizerMeetingOrder::default(),
    );
    assert_eq!(
        given(&tended),
        BTreeMap::from([(LARGE, 5 * 18), (SMALL, 18)])
    );
    campaign.steps_asked = 9;
    let tended = campaign.turn(
        OrganizerChoice::PauseStanding,
        OrganizerMeetingOrder::default(),
    );
    assert_eq!(
        given(&tended),
        BTreeMap::from([(LARGE, 5 * 20), (SMALL, 20)]),
        "no more than a garden takes"
    );
    // Nothing is asked for them or won: they leave over their dues, as they would with no hour given.
    campaign.steps_asked = 0;
    let gone = campaign.turn(
        OrganizerChoice::PauseStanding,
        OrganizerMeetingOrder::default(),
    );
    assert!(decided(&gone)
        .iter()
        .all(|row| *row == MembershipDecision::Leave));
}

#[test]
fn a_crew_stays_at_the_most_hours_that_what_it_gets_still_pays_for() {
    let weighs = |dues, hour, brings| OrganizerCrewWeighs {
        member: slices::slice_id(LARGE, &growth_slice()),
        dues_micros: dues,
        hour_micros: hour,
        brings_micros: brings,
    };
    assert_eq!(weighs(780, 240, 779).stays_at(MOST), None);
    assert_eq!(weighs(780, 240, 780).stays_at(MOST), Some(0));
    assert_eq!(weighs(780, 240, 1_260).stays_at(MOST), Some(2));
    assert_eq!(weighs(780, 240, 9_000).stays_at(MOST), Some(MOST));
    // Someone out of work owes no dues, and an hour of theirs has no pay to weigh.
    assert_eq!(weighs(0, 0, 0).stays_at(MOST), Some(MOST));
}

const fn growth_slice() -> MemberSlice {
    MemberSlice {
        site_id: [1; 32],
        unit_id: [2; 32],
        households: 1,
        invited_period: 1,
        apart: None,
    }
}

#[test]
fn an_order_asks_for_one_number_of_hours_up_to_the_most() {
    let campaign = Joined::new();
    let row = |to, hours| OrganizerMembersGive {
        to,
        hours,
        left_over_to_doors: false,
    };
    let order = |members_give| OrganizerMeetingOrder {
        members_give,
        ..OrganizerMeetingOrder::default()
    };
    for hours in 0..=MOST {
        assert_eq!(campaign.refusal(order(vec![row(None, hours)])), None);
    }
    let refused = Some(OrganizerRefusal::InvalidCommand);
    assert_eq!(campaign.refusal(order(vec![row(None, MOST + 1)])), refused);
    // Hours split between places come later: today they all go one way.
    let split = vec![row(Some(OrganizerMemberHours::Doors), 1), row(None, 1)];
    assert_eq!(campaign.refusal(order(split)), refused);
    let one_place = vec![row(Some(OrganizerMemberHours::Doors), 1)];
    assert_eq!(campaign.refusal(order(one_place)), refused);
}

#[test]
fn members_of_a_campaign_with_no_most_give_its_own_hours_and_weigh_none() {
    let config = growth::config(4);
    let (five, journal) = growth::joined(&config);
    let encoded = serde_json::to_string(&(&config, &five.state, &journal)).expect("encodes");
    for word in [
        "member_hours_most",
        "members_give",
        "hours_given",
        "hour_micros",
        "would_bring",
    ] {
        assert!(!encoded.contains(word), "{word}");
    }
    let mut command = support::command(&config, &five.state, OrganizerChoice::PauseStanding);
    command.meeting = hours(1);
    let preview = practice_contract::preview_organizer(&config, &five.state, &command);
    assert_eq!(
        preview.expect("previews").refusal,
        Some(OrganizerRefusal::InvalidCommand)
    );
}

#[test]
fn the_most_covers_the_hours_a_campaign_opens_with() {
    let valid = |opens, most| {
        let mut config = growth::config(opens);
        config
            .organization
            .as_mut()
            .expect("terms")
            .member_hours_most = most;
        practice_contract::validate_organizer_config(&config).is_ok()
    };
    assert!(valid(1, 3) && valid(3, 3) && valid(1, 0));
    assert!(!valid(4, 3), "they'd give more than anyone can ask for");
    assert!(!valid(0, 3), "nobody organizes anyone");
}

/// A learner's hours are the organization's own work, which the training sets: they weigh no hour of the crew's.
#[test]
fn someone_learning_to_be_cadre_weighs_only_their_dues() {
    let mut game = Game::new();
    let terms = game.config.organization.as_mut().expect("terms");
    terms.member_hours_most = terms.member_contact_hours.max(MOST);
    practice_contract::validate_organizer_config(&game.config).expect("a valid campaign");
    let learner = game.name_from_the_crew();
    game.quiet_turn();
    let meeting = game.journal.latest().and_then(|row| row.meeting.as_ref());
    let rows = &meeting.expect("met").membership;
    let of = |row: &&OrganizerMembershipRow| {
        let slice = row.slice.as_ref();
        let organization = game.config.controlled_actor_id;
        OrganizationMemberId::of(organization, row.household, slice) == learner
    };
    let theirs: Vec<_> = rows.iter().filter(of).collect();
    let mut crews = rows.iter().filter(|row| !of(row));
    assert_eq!(theirs.len(), 1);
    assert_eq!((theirs[0].hours_given, theirs[0].hour_micros), (0, 0));
    assert!(crews.any(|row| row.hours_given > 0 && row.hour_micros > 0));
}

/// The rows of the period's hours, by whether they were given at doors, and the hours left over at work.
fn at_work_at_doors_and_left(closed: &ResolvedOrganizerPeriod) -> (Vec<(bool, u64)>, u64) {
    let meeting = closed.journal.meeting.as_ref().expect("met");
    let rows = meeting.member_contacts.iter();
    let given = rows
        .map(|row| {
            (
                row.at_doors,
                row.hours.iter().map(|given| given.hours).sum(),
            )
        })
        .collect();
    (given, meeting.hours_left_over)
}

/// The members that the period's meeting names to City PD.
fn named(campaign: &Joined, closed: &ResolvedOrganizerPeriod) -> usize {
    let meeting = closed.journal.meeting.as_ref().expect("met");
    let book = campaign.state.organization.as_ref().expect("the book");
    let members = book.roster.members();
    members
        .filter(|member| member.named_by.contains(&meeting.receipt_id))
        .count()
}

/// Five households of one group and one of the other give two hours each, and two hours reach somebody. With one worker
/// left who hasn't joined, two of the twelve hours go to them and ten are left. Where everybody joined, all twelve are.
/// The members keep them, and City PD is shown nobody, until the organization sends them to doors with them.
#[test]
fn hours_left_over_at_work_go_to_doors_only_where_the_organization_says_so() {
    let turn = |small: u64, to_doors: bool| {
        let mut campaign = Joined::new();
        campaign.steps_asked = 8;
        campaign.pools[0].workers = 5;
        campaign.pools[1].workers = small;
        let closed = campaign.turn(OrganizerChoice::PauseStanding, asked(2, to_doors));
        let seen = campaign.notice();
        assert_eq!(seen.left_over_to_doors, to_doors);
        assert_eq!(seen.left_over, at_work_at_doors_and_left(&closed).1);
        (
            at_work_at_doors_and_left(&closed),
            named(&campaign, &closed),
        )
    };
    assert_eq!(turn(2, false), ((vec![(false, 2)], 10), 1));
    assert_eq!(turn(1, false), ((vec![], 12), 0));
    assert_eq!(turn(2, true), ((vec![(false, 2), (true, 10)], 10), 2));
    assert_eq!(turn(1, true), ((vec![(true, 12)], 12), 2));
}

/// The two rows of one workplace are debits of their own, so each has a receipt of its own.
#[test]
fn what_members_give_at_work_and_at_doors_are_two_receipts() {
    let mut campaign = Joined::new();
    campaign.steps_asked = 8;
    campaign.pools[0].workers = 5;
    campaign.pools[1].workers = 2;
    let closed = campaign.turn(OrganizerChoice::PauseStanding, asked(2, true));
    let meeting = closed.journal.meeting.expect("met");
    let rows = meeting.member_contacts.iter();
    let receipts: BTreeSet<_> = rows.map(|row| row.receipt_id).collect();
    assert_eq!(receipts.len(), 2);
}
