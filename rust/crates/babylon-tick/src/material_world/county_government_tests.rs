//! The county's period holds the government (ADR364; elections and government design, F.3 steps
//! 4 and 13): the Commission stands as it opened until a candidacy is filed, a fixture counts at 51
//! and seats at 53, the primary is counted at 47 and its nominees are news at 48, the general
//! counts the nominees, the incumbents file against a seat another organization holds at the next
//! filing period, the votes cost their groups' hours, the events carry their causes, and a play
//! with no campaign keeps every byte of the county's frame.
//!
//! A slate and its filing are given here as fixtures; `campaign_slates_tests` reads one from the
//! organization's campaign (step 3).

use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    CircuitAccounting, HouseholdTimeAccounting, LaborCompensation, StaffingMemberId,
};
use babylon_practice_contract::{
    Candidacy, CountyCrewPay, CountyElectionCalendar, CountyGovernment, CountyGovernmentTerms,
    CountyLaw, CountyPeriodFacts, CountyReviewConfig, CountyReviewState, DecisionKind, Elected,
    EnactingAct, EventActor, EventCause, EventCost, EventId, EventKind, Filing, FloorStep,
    HourCharge, LawEffective, LawJurisdiction, LawRow, LawScope, LawValue, Lever, Nominee,
    OrganizerElectionBook, PartyLine, PartyTerms, Programme, Reach, ReachRow, Road, Slate,
    GOVERNMENT_OPENING, INCUMBENTS_FILING_HOURS, MICHIGAN_COUNTY_FILING_FEE_MICROS,
};

use super::county_government;
use super::county_government::HeldGovernment;
use super::county_review_execution;
use super::county_review_tests;
use super::{
    CountyLaborFacts, CountyReviewRegister, CountyReviewRegisterError, MaterialWorldError,
    MaterialWorldRegister, PreparedMaterialWorld,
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
        filing_fee_micros: MICHIGAN_COUNTY_FILING_FEE_MICROS,
        parties: None,
    }
}

/// The Commission on its party lines: district 9 on the smaller party's, the other 14, seat 1
/// among them, on the larger party's.
pub(super) fn terms_on_lines() -> CountyGovernmentTerms {
    CountyGovernmentTerms {
        parties: Some(
            PartyTerms::new(
                babylon_practice_contract::michigan_parties(),
                babylon_practice_contract::wayne_county_commission_opening_lines(),
                babylon_practice_contract::MICHIGAN_QUALIFYING_PETITION_MINIMUM,
            )
            .expect("Wayne's party terms"),
        ),
        ..terms()
    }
}

const LARGER: Road = Road::Primary(PartyLine::LargerParty);
const SMALLER: Road = Road::Primary(PartyLine::SmallerParty);

/// The challenger's filing for seat 1 on `road`, in `period`.
pub(super) const fn filing(road: Road, period: u64) -> Candidacy {
    Candidacy {
        organization: CHALLENGER,
        seat: 1,
        road,
        filing: Filing::Filed { period },
    }
}

/// What the county paid its one crew: a fixture of 160 hours for each of its three people, where
/// the paid world pays them 640 hours together.
fn pay() -> Vec<CountyCrewPay> {
    vec![CountyCrewPay {
        crew: 0,
        hourly_micros: CREW_RATE_MICROS,
        wages_micros: 3 * 160 * CREW_RATE_MICROS,
    }]
}

