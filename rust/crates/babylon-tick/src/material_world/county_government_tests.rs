//! The county's period holds the government (ADR364; elections and government design, F.3 step
//! 4): the Commission stands as it opened until a count, a fixture counts at 51 and seats at 53,
//! the votes cost their groups' hours, the events carry their causes, and a play with no campaign
//! keeps every byte of the county's frame.
//!
//! A slate is given here as a fixture; `campaign_slates_tests` reads one from the organization's
//! campaign (step 3).

use babylon_material_circuit::{CircuitAccounting, HouseholdTimeAccounting};
use babylon_practice_contract::{
    CountyCrewPay, CountyElectionCalendar, CountyGovernment, CountyGovernmentTerms,
    CountyPeriodFacts, CountyReviewConfig, CountyReviewState, DecisionKind, EnactingAct,
    EventActor, EventCause, EventId, EventKind, FloorStep, HourCharge, LawEffective,
    LawJurisdiction, LawRow, LawScope, LawValue, Lever, Programme, Reach, ReachRow, Slate,
    GOVERNMENT_OPENING,
};

use super::county_government;
use super::county_review_execution;
use super::county_review_tests::{config, organized_candidate, resolver, state_for};
use super::{
    CountyReviewRegister, CountyReviewRegisterError, MaterialWorldError, MaterialWorldRegister,
};

/// The holder of every seat as the game opens. A fixture.
const INCUMBENTS: u64 = 900_900;
/// The challenger. A fixture.
const CHALLENGER: u64 = 7;
/// The fixture crew's rate: the paid world's $24 an hour.
const CREW_RATE_MICROS: i128 = 24_000_000;
/// A pledged floor above it.
const FLOOR_MICROS: i128 = 30_000_000;

pub(super) fn terms() -> CountyGovernmentTerms {
    CountyGovernmentTerms {
        county: *b"26163",
        terms: babylon_practice_contract::wayne_county_commission_terms(),
        calendar: CountyElectionCalendar::new(GOVERNMENT_OPENING, 2024, 4)
            .expect("the Commission's calendar"),
        incumbents: INCUMBENTS,
        parties: None,
    }
}

/// What the county paid its one crew: a fixture, since the paid world's hours do not divide
/// among its people.
fn pay() -> Vec<CountyCrewPay> {
    vec![CountyCrewPay {
        crew: 0,
        hourly_micros: CREW_RATE_MICROS,
        hours_per_person: 160,
    }]
}

/// The closed period 1 of the county world, its configuration, the state it opened with and its
/// facts as if the period were `period`.
pub(super) fn period(period: u64) -> (CountyReviewConfig, CountyReviewState, CountyPeriodFacts) {
    let (_, prepared) = organized_candidate();
    let config = config(1);
    let state = state_for(&config);
    let labor = prepared
        .county_labor_facts()
        .expect("the opening had a county")
        .clone();
    let mut facts = county_review_execution::period_facts(
        &config,
        &labor,
        prepared.register().state(),
        prepared.register().completed_tick(),
    )
    .expect("the closed period's facts");
    facts.period = period;
    (config, state, facts)
}

/// A pay floor for the county's own workers, pledged from the seating.
fn county_floor() -> LawRow {
    LawRow {
        jurisdiction: LawJurisdiction::Place(*b"26163"),
        lever: Lever::CountyPayFloor,
        scope: LawScope::CountyFundedWorkplaces,
        value: LawValue::Floor(vec![FloorStep {
            from_period: 55,
            hourly_micros: FLOOR_MICROS,
        }]),
        band: None,
        effective: LawEffective {
            from: 55,
            until: None,
        },
        enacting_act: EnactingAct::Event(EventId([7; 32])),
    }
}

/// The challenger files for seat 1 and has reached every household of its district.
fn challenger(state: &CountyReviewState) -> Slate {
    let seats = terms().terms.seats;
    let rows = state
        .roster
        .rows
        .iter()
        .filter_map(|row| {
            let households = babylon_practice_contract::district_share(row.households, seats, 1)
                .expect("seat 1 is a district");
            (households > 0).then_some(ReachRow {
                seat: 1,
                key: row.key,
                households,
            })
        })
        .collect();
    Slate::new(
        CHALLENGER,
        Programme::new(vec![county_floor()]).expect("a programme of one bill"),
        vec![1],
        Reach::new(rows).expect("a canvass of seat 1"),
    )
    .expect("the slate is well formed")
}

