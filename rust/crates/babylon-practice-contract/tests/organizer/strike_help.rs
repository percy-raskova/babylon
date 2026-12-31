//! Members of one workplace giving their hours to the strike at another (ADR506 R7).
//!
//! The organization sends its members' contact hours to a workplace where its strike stands. The slices that work where
//! it doesn't stand give theirs there, and talk with everyone who works there. The struck slice gives its hours at its
//! own workplace, as before. The order ends with the strike there, and an hour goes one way only.

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    MemberSlice, OrganizationPoolFacts, OrganizationSliceFacts, OrganizationWorkplace,
    OrganizerChoice, OrganizerConfig, OrganizerMemberContactHours, OrganizerMemberHours,
    OrganizerPeriodJournal, OrganizerRefusal, OrganizerState, OrganizerStrikeHelp,
    OrganizerStrikeTerms, ResolvedOrganizerPeriod,
};

use super::slices::{ELSEWHERE, HOURS_PER_WORKER, LARGE, SMALL};
use super::{agitation, organization, slices};

/// The hours a member household gives in a period, two of which reach one household.
const GIVES: u64 = 4;

fn config() -> OrganizerConfig {
    let mut config = organization::dues_config();
    let terms = config.organization.as_mut().expect("the book's terms");
    terms.member_contact_hours = GIVES;
    terms.member_contact_cost_hours = 2;
    practice_contract::validate_organizer_config(&config).expect("a valid campaign");
    config
}

const fn send(to: OrganizerMemberHours) -> OrganizerChoice {
    OrganizerChoice::SendMembers { to }
}

/// What a period shows of a slice with a call at its workplace, worth more to it than its dues.
fn at_work(household: [u8; 32], slice: &MemberSlice) -> OrganizationSliceFacts {
    OrganizationSliceFacts {
        member: slices::slice_id(household, slice),
        pay_per_period_micros: i128::from(slice.households) * slices::PAY_A_HOUSEHOLD,
        offered: None,
        asked_rise_micros_per_hour: Some(5_000_000),
        demand_step_micros_per_hour: None,
        off_the_job: None,
        contact_free_hours: 1_000,
    }
}

/// A campaign with three member households at the organization's own workplace, two at `ELSEWHERE`, and `workers` in
/// all at `ELSEWHERE`.
struct Two {
    config: OrganizerConfig,
    state: OrganizerState,
    journal: OrganizerPeriodJournal,
    at_home: MemberSlice,
    elsewhere: MemberSlice,
    workers: u64,
}

impl Two {
    fn opened(workers: u64) -> Self {
        let (config, first, journal, at_home, elsewhere) =
            slices::slices_at_two_workplaces_of(config());
        Self {
            config,
            state: first.state,
            journal,
            at_home,
            elsewhere,
            workers,
        }
    }

    fn own(&self) -> OrganizerStrikeTerms {
        self.config.strike.expect("the campaign offers a call")
    }

    fn refusal(&self, choice: OrganizerChoice) -> Option<OrganizerRefusal> {
        agitation::refusal(&self.config, &self.state, choice)
    }

    fn turn(&mut self, choice: OrganizerChoice) -> ResolvedOrganizerPeriod {
        let own = self.own();
        let pool = |household, place: OrganizerStrikeTerms, workers| OrganizationPoolFacts {
            household,
            site_id: place.site_id,
            unit_id: place.unit_id,
            workers,
            hours_per_worker: HOURS_PER_WORKER,
        };
        let mut pools = [pool(LARGE, own, 500), pool(SMALL, ELSEWHERE, self.workers)];
        pools.sort_by_key(|row| (row.site_id, row.unit_id, row.household));
        let facts = [
            at_work(LARGE, &self.at_home),
            at_work(SMALL, &self.elsewhere),
        ];
        let resolved = slices::period_at(
            &self.config,
            &self.state,
            &mut self.journal,
            Some(&slices::choose(&self.config, &self.state, choice)),
            &OrganizationWorkplace {
                walked_out: &[],
                care: &[],
                pools: &pools,
                slices: &facts,
                strike_pay: &[],
            },
        );
        practice_contract::validate_organizer_pair(&self.config, &resolved.state)
            .expect("a valid state");
        self.state = resolved.state.clone();
        resolved
    }
}

/// Where hours were given in a period: the workplace, who gave them, and the households they reached.
fn given(
    resolved: &ResolvedOrganizerPeriod,
) -> Vec<(OrganizerStrikeTerms, Vec<OrganizerMemberContactHours>, u64)> {
    let meeting = resolved.journal.meeting.as_ref().expect("met");
    meeting
        .member_contacts
        .iter()
        .map(|row| (row.workplace, row.hours.clone(), row.households_reached))
        .collect()
}