/// The closed period 1 of the county world, its configuration, the state it opened with and its
/// facts as if the period were `period`.
pub(super) fn period(period: u64) -> (CountyReviewConfig, CountyReviewState, CountyPeriodFacts) {
    let (_, prepared) = county_review_tests::organized_candidate();
    let config = county_review_tests::config(1);
    let state = county_review_tests::state_for(&config);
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

/// The challenger's slate for seat 1, having reached every household of its district.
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

/// The challenger's slate for seat 1, having reached nobody.
fn unheard() -> Slate {
    Slate::new(
        CHALLENGER,
        Programme::new(vec![county_floor()]).expect("a programme of one bill"),
        vec![1],
        Reach::new(vec![]).expect("no reach"),
    )
    .expect("the slate is well formed")
}

pub(super) fn hold(
    state: &CountyReviewState,
    config: &CountyReviewConfig,
    facts: &CountyPeriodFacts,
    filed: &[Candidacy],
    slates: &[Slate],
) -> HeldGovernment {
    hold_under(&terms(), state, config, facts, filed, slates)
}

fn hold_under(
    terms: &CountyGovernmentTerms,
    state: &CountyReviewState,
    config: &CountyReviewConfig,
    facts: &CountyPeriodFacts,
    filed: &[Candidacy],
    slates: &[Slate],
) -> HeldGovernment {
    county_government::hold_government(
        Some(terms),
        config,
        state,
        facts,
        &[],
        filed,
        slates,
        || Ok(pay()),
    )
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
    let (config, opening, facts) = period(40);
    let filed = challenger(&opening);
    let before = hold(
        &opening,
        &config,
        &facts,
        &[filing(Road::WithoutAffiliation, 40)],
        &[],
    );
    let government = before.government.clone().expect("the filing is kept");
    assert_eq!(
        government.candidacies,
        vec![filing(Road::WithoutAffiliation, 40)]
    );
    assert_eq!(
        government.waiting, None,
        "no count before the count's period"
    );
    assert_eq!(before.votes, Vec::<HourCharge>::new());
    let state = with(&opening, before.government);

    let (_, _, facts) = period(51);
    let counted = hold(&state, &config, &facts, &[], std::slice::from_ref(&filed));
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
        government.candidacies,
        vec![],
        "the cycle's candidacies end at its general count"
    );
    assert_eq!(
        counted.votes, waiting.count.hour_charges,
        "each vote costs its group's hour"
    );
    assert_ne!(counted.votes, Vec::<HourCharge>::new());

    let at_51 = with(&state, counted.government.clone());
    let (_, _, facts) = period(52);
    let between = hold(&at_51, &config, &facts, &[], std::slice::from_ref(&filed));
    assert_eq!(
        between.government, counted.government,
        "52 only reads the news"
    );
    assert_eq!(between.votes, Vec::<HourCharge>::new());

    let (_, _, facts) = period(53);
    let seated = hold(&at_51, &config, &facts, &[], &[]);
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
        &county_government::campaign_filings(Some(&terms()), None, 51),
        &county_government::campaign_slates(Some(&terms()), &config, &state.roster, None, 51)
            .expect("no campaign"),
        || panic!("with nobody filed, the county's pay is never read"),
    )
    .expect("the county's government holds");
    assert_eq!(held.government, None);
    assert_eq!(held.votes, Vec::<HourCharge>::new());
    for at in [44, 47, 48, 53] {
        let (_, _, facts) = period(at);
        let held = hold_under(&terms_on_lines(), &state, &config, &facts, &[], &[]);
        assert_eq!(
            held.government, None,
            "at {at} nothing is filed, counted or seated: the incumbents hold every seat"
        );
    }
}

#[test]
fn with_no_campaign_the_countys_frame_is_byte_identical_to_todays() {
    let resolver = county_review_tests::resolver();
    let (catalog, mut today) = county_review_tests::organized_candidate();
    county_review_execution::resolve(&mut today, &catalog, &resolver, None)
        .expect("the county's period resolves without a government");
    for terms in [terms(), terms_on_lines()] {
        let (catalog, mut governed) = county_review_tests::organized_candidate();
        county_review_execution::resolve(&mut governed, &catalog, &resolver, Some(&terms))
            .expect("the county's period resolves with the Commission");
        assert_eq!(
            governed.sealed(&catalog, &resolver).canonical_bytes(),
            today.sealed(&catalog, &resolver).canonical_bytes()
        );
    }
    let (catalog, mut governed) = county_review_tests::organized_candidate();
    county_review_execution::resolve(&mut governed, &catalog, &resolver, Some(&terms()))
        .expect("the county's period resolves with the Commission");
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
    let counted = hold(
        &state,
        &config,
        &facts,
        &[filing(Road::WithoutAffiliation, 40)],
        &[challenger(&state)],
    );
    let governed = with(&state, counted.government);
    let refused =
        county_government::hold_government(None, &config, &governed, &facts, &[], &[], &[], || {
            Ok(pay())
        })
        .expect_err("a government needs the Commission's terms");
    assert_eq!(
        refused,
        MaterialWorldError::CountyReview(CountyReviewRegisterError::Government)
    );
    let quiet =
        county_government::hold_government(None, &config, &state, &facts, &[], &[], &[], || {
            panic!("a game without the Commission reads no pay")
        })
        .expect("a game without the Commission holds no government");
    assert_eq!(quiet.government, None);
}

#[test]
fn a_count_cannot_wait_past_its_seating_or_beside_another() {
    let (config, state, facts) = period(51);
    let filed = challenger(&state);
    let candidacy = filing(Road::WithoutAffiliation, 40);
    let counted = hold(
        &state,
        &config,
        &facts,
        std::slice::from_ref(&candidacy),
        std::slice::from_ref(&filed),
    );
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
            std::slice::from_ref(&candidacy),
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
    let candidacy = [filing(Road::WithoutAffiliation, 40)];
    let first = hold(
        &state,
        &config,
        &facts,
        &candidacy,
        std::slice::from_ref(&filed),
    );
    let second = hold(
        &state,
        &config,
        &facts,
        &candidacy,
        std::slice::from_ref(&filed),
    );
    assert_eq!(first, second);
    let encode = |held: &HeldGovernment| {
        babylon_practice_contract::encode_county_review_state(&with(
            &state,
            held.government.clone(),
        ))
        .expect("the state encodes")
    };
    assert_eq!(encode(&first), encode(&second));

    // The county's section with a count waiting survives the register's own bytes.
    let (catalog, mut prepared) = county_review_tests::organized_candidate();
    let resolver = county_review_tests::resolver();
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
        prepared
            .sealed(&catalog, &resolver)
            .canonical_bytes()
            .to_vec(),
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
    let (catalog, mut prepared) = county_review_tests::organized_candidate();
    let resolver = county_review_tests::resolver();
    let config = county_review_tests::config(1);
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
    let digest = prepared.sealed(&catalog, &resolver).digest();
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
        prepared.sealed(&catalog, &resolver).digest(),
        digest,
        "charging twice is one use"
    );
}