pub(super) fn hold(
    state: &CountyReviewState,
    config: &CountyReviewConfig,
    facts: &CountyPeriodFacts,
    slates: &[Slate],
) -> county_government::HeldGovernment {
    county_government::hold_government(Some(&terms()), config, state, facts, &[], slates, || {
        Ok(pay())
    })
    .expect("the county's government holds")
}

fn with(state: &CountyReviewState, government: Option<CountyGovernment>) -> CountyReviewState {
    CountyReviewState {
        government,
        ..state.clone()
    }
}

#[test]
fn the_commission_stands_as_it_opened_until_a_count() {
    let terms = terms();
    for (period, term) in [
        (1, (1, 53)),
        (52, (1, 53)),
        (53, (53, 105)),
        (104, (53, 105)),
    ] {
        let body = county_government::standing_body(&terms, period).expect("the body stands");
        assert_eq!(body.held_by(), Ok(Some(INCUMBENTS)));
        assert!(
            body.seats
                .iter()
                .all(|seat| (seat.seated_period, seat.term_ends_period) == term
                    && seat.seated_by.is_none()),
            "at {period} every seat is the incumbents' for the term {term:?}"
        );
    }
}

#[test]
fn a_fixture_counts_at_51_and_seats_at_53() {
    let (config, state, facts) = period(50);
    let filed = challenger(&state);
    let before = hold(&state, &config, &facts, std::slice::from_ref(&filed));
    assert_eq!(
        before.government, None,
        "no count before the count's period"
    );
    assert_eq!(before.votes, Vec::<HourCharge>::new());

    let (_, _, facts) = period(51);
    let counted = hold(&state, &config, &facts, std::slice::from_ref(&filed));
    let government = counted.government.clone().expect("a count was taken");
    let waiting = government
        .waiting
        .clone()
        .expect("the count waits to be seated");
    assert_eq!(
        (
            waiting.election_year,
            waiting.counted_period,
            waiting.seated_period
        ),
        (2028, 51, 53)
    );
    assert_eq!(waiting.count.seats.len(), 1, "only seat 1 was challenged");
    let seat = &waiting.count.seats[0];
    assert_eq!(
        (seat.seat, seat.holder, seat.standing),
        (1, INCUMBENTS, Some(INCUMBENTS))
    );
    assert!(
        seat.votes_for(CHALLENGER) > seat.votes_for(INCUMBENTS),
        "the reached household at work is paid more under the floor: {seat:?}"
    );
    assert_eq!(seat.winner, CHALLENGER);
    assert_eq!(
        government.body,
        county_government::standing_body(&terms(), 51).expect("the body stands"),
        "the count changes no seat before the seating"
    );
    assert_eq!(
        counted.votes, waiting.count.hour_charges,
        "each vote costs its group's hour"
    );
    assert_ne!(counted.votes, Vec::<HourCharge>::new());

    let at_51 = with(&state, counted.government.clone());
    let (_, _, facts) = period(52);
    let between = hold(&at_51, &config, &facts, std::slice::from_ref(&filed));
    assert_eq!(
        between.government, counted.government,
        "52 only reads the news"
    );
    assert_eq!(between.votes, Vec::<HourCharge>::new());

    let (_, _, facts) = period(53);
    let seated = hold(&at_51, &config, &facts, &[]);
    let government = seated
        .government
        .expect("the government stays once counted");
    assert_eq!(government.waiting, None, "the count is seated");
    assert_eq!(seated.votes, Vec::<HourCharge>::new());
    for held in &government.body.seats {
        let holder = if held.number == 1 {
            CHALLENGER
        } else {
            INCUMBENTS
        };
        assert_eq!(held.organization, holder, "seat {}", held.number);
        assert_eq!(
            (held.seated_period, held.term_ends_period),
            (53, 105),
            "every term ends at the seating and the next runs to 2033's"
        );
    }
    assert_eq!(government.body.held_by(), Ok(Some(INCUMBENTS)), "14 of 15");
}

#[test]
fn with_no_campaign_nothing_is_counted() {
    let (config, state, facts) = period(51);
    let held = county_government::hold_government(
        Some(&terms()),
        &config,
        &state,
        &facts,
        &[],
        &county_government::campaign_slates(Some(&terms()), &config, &state.roster, None, 51)
            .expect("no campaign"),
        || panic!("with nobody filed, the county's pay is never read"),
    )
    .expect("the county's government holds");
    assert_eq!(held.government, None);
    assert_eq!(held.votes, Vec::<HourCharge>::new());
    let (_, _, facts) = period(53);
    let held = hold(&state, &config, &facts, &[]);
    assert_eq!(
        held.government, None,
        "a seating with no count keeps nothing"
    );
}