#[test]
fn members_sent_to_a_strike_give_their_hours_there_beside_the_strikers_own() {
    let mut two = Two::opened(100);
    let own = two.own();
    let hours = |household, slice: &MemberSlice| OrganizerMemberContactHours {
        member: slices::slice_id(household, slice),
        household,
        hours: slice.households * GIVES,
    };
    let at_home = hours(LARGE, &two.at_home);
    let elsewhere = hours(SMALL, &two.elsewhere);
    let called = two.turn(slices::call_at(Some(ELSEWHERE)));
    let mut apart = vec![(own, vec![at_home], 6), (ELSEWHERE, vec![elsewhere], 4)];
    apart.sort_by_key(|(place, ..)| (place.site_id, place.unit_id));
    assert_eq!(given(&called), apart, "each at their own workplace");

    let sent = two.turn(send(OrganizerMemberHours::Strike(ELSEWHERE)));
    let mut together = vec![at_home, elsewhere];
    together.sort_by_key(|row| row.member);
    assert_eq!(
        given(&sent),
        vec![(ELSEWHERE, together, 10)],
        "both crews in the one strike, and no hour given twice"
    );
    let invited: Vec<_> = slices::invitations(&sent)
        .into_iter()
        .filter_map(|(_, slice)| slice)
        .map(|slice| (slice.site_id, slice.households))
        .collect();
    assert_eq!(invited, vec![(ELSEWHERE.site_id, 10)]);
    let view = practice_contract::organizer_view(
        &two.config,
        &two.state,
        &two.journal,
        organization::ORGANIZATION,
    )
    .expect("the view");
    assert_eq!(
        view.strike_help,
        Some(OrganizerStrikeHelp {
            stands_at: vec![ELSEWHERE],
            someone_to_send: true,
            sent_to: Some(ELSEWHERE),
        })
    );

    let back = two.turn(send(OrganizerMemberHours::Workplaces));
    assert_eq!(two.state.members_at_strike, None);
    assert_eq!(given(&back).len(), 2, "each at their own workplace again");
}

#[test]
fn where_all_but_one_have_joined_the_strikers_are_still_not_alone() {
    // Three people work there, and two of them are members. Ten households could be reached: the three are, and only
    // the one who hasn't joined is invited.
    let mut two = Two::opened(3);
    two.turn(slices::call_at(Some(ELSEWHERE)));
    let sent = two.turn(send(OrganizerMemberHours::Strike(ELSEWHERE)));
    let given = given(&sent);
    assert_eq!(given.len(), 1);
    assert_eq!(given[0].2, 3);
    assert_eq!(
        given[0].1.iter().map(|row| row.hours).sum::<u64>(),
        6,
        "only the hours of whole contacts are taken"
    );
    let invited: u64 = slices::invitations(&sent)
        .into_iter()
        .filter_map(|(_, slice)| slice.map(|slice| slice.households))
        .sum();
    assert_eq!(invited, 1);
}

#[test]
fn the_order_needs_a_strike_there_and_someone_who_works_elsewhere() {
    let mut two = Two::opened(100);
    let own = two.own();
    let to = |place| send(OrganizerMemberHours::Strike(place));
    assert_eq!(
        two.refusal(to(ELSEWHERE)),
        Some(OrganizerRefusal::NoStrikeCalled)
    );
    two.turn(slices::call_at(Some(ELSEWHERE)));
    assert_eq!(two.refusal(to(ELSEWHERE)), None);
    assert_eq!(two.refusal(to(own)), Some(OrganizerRefusal::NoStrikeCalled));
    two.turn(slices::call_at(None));
    assert_eq!(
        two.refusal(to(ELSEWHERE)),
        Some(OrganizerRefusal::NoMemberToName),
        "everyone's own workplace is on strike"
    );
}

#[test]
fn the_order_ends_with_the_strike_there() {
    let mut two = Two::opened(100);
    two.turn(slices::call_at(Some(ELSEWHERE)));
    two.turn(send(OrganizerMemberHours::Strike(ELSEWHERE)));
    let mut won = two.state.clone();
    won.end_call(&two.config, Some(ELSEWHERE))
        .expect("it stood there");
    assert_eq!(won.members_at_strike, None);
    // Where the strike began goes on, so does the order there.
    let mut spread = two.state.clone();
    let first = spread.strike_call.expect("a strike stands");
    spread.put_call(practice_contract::OrganizerStrikeCall {
        workplace: None,
        called_period: first.called_period + 1,
        ..first
    });
    spread
        .end_call(&two.config, None)
        .expect("it stood at home");
    assert_eq!(spread.members_at_strike, Some(ELSEWHERE));
    two.turn(OrganizerChoice::WithdrawStrike);
    assert_eq!(two.state.members_at_strike, None);
}

#[test]
fn an_order_to_a_strike_that_stands_nowhere_there_or_beside_another_order_is_no_state() {
    let mut two = Two::opened(100);
    let quiet = serde_json::to_string(&two.state).expect("encodes");
    assert!(!quiet.contains("members_at_strike"));
    two.turn(slices::call_at(Some(ELSEWHERE)));
    two.turn(send(OrganizerMemberHours::Strike(ELSEWHERE)));
    let own = two.own();
    let wrong = |change: &dyn Fn(&mut OrganizerState)| {
        let mut state = two.state.clone();
        change(&mut state);
        assert!(practice_contract::validate_organizer_pair(&two.config, &state).is_err());
    };
    wrong(&|state| state.members_at_strike = Some(own));
    wrong(&|state| state.members_on_common_land = true);
    wrong(&|state| state.strike_call = None);
}