#[test]
fn the_events_carry_their_causes() {
    const COUNTY: u64 = 900;
    let (config, state, facts) = period(51);
    let counted = hold(
        &state,
        &config,
        &facts,
        &[filing(Road::WithoutAffiliation, 40)],
        &[challenger(&state)],
    );
    let after = counted.government.expect("a count was taken");
    let waiting = after.waiting.clone().expect("the count waits");
    let filed =
        county_government::government_events(None, Some(&after), Some(&terms()), 51, COUNTY, 3)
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

    let quiet = county_government::government_events(
        Some(&after),
        Some(&after),
        Some(&terms()),
        52,
        COUNTY,
        0,
    )
    .expect("52 files nothing");
    assert!(quiet.events.is_empty() && quiet.decisions.is_empty());

    let (_, _, facts) = period(53);
    let seated = hold(
        &with(&state, Some(after.clone())),
        &config,
        &facts,
        &[],
        &[],
    )
    .government
    .expect("the government stays");
    let filed = county_government::government_events(
        Some(&after),
        Some(&seated),
        Some(&terms()),
        53,
        COUNTY,
        0,
    )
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

    let none = county_government::government_events(None, None, Some(&terms()), 51, COUNTY, 0)
        .expect("no government files nothing");
    assert!(none.events.is_empty() && none.decisions.is_empty());
}

#[test]
fn the_county_pays_a_crew_its_accrued_wages_shared_among_its_people() {
    let (_, prepared) = county_review_tests::organized_candidate();
    let closed = prepared.register().state();
    let (config, state, _) = period(1);
    let mut labor = labor(&prepared);
    // The paid world's employer pays its three people 640 hours at $24: no whole number each.
    assert_eq!(labor.crews[0].opening_at_work, 3);
    assert_eq!(labor.crews[0].accrued_wages_micros, 640 * CREW_RATE_MICROS);
    let paid = county_government::county_pay(&config, &labor, closed)
        .expect("the county reads an uneven crew's pay");
    assert_eq!(
        paid,
        vec![CountyCrewPay {
            crew: 0,
            hourly_micros: CREW_RATE_MICROS,
            wages_micros: 640 * CREW_RATE_MICROS,
        }],
        "the crew's wages, at the rate they accrued at"
    );
    let shares = babylon_practice_contract::county_pay_shares(&state.roster, &paid[0])
        .expect("the roster shares the crew's pay");
    let hours: Vec<(u64, u64)> = shares
        .iter()
        .map(|run| (run.households * u64::from(run.key.at_work), run.hours))
        .collect();
    assert_eq!(
        shares
            .iter()
            .map(|run| i128::from(run.households) * run.wages_micros)
            .sum::<i128>(),
        640 * CREW_RATE_MICROS,
        "the households' shares add up to the crew's wages: {hours:?}"
    );
    labor.crews[0].accrued_wages_micros = 0;
    assert_eq!(
        county_government::county_pay(&config, &labor, closed),
        Ok(Vec::new()),
        "a crew paid nothing has no row"
    );
}

#[test]
fn the_county_pays_a_crew_at_the_rate_the_period_paid_it() {
    let (_, prepared) = county_review_tests::organized_candidate();
    let (config, _, _) = period(1);
    let mut labor = labor(&prepared);
    labor.crews[0].accrued_wages_micros = 3 * 160 * CREW_RATE_MICROS;
    // The close sets the crew's rate for the next period: here $30, where the period paid $24.
    let mut closed = prepared.register().state().clone();
    let CircuitAccounting::Monetary(economy) = &mut closed.accounting else {
        panic!("the paid world keeps monetary books");
    };
    let crew = StaffingMemberId::from_bytes(config.crews[0].crew_id);
    let terms = economy
        .employment
        .iter_mut()
        .find(|terms| terms.member_id == crew)
        .expect("the crew has employment terms");
    terms.compensation = LaborCompensation::Wage(Currency::from_micro_units(FLOOR_MICROS));
    assert_eq!(
        labor.paid[0],
        Some(LaborCompensation::Wage(Currency::from_micro_units(
            CREW_RATE_MICROS
        ))),
        "the crew's labor-use receipt holds the rate its wages accrued at"
    );
    assert_eq!(
        county_government::county_pay(&config, &labor, &closed),
        Ok(pay()),
        "the county paid the crew at the rate its wages accrued at, not the rate the close set"
    );
}

/// The labor facts of the closed period 1 of the county world.
fn labor(prepared: &PreparedMaterialWorld) -> CountyLaborFacts {
    prepared
        .county_labor_facts()
        .expect("the opening had a county")
        .clone()
}