#[test]
fn with_no_campaign_the_countys_frame_is_byte_identical_to_todays() {
    let resolver = resolver();
    let (catalog, mut today) = organized_candidate();
    county_review_execution::resolve(&mut today, &catalog, &resolver, None)
        .expect("the county's period resolves without a government");
    let (catalog, mut governed) = organized_candidate();
    county_review_execution::resolve(&mut governed, &catalog, &resolver, Some(&terms()))
        .expect("the county's period resolves with the Commission");
    assert_eq!(
        governed.register().canonical_bytes(),
        today.register().canonical_bytes()
    );
    assert_eq!(
        governed
            .register()
            .county_review()
            .expect("the section is written")
            .state()
            .government,
        None
    );
}

#[test]
fn a_state_whose_government_has_no_terms_is_refused() {
    let (config, state, facts) = period(51);
    let counted = hold(&state, &config, &facts, &[challenger(&state)]);
    let governed = with(&state, counted.government);
    let refused = county_government::hold_government(
        None,
        &config,
        &governed,
        &facts,
        &[],
        &[],
        || Ok(pay()),
    )
    .expect_err("a government needs the Commission's terms");
    assert_eq!(
        refused,
        MaterialWorldError::CountyReview(CountyReviewRegisterError::Government)
    );
    let quiet = county_government::hold_government(None, &config, &state, &facts, &[], &[], || {
        panic!("a game without the Commission reads no pay")
    })
    .expect("a game without the Commission holds no government");
    assert_eq!(quiet.government, None);
}

#[test]
fn a_count_cannot_wait_past_its_seating_or_beside_another() {
    let (config, state, facts) = period(51);
    let filed = challenger(&state);
    let counted = hold(&state, &config, &facts, std::slice::from_ref(&filed));
    let governed = with(&state, counted.government);
    let (_, _, facts) = period(54);
    assert_eq!(
        county_government::hold_government(
            Some(&terms()),
            &config,
            &governed,
            &facts,
            &[],
            &[],
            || Ok(pay())
        ),
        Err(MaterialWorldError::CountyReview(
            CountyReviewRegisterError::Government
        )),
        "a count waits for its own seating"
    );
    let (_, _, facts) = period(51);
    assert_eq!(
        county_government::hold_government(
            Some(&terms()),
            &config,
            &governed,
            &facts,
            &[],
            std::slice::from_ref(&filed),
            || Ok(pay())
        ),
        Err(MaterialWorldError::CountyReview(
            CountyReviewRegisterError::Government
        )),
        "one count waits at a time"
    );
}

#[test]
fn replay_gives_the_same_bytes() {
    let (config, state, facts) = period(51);
    let filed = challenger(&state);
    let first = hold(&state, &config, &facts, std::slice::from_ref(&filed));
    let second = hold(&state, &config, &facts, std::slice::from_ref(&filed));
    assert_eq!(first, second);
    let encode = |held: &county_government::HeldGovernment| {
        babylon_practice_contract::encode_county_review_state(&with(
            &state,
            held.government.clone(),
        ))
        .expect("the state encodes")
    };
    assert_eq!(encode(&first), encode(&second));

    // The county's section with a count waiting survives the register's own bytes.
    let (catalog, mut prepared) = organized_candidate();
    let resolver = resolver();
    county_review_execution::resolve(&mut prepared, &catalog, &resolver, Some(&terms()))
        .expect("the county's period resolves");
    let section = prepared
        .register()
        .county_review()
        .expect("the section is written")
        .clone();
    let next = with(section.state(), first.government.clone());
    prepared
        .set_county_review(&catalog, next.clone(), None, &[], &resolver)
        .expect("a section with a count waiting is written");
    let decoded = MaterialWorldRegister::decode_external(
        &catalog,
        prepared.register().canonical_bytes().to_vec(),
    )
    .expect("the register decodes");
    assert_eq!(
        decoded.county_review().map(CountyReviewRegister::state),
        Some(&next)
    );
    assert_eq!(
        decoded.canonical_bytes(),
        prepared.register().canonical_bytes()
    );
}