/// The challenger's slate and filing carried through a cycle under the Commission's party lines,
/// from `filed_at` to the seating at 53: the government after each period of `periods`.
fn cycle(road: Road, filed_at: u64, periods: &[u64]) -> Vec<(u64, HeldGovernment)> {
    let terms = terms_on_lines();
    let (config, mut state, facts) = period(filed_at);
    let known = challenger(&state);
    let mut held = Vec::new();
    let first = hold_under(
        &terms,
        &state,
        &config,
        &facts,
        &[filing(road, filed_at)],
        &[],
    );
    state = with(&state, first.government.clone());
    held.push((filed_at, first));
    for at in periods {
        let (_, _, facts) = period(*at);
        let next = hold_under(
            &terms,
            &state,
            &config,
            &facts,
            &[],
            std::slice::from_ref(&known),
        );
        state = with(&state, next.government.clone());
        held.push((*at, next));
    }
    held
}

fn government_at(held: &[(u64, HeldGovernment)], at: u64) -> CountyGovernment {
    held.iter()
        .find(|(period, _)| *period == at)
        .and_then(|(_, held)| held.government.clone())
        .expect("a government is kept")
}

/// The general at 51 and the seating at 53, for a nominee who stands alone on seat 1's ballot.
fn the_nominee_alone_is_elected_and_seated(held: &[(u64, HeldGovernment)]) {
    let at_51 = government_at(held, 51);
    let waiting = at_51
        .waiting
        .clone()
        .expect("the general waits for its seating");
    assert_eq!(
        waiting.count.seats,
        vec![],
        "no seat's general has two slates"
    );
    assert_eq!(
        waiting.unopposed,
        vec![Elected {
            seat: 1,
            organization: CHALLENGER,
            line: Some(PartyLine::LargerParty),
        }],
        "the nominee alone takes seat 1; the incumbents keep the others uncounted"
    );
    assert_eq!((at_51.candidacies.len(), at_51.nominees.len()), (0, 0));

    let at_53 = government_at(held, 53);
    assert_eq!(at_53.waiting, None);
    let seat = at_53.body.seats[0];
    assert_eq!(
        (
            seat.organization,
            seat.line,
            seat.seated_period,
            seat.term_ends_period
        ),
        (CHALLENGER, Some(PartyLine::LargerParty), 53, 105)
    );
    assert_eq!(at_53.body.seats[8].line, Some(PartyLine::SmallerParty));
    assert_eq!(at_53.body.held_by(), Ok(Some(INCUMBENTS)));
}

/// F.3 step 13, on the road through the larger party's primary (design B.9.6): the primary is
/// counted at 47, its nominees are news at 48, the general at 51 has the nominee alone on seat 1's
/// ballot, and the nominee is seated at 53 on the larger party's line.
#[test]
fn the_primary_at_47_names_its_nominees_at_48_and_the_general_at_51_seats_them_at_53() {
    let held = cycle(LARGER, 40, &[44, 46, 47, 48, 49, 51, 52, 53]);
    let at_44 = government_at(&held, 44);
    assert_eq!(
        at_44.candidacies,
        vec![filing(LARGER, 40)],
        "the incumbents hold every seat, so they file against none"
    );
    assert_eq!(
        held[2].1.votes,
        Vec::<HourCharge>::new(),
        "46 counts nothing"
    );

    let (_, at_47) = &held[3];
    let primary = at_47
        .government
        .as_ref()
        .and_then(|government| government.primary.clone())
        .expect("the primary is counted at 47");
    assert_eq!(
        (
            primary.election_year,
            primary.counted_period,
            primary.news_period
        ),
        (2028, 47, 48)
    );
    let [contested] = primary.count.count.seats.as_slice() else {
        panic!(
            "only seat 1's larger primary has two slates: {:?}",
            primary.count.count.seats
        );
    };
    assert_eq!(
        (contested.seat, contested.primary, contested.standing),
        (1, Some(PartyLine::LargerParty), Some(INCUMBENTS)),
        "the payroll's standing vote is the body's holder's, where it stands"
    );
    assert_eq!(contested.winner, CHALLENGER);
    assert_eq!(
        at_47.votes, primary.count.count.hour_charges,
        "the primary's hours are charged at 47"
    );
    assert_ne!(at_47.votes, Vec::<HourCharge>::new());
    assert_eq!(
        at_47
            .government
            .as_ref()
            .map(|government| government.nominees.clone()),
        Some(vec![]),
        "the nominees are not news before 48"
    );

    let at_48 = government_at(&held, 48);
    assert_eq!(
        at_48.primary,
        Some(primary),
        "the primary is news, so its count can be read in its news period"
    );
    assert_eq!(at_48.nominees.len(), 15, "a nominee on each seat's line");
    assert_eq!(
        at_48.nominees[0],
        Nominee {
            seat: 1,
            line: PartyLine::LargerParty,
            organization: CHALLENGER,
        }
    );
    assert!(at_48.nominees[1..]
        .iter()
        .all(|nominee| nominee.organization == INCUMBENTS));

    let at_49 = government_at(&held, 49);
    assert_eq!(at_49.primary, None, "the news is over");
    assert_eq!(at_49.nominees, at_48.nominees, "the nominees still stand");

    the_nominee_alone_is_elected_and_seated(&held);
}

/// The roads decided in November (design B.9.6): in the smaller party's primary the challenger is
/// its line's nominee unopposed, and without affiliation it files at the qualifying period; either
/// way the general at 51 counts it against the incumbents, the larger party's nominee.
#[test]
fn on_the_smaller_partys_road_and_without_affiliation_the_general_decides() {
    for (road, filed_at, line) in [
        (SMALLER, 44, Some(PartyLine::SmallerParty)),
        (Road::WithoutAffiliation, 47, None),
    ] {
        let periods: Vec<u64> = [47, 48, 51, 53]
            .into_iter()
            .filter(|at| *at > filed_at)
            .collect();
        let held = cycle(road, filed_at, &periods);
        let at_47 = government_at(&held, 47);
        let primary = at_47.primary.clone().expect("the primary is held");
        assert_eq!(
            primary.count.count.seats,
            vec![],
            "no primary has two slates: {road:?}"
        );
        let at_51 = government_at(&held, 51);
        let waiting = at_51.waiting.clone().expect("the general is counted");
        let [counted] = waiting.count.seats.as_slice() else {
            panic!("seat 1 is counted: {:?}", waiting.count.seats);
        };
        assert_eq!(
            counted
                .slates
                .iter()
                .map(|slate| (slate.organization, slate.line))
                .collect::<Vec<_>>(),
            vec![
                (INCUMBENTS, Some(PartyLine::LargerParty)),
                (CHALLENGER, line)
            ],
            "{road:?}"
        );
        assert_eq!(counted.winner, CHALLENGER);
        let at_53 = government_at(&held, 53);
        assert_eq!(
            (at_53.body.seats[0].organization, at_53.body.seats[0].line),
            (CHALLENGER, line),
            "{road:?}"
        );
    }
}

/// The government after the 2028 cycle with the challenger seated in seat 1, won without party
/// affiliation.
fn challenger_seated() -> (CountyReviewConfig, CountyReviewState) {
    let held = cycle(Road::WithoutAffiliation, 47, &[48, 51, 53]);
    let (config, state, _) = period(53);
    (config, with(&state, Some(government_at(&held, 53))))
}

/// B.9.7, E.9: at the next filing period the incumbents file against the seat the organization
/// holds, in the primary of its opening line, as an organization's act whose fee is named and not
/// moved; while it holds none they file nothing. An organization that does not file again loses
/// the seat at the next seating.
#[test]
fn the_incumbents_file_against_a_seat_the_organization_holds_at_the_next_filing_period() {
    const COUNTY: u64 = 900;
    let terms = terms_on_lines();
    let (config, seated) = challenger_seated();
    let (_, _, facts) = period(95);
    let quiet = hold_under(&terms, &seated, &config, &facts, &[], &[]);
    assert_eq!(
        quiet.government, seated.government,
        "nothing before the filing period"
    );

    let (_, _, facts) = period(96);
    let filed = hold_under(&terms, &seated, &config, &facts, &[], &[]);
    let after = filed.government.clone().expect("the government stays");
    let against = Candidacy {
        organization: INCUMBENTS,
        seat: 1,
        road: LARGER,
        filing: Filing::Filed { period: 96 },
    };
    assert_eq!(
        after.candidacies,
        vec![against],
        "seat 1 was won without affiliation and is contested on its opening line"
    );
    let events = county_government::government_events(
        seated.government.as_ref(),
        Some(&after),
        Some(&terms),
        96,
        COUNTY,
        2,
    )
    .expect("the filing's events");
    let [act] = events.events.as_slice() else {
        panic!("one act: {:?}", events.events);
    };
    assert_eq!(act.kind, EventKind::Act);
    assert_eq!(act.actor, Some(EventActor::Organization(INCUMBENTS)));
    assert_eq!(act.ordinal, 2);
    assert_eq!(
        act.cost,
        EventCost {
            hours: INCUMBENTS_FILING_HOURS,
            money_micros: MICHIGAN_COUNTY_FILING_FEE_MICROS,
        }
    );
    assert_eq!(
        act.writes,
        vec!["county_candidacy_filed/1/larger_party".to_owned()]
    );
    assert_eq!(events.decisions.len(), 1);
    assert_eq!(events.decisions[0].kind, DecisionKind::CountyFiling);
    assert_eq!(
        filed.votes,
        Vec::<HourCharge>::new(),
        "the filing takes nobody's hours"
    );

    // The organization does not file again: the incumbents are the larger party's nominee
    // unopposed at 99 and take the seat back at the seating of 105.
    let mut state = with(&seated, filed.government);
    let mut last = None;
    for at in [99, 100, 103, 105] {
        let (_, _, facts) = period(at);
        let next = hold_under(&terms, &state, &config, &facts, &[], &[]);
        state = with(&state, next.government.clone());
        last = next.government;
    }
    let back = last.expect("the government stays");
    assert_eq!(
        (back.body.seats[0].organization, back.body.seats[0].line),
        (INCUMBENTS, Some(PartyLine::LargerParty))
    );
    assert_eq!(back.body.seats_held_by(CHALLENGER), 0);
}