#[test]
fn the_votes_are_charged_to_the_groups_time_as_a_session_hour_is() {
    let (catalog, mut prepared) = organized_candidate();
    let resolver = resolver();
    let config = config(1);
    county_review_execution::resolve(&mut prepared, &catalog, &resolver, Some(&terms()))
        .expect("the county's period resolves");
    let section = prepared
        .register()
        .county_review()
        .expect("the section is written")
        .clone();
    let votes = [HourCharge { group: 1, hours: 2 }];
    prepared
        .set_county_review(&catalog, section.state().clone(), None, &votes, &resolver)
        .expect("the votes are charged");
    let digest = prepared.register().digest();
    let CircuitAccounting::Monetary(economy) = &prepared.register().state().accounting else {
        panic!("the paid world is monetary");
    };
    let HouseholdTimeAccounting::Modeled(time) = &economy.household_time else {
        panic!("the paid world models household time");
    };
    let use_id = county_government::vote_hours_use_id(&config, 1, config.groups[1].group_id);
    let row = time
        .contributions
        .iter()
        .find(|row| row.contribution.use_id == use_id)
        .expect("the votes' hours are a use of the group's time");
    assert_eq!(row.period, 1);
    assert_eq!(
        row.contribution.actor_id, config.actor_id,
        "under the county"
    );
    assert_eq!(row.contribution.hours, 2);
    assert_eq!(row.contribution.contributor_id, 2);
    assert_eq!(
        row.contribution.principal_id.as_bytes(),
        config.groups[1].group_id
    );
    prepared
        .set_county_review(&catalog, section.state().clone(), None, &votes, &resolver)
        .expect("the same votes are charged again");
    assert_eq!(
        prepared.register().digest(),
        digest,
        "charging twice is one use"
    );
}

#[test]
fn the_events_carry_their_causes() {
    const COUNTY: u64 = 900;
    let (config, state, facts) = period(51);
    let counted = hold(&state, &config, &facts, &[challenger(&state)]);
    let after = counted.government.expect("a count was taken");
    let waiting = after.waiting.clone().expect("the count waits");
    let filed = county_government::government_events(None, Some(&after), 51, COUNTY, 3)
        .expect("the count's events");
    assert_eq!(filed.events.len(), 2, "the count and its one seat");
    let act = &filed.events[0];
    assert_eq!(act.kind, EventKind::Act);
    assert_eq!(act.actor, Some(EventActor::StateApparatus(COUNTY)));
    assert_eq!(act.causes, vec![EventCause::Decision(waiting.digest())]);
    assert_eq!(act.ordinal, 3);
    assert_eq!(
        filed.events[1].causes,
        vec![EventCause::Event(act.event_id())]
    );
    assert_eq!(filed.decisions.len(), 1);
    assert_eq!(filed.decisions[0].digest, waiting.digest());
    assert_eq!(filed.decisions[0].kind, DecisionKind::CountyElection);

    let quiet = county_government::government_events(Some(&after), Some(&after), 52, COUNTY, 0)
        .expect("52 files nothing");
    assert!(quiet.events.is_empty() && quiet.decisions.is_empty());

    let (_, _, facts) = period(53);
    let seated = hold(&with(&state, Some(after.clone())), &config, &facts, &[])
        .government
        .expect("the government stays");
    let filed = county_government::government_events(Some(&after), Some(&seated), 53, COUNTY, 0)
        .expect("the seating's events");
    assert_eq!(filed.events.len(), 2, "the seating and its one seat");
    assert_eq!(
        filed.events[0].causes,
        vec![EventCause::Decision(waiting.digest())],
        "the seating cites the count it seats"
    );
    assert_eq!(filed.decisions[0].digest, waiting.digest());
    assert_eq!(
        filed.events[1].writes,
        vec![format!("county_seat_taken/1/{CHALLENGER}")]
    );

    let none = county_government::government_events(None, None, 51, COUNTY, 0)
        .expect("no government files nothing");
    assert!(none.events.is_empty() && none.decisions.is_empty());
}

#[test]
fn the_county_pays_a_crew_its_accrued_wages_shared_among_its_people() {
    let (_, prepared) = organized_candidate();
    let closed = prepared.register().state();
    let (config, _, mut facts) = period(1);
    // The paid world's employer pays its three people 640 hours at $24: no whole number each.
    assert_eq!(facts.crews[0].opening_at_work, 3);
    assert_eq!(facts.crews[0].accrued_wages_micros, 640 * CREW_RATE_MICROS);
    assert_eq!(
        county_government::county_pay(&config, &facts, closed),
        Err(MaterialWorldError::CountyReview(
            CountyReviewRegisterError::CountyPay
        )),
        "the roster cannot give each household its pay, so the count is refused by name"
    );
    facts.crews[0].accrued_wages_micros = 3 * 160 * CREW_RATE_MICROS;
    assert_eq!(
        county_government::county_pay(&config, &facts, closed),
        Ok(pay())
    );
    facts.crews[0].opening_at_work = 0;
    assert_eq!(
        county_government::county_pay(&config, &facts, closed),
        Ok(Vec::new()),
        "a crew with nobody at work was paid nothing"
    );
}