/// A filing, a primary, a count and a seating change seats, not rows (design D.3, F.3 steps 5 and
/// 13): the law the body enacted before the filing period stands in the government after the
/// incumbents file at 96, through the primary, the nominees' news and the general count, and after
/// they take the seat back at the seating of 105. Each period runs the government's step and then
/// the law's, in the order of the county's period.
#[test]
fn the_law_enacted_before_the_filing_period_stands_through_the_filing_and_the_seating() {
    let terms = terms_on_lines();
    let (config, seated) = challenger_seated();
    let law = CountyLaw {
        enacted: vec![county_floor()],
        ..CountyLaw::default()
    };
    let mut state = with(
        &seated,
        seated
            .government
            .clone()
            .map(|government| CountyGovernment {
                law: law.clone(),
                ..government
            }),
    );
    assert_eq!(
        babylon_practice_contract::validate_county_review_state(&config, &state),
        Ok(()),
        "the county holds its law"
    );
    for at in [96, 99, 100, 103, 105] {
        let (_, _, facts) = period(at);
        let held = hold_under(&terms, &state, &config, &facts, &[], &[]);
        let government = super::county_law::hold_law(Some(&terms), held.government, None, at)
            .expect("the county's law holds")
            .expect("the government stays");
        assert_eq!(government.law, law, "the law stands at {at}");
        if at == 96 {
            assert_eq!(
                government.candidacies.len(),
                1,
                "the incumbents filed against seat 1 at 96"
            );
        }
        state = with(&state, Some(government));
    }
    let back = state.government.clone().expect("the government stays");
    assert_eq!(
        back.body.seats_held_by(CHALLENGER),
        0,
        "the seat changed hands at 105"
    );
    assert!(back.candidacies.is_empty() && back.waiting.is_none());
    assert_eq!(
        babylon_practice_contract::validate_county_review_state(&config, &state),
        Ok(())
    );
}

/// The government at the seating of 105, after the challenger, seated in seat 1 at 53, moves
/// `bill` at `moved` (104, the period before, or 105 itself) and does not file again: the
/// incumbents file at 96 and take the seat back at the seating of 105. Each period runs the
/// government's step and then the law's, in the order of the county's period.
fn unseated_at_105_with_a_bill_moved_at(moved: u64, bill: &LawRow) -> CountyGovernment {
    let terms = terms_on_lines();
    let (_, mut state) = challenger_seated();
    let motion = |at: u64| {
        (at == moved).then(|| babylon_practice_contract::CountyMotion {
            moved_period: moved,
            mover: CHALLENGER,
            receipt_id: [7; 32],
            bill: bill.clone(),
        })
    };
    for at in [96, 99, 100, 103, 104, 105] {
        let (config, _, facts) = period(at);
        let held = hold_under(&terms, &state, &config, &facts, &[], &[]);
        let government = super::county_law::hold_law(Some(&terms), held.government, motion(at), at)
            .expect("the county's law holds")
            .expect("the government stays");
        if at == 104 {
            assert_eq!(government.body.seats_held_by(CHALLENGER), 1);
        }
        state = with(&state, Some(government));
        assert_eq!(
            babylon_practice_contract::validate_county_review_state(&config, &state),
            Ok(()),
            "the county holds its government at {at}"
        );
    }
    let government = state.government.expect("the government stays");
    assert_eq!(
        government.body.seats_held_by(CHALLENGER),
        0,
        "the seat changed hands at 105"
    );
    government
}

/// A bill moved by the challenger at `moved`, in force two periods after.
fn bill_moved_at(moved: u64) -> LawRow {
    let from = moved + 2;
    LawRow {
        value: LawValue::Floor(vec![FloorStep {
            from_period: from,
            hourly_micros: FLOOR_MICROS,
        }]),
        effective: LawEffective { from, until: None },
        ..county_floor()
    }
}

/// Design D.3, the first path: a bill moved at 104 by the organization that loses its last seat at
/// the seating of 105 lapses at 105. The body takes no roll call, nothing is enacted, and the
/// county files the lapse, citing the motion; the period closes.
#[test]
fn a_bill_moved_before_the_seating_that_unseats_its_mover_lapses() {
    const COUNTY: u64 = 900;
    let bill = bill_moved_at(104);
    let government = unseated_at_105_with_a_bill_moved_at(104, &bill);
    let law = &government.law;
    assert_eq!(law.motion, None);
    assert_eq!(law.roll_call, None, "no roll call was taken");
    assert_eq!(law.enacted, Vec::new());
    let [lapse] = law.lapsed.as_slice() else {
        panic!("one motion lapsed: {:?}", law.lapsed);
    };
    assert_eq!(
        (
            lapse.lapsed_period,
            lapse.motion.moved_period,
            &lapse.motion.bill
        ),
        (105, 104, &bill)
    );
    let filed = super::county_law::law_events(Some(&government), 105, COUNTY, 0, None)
        .expect("the lapse's events");
    assert_eq!(
        filed
            .events
            .iter()
            .map(|event| event.writes.join(","))
            .collect::<Vec<_>>(),
        vec!["county_motion_lapsed/county_pay_floor/mover_holds_no_seat".to_owned()]
    );
    assert_eq!(filed.decisions[0].kind, DecisionKind::CountyMotionLapsed);
}

/// Design D.3, the second path: a bill moved at 105, the period whose seating takes the mover's
/// last seat, lapses in 105. The motion is news, then its lapse.
#[test]
fn a_bill_moved_in_the_seating_period_that_unseats_its_mover_lapses() {
    const COUNTY: u64 = 900;
    let bill = bill_moved_at(105);
    let government = unseated_at_105_with_a_bill_moved_at(105, &bill);
    let law = &government.law;
    assert_eq!((&law.motion, &law.roll_call), (&None, &None));
    assert_eq!(law.enacted, Vec::new());
    let [lapse] = law.lapsed.as_slice() else {
        panic!("one motion lapsed: {:?}", law.lapsed);
    };
    assert_eq!((lapse.lapsed_period, lapse.motion.moved_period), (105, 105));
    let act = EventId([42; 32]);
    let filed = super::county_law::law_events(Some(&government), 105, COUNTY, 0, Some(act))
        .expect("the motion's and the lapse's events");
    assert_eq!(
        filed
            .events
            .iter()
            .map(|event| event.writes.join(","))
            .collect::<Vec<_>>(),
        vec![
            format!("county_motion/county_pay_floor/{CHALLENGER}"),
            "county_motion_lapsed/county_pay_floor/mover_holds_no_seat".to_owned(),
        ]
    );
}

/// B.9.5, E.9: the organization files again in the larger party's primary but reaches nobody. The
/// households the county pays vote for the body's holder, the incumbents, who stand there.
#[test]
fn while_the_incumbents_hold_the_body_the_payroll_votes_for_them_in_the_primary() {
    let terms = terms_on_lines();
    let (config, seated) = challenger_seated();
    let (_, _, facts) = period(96);
    let filed = hold_under(&terms, &seated, &config, &facts, &[filing(LARGER, 96)], &[]);
    let state = with(&seated, filed.government);
    let (_, _, facts) = period(99);
    let counted = hold_under(&terms, &state, &config, &facts, &[], &[unheard()]);
    let primary = counted
        .government
        .and_then(|government| government.primary)
        .expect("the primary is counted at 99");
    let [contested] = primary.count.count.seats.as_slice() else {
        panic!("seat 1's larger primary is contested");
    };
    assert_eq!(
        contested.holder, CHALLENGER,
        "the organization holds the seat"
    );
    assert_eq!(
        contested.standing,
        Some(INCUMBENTS),
        "the payroll's vote is the body's holder's"
    );
    assert!(contested.votes_for(INCUMBENTS) > 0);
    assert_eq!(contested.votes_for(CHALLENGER), 0);
    assert_eq!(contested.winner, INCUMBENTS);
}

#[test]
fn the_primary_and_the_nominees_news_are_the_countys_acts_citing_the_primary() {
    const COUNTY: u64 = 900;
    let terms = terms_on_lines();
    let held = cycle(LARGER, 40, &[47, 48]);
    let before = government_at(&held, 40);
    let at_47 = government_at(&held, 47);
    let primary = at_47.primary.clone().expect("the primary waits");
    let filed = county_government::government_events(
        Some(&before),
        Some(&at_47),
        Some(&terms),
        47,
        COUNTY,
        0,
    )
    .expect("the primary's events");
    assert_eq!(filed.events.len(), 2, "the primary and its contested seat");
    assert_eq!(
        filed.events[0].actor,
        Some(EventActor::StateApparatus(COUNTY))
    );
    assert_eq!(
        filed.events[0].causes,
        vec![EventCause::Decision(primary.digest())]
    );
    assert_eq!(filed.decisions.len(), 1);
    assert_eq!(filed.decisions[0].kind, DecisionKind::CountyElection);
    let at_48 = government_at(&held, 48);
    let news = county_government::government_events(
        Some(&at_47),
        Some(&at_48),
        Some(&terms),
        48,
        COUNTY,
        0,
    )
    .expect("the nominees' events");
    assert_eq!(news.events.len(), 16, "the news and its 15 nominees");
    assert_eq!(
        news.events[0].causes,
        vec![EventCause::Decision(primary.digest())]
    );
    assert_eq!(
        news.events[1].writes,
        vec![format!("county_nominee/1/larger_party/{CHALLENGER}")]
    );
}

#[test]
fn the_primary_path_replays_to_the_same_bytes() {
    let first = cycle(LARGER, 40, &[47, 48, 51, 53]);
    let second = cycle(LARGER, 40, &[47, 48, 51, 53]);
    let (_, state, _) = period(53);
    for ((at, a), (_, b)) in first.iter().zip(&second) {
        assert_eq!(a, b, "{at}");
        let encode = |held: &HeldGovernment| {
            babylon_practice_contract::encode_county_review_state(&with(
                &state,
                held.government.clone(),
            ))
            .expect("the state encodes")
        };
        assert_eq!(encode(a), encode(b), "{at}");
        assert_eq!(
            babylon_practice_contract::decode_county_review_state(&encode(a))
                .expect("the state decodes")
                .government,
            a.government,
            "{at}"
        );
    }
}

/// B.9.6, E.9: a campaign ends at its general count, and a programme is the cycle's. The campaign
/// of 2028 is no slate at the primary of 2032; the campaign declared for 2032 starts with no door
/// and no workplace, so its reach is its members' alone.
#[test]
fn a_campaign_ends_at_the_general_count_and_the_next_cycles_reach_starts_from_members() {
    use babylon_practice_contract::{
        OrganizationMemberId, OrganizerCampaign, OrganizerCandidacy, OrganizerMemberHours,
        OrganizerProgramme, OrganizerRate,
    };
    let (config, state, _) = period(99);
    let campaign = |year: u16, declared_period: u64, doors: u64| OrganizerCampaign {
        declared_period,
        declared_by: [3; 32],
        election_year: year,
        programme: OrganizerProgramme {
            county_pay_floor: Some(OrganizerRate {
                hourly_micros: FLOOR_MICROS,
            }),
            order_when_short: None,
            private_pay_floor: None,
            street_policing: None,
            county_relief: None,
        },
        candidacies: vec![OrganizerCandidacy {
            seat: 1,
            member: OrganizationMemberId::derive(CHALLENGER, [1; 32]),
            road: LARGER,
            filed_period: declared_period,
            receipt_id: [4; 32],
        }],
        members_to: OrganizerMemberHours::Workplaces,
        doors,
        workplaces: vec![],
    };
    let slate_of = |campaign: &OrganizerCampaign, at: u64| {
        county_government::campaign_slate(
            &terms_on_lines(),
            &config,
            &state.roster,
            &county_government::CampaignReach {
                organization: CHALLENGER,
                home_seat: 1,
                campaign,
                members: None,
            },
            at,
        )
        .expect("the campaign reads")
    };
    let old = campaign(2028, 4, 500);
    assert!(slate_of(&old, 47).is_some(), "a slate at its own primary");
    assert!(slate_of(&old, 51).is_some(), "and at its own general");
    assert_eq!(
        slate_of(&old, 99),
        None,
        "no slate at the next cycle's primary"
    );
    let new = campaign(2032, 60, 0);
    let fresh = slate_of(&new, 99).expect("the new campaign's slate");
    assert_eq!(
        fresh.reach.rows,
        vec![],
        "no door and no workplace yet: members alone"
    );
}

/// Step 3's gap: a seat won at a seating is written into the organization's election book, so it
/// can move a bill; a seat lost is taken out; nothing is written while nothing changes.
#[test]
fn the_seats_the_organization_holds_are_written_into_its_book() {
    let (organizer, mut state) = super::pay_fight_tests::funded_organizer();
    let organizer = super::campaign_fee_tests::campaigning_with(organizer);
    state.election = Some(OrganizerElectionBook::default());
    let terms = CountyGovernmentTerms {
        incumbents: INCUMBENTS,
        ..terms()
    };
    let opening = county_government::standing_body(&terms, 53).expect("the body stands");
    let mut won = CountyGovernment::standing(opening.clone());
    won.body = won
        .body
        .with_seat(babylon_practice_contract::Seat {
            organization: organizer.controlled_actor_id,
            ..opening.seats[2]
        })
        .expect("seat 3 is won");
    assert_eq!(
        county_government::held_seats(Some(&terms), None, Some((&organizer, &state))),
        None,
        "no government: the incumbents hold every seat"
    );
    let seated =
        county_government::held_seats(Some(&terms), Some(&won), Some((&organizer, &state)))
            .expect("the book changes");
    assert_eq!(
        seated.election.as_ref().map(|book| book.seats.clone()),
        Some(vec![3])
    );
    assert_eq!(
        county_government::held_seats(Some(&terms), Some(&won), Some((&organizer, &seated))),
        None,
        "nothing changes"
    );
    let lost = CountyGovernment::standing(opening);
    let unseated =
        county_government::held_seats(Some(&terms), Some(&lost), Some((&organizer, &seated)))
            .expect("the book changes");
    assert_eq!(unseated.election.map(|book| book.seats), Some(vec![]));
    assert_eq!(
        county_government::held_seats(None, Some(&won), Some((&organizer, &state))),
        None,
        "a game without the Commission writes nothing"
    );
}
