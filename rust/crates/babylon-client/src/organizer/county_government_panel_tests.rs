//! The county government's decision bodies on a god-mode event page open on their rows: a count on
//! each seat's totals and household rows, a roll call on each seat's vote, the incumbents' filing on
//! each candidacy, a row of law on what it sets and a lapsed bill on why it lapsed. Outside god mode
//! a decision is only its kind.
use crate::navigation::GodMode;
use crate::organizer::event_page::{self, PeriodRecord};
use babylon_persistence::CampaignNames;
use babylon_practice_contract::{
    Band, BodyCount, Candidacy, CausalEvent, CountyCount, CountyDebtOrder, CountyLapsedMotion,
    CountyMotion, CountyPrimary, CountyRollCall, DecisionKind, Elected, EnactingAct, EventActor,
    EventCause, EventCost, EventDecision, EventId, EventKind, EventTarget, Filing,
    IncumbentsFiling, LapseReason, LawEffective, LawJurisdiction, LawRow, LawValue, Lever, Nominee,
    PartyLine, PositionKey, PrimaryCount, Road, RollCall, RowCount, SeatCount, SeatRollCall,
    SeatVote, SlateVotes,
};
use serde::Serialize;

const COUNTY: LawJurisdiction = LawJurisdiction::Place(*b"26163");
const INCUMBENTS: u64 = 900_900;
const ORGANIZATION: u64 = 90;
const DIGEST: [u8; 32] = [0x5e; 32];

/// The page of a period whose one act cites one decision of `kind` with `body`.
fn page_of<T: Serialize>(kind: DecisionKind, body: &T, god_mode: GodMode) -> String {
    let decision = EventDecision::from_body(DIGEST, kind, body).expect("the body serializes");
    let event = CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::StateApparatus(4)),
        cell: None,
        practice: None,
        target: Some(EventTarget::Actor(EventActor::StateApparatus(4))),
        site: None,
        causes: vec![EventCause::Decision(DIGEST)],
        draws: vec![],
        writes: vec![],
        cost: EventCost {
            hours: 0,
            money_micros: 0,
        },
        period: 48,
        ordinal: 0,
    };
    event_page::page(
        &PeriodRecord {
            period: 48,
            events: &[event],
            decisions: &[decision],
            names: &CampaignNames::default(),
        },
        None,
        god_mode,
    )
}

fn key(group: u32) -> PositionKey {
    PositionKey {
        group,
        band: Band::Bottom50,
        crew: None,
        at_work: 1,
        seeking: 0,
        units: 0,
    }
}

fn contest(primary: Option<PartyLine>) -> SeatCount {
    SeatCount {
        seat: 4,
        primary,
        holder: INCUMBENTS,
        standing: Some(INCUMBENTS),
        slates: vec![
            SlateVotes {
                organization: INCUMBENTS,
                line: primary,
                votes: 70,
            },
            SlateVotes {
                organization: ORGANIZATION,
                line: primary,
                votes: 40,
            },
        ],
        rows: vec![
            RowCount {
                key: key(0),
                households: 100,
                reached: 35,
                kept: 10,
                switched: 30,
                without_hours: 5,
            },
            RowCount {
                key: key(1),
                households: 80,
                reached: 10,
                kept: 60,
                switched: 10,
                without_hours: 0,
            },
        ],
        winner: INCUMBENTS,
    }
}

fn floor() -> LawRow {
    LawRow {
        jurisdiction: COUNTY,
        lever: Lever::CountyPayFloor,
        scope: Lever::CountyPayFloor.scope(),
        value: LawValue::Floor(vec![babylon_practice_contract::FloorStep {
            from_period: 62,
            hourly_micros: 30_000_000,
        }]),
        band: None,
        effective: LawEffective {
            from: 62,
            until: None,
        },
        enacting_act: EnactingAct::Event(EventId([7; 32])),
    }
}

fn motion() -> CountyMotion {
    CountyMotion {
        moved_period: 60,
        mover: ORGANIZATION,
        receipt_id: [3; 32],
        bill: floor(),
    }
}

#[test]
fn a_primary_count_opens_on_each_row_and_names_its_nominee() {
    let primary = CountyPrimary {
        election_year: 2028,
        counted_period: 47,
        news_period: 48,
        count: PrimaryCount {
            count: BodyCount {
                body: COUNTY,
                seats: vec![contest(Some(PartyLine::LargerParty))],
                hour_charges: Vec::new(),
            },
            nominees: vec![Nominee {
                seat: 4,
                line: PartyLine::LargerParty,
                organization: INCUMBENTS,
            }],
        },
    };
    let page = page_of(DecisionKind::CountyElection, &primary, GodMode::On);
    for words in [
        "    THE PRIMARY OF 2028 · counted in period 47 · news in period 48",
        "    Seat 4 · the larger party's primary · held by organization 900900 · the payroll's standing vote goes to organization 900900",
        "    Totals · organization 900900 on the larger party's line · 70 votes · organization 90 on the larger party's line · 40 votes",
        "    Won by organization 900900",
        "    Nominee · seat 4 · on the larger party's line · organization 900900",
    ] {
        assert!(page.lines().any(|line| line == words), "{words:?} is missing: {page}");
    }
    assert!(
        page.contains("100 households · 10 kept what they have · 30 switched to the slate that reached them · 5 would have voted and had no hour left · 55 stayed home · 65 never reached by any slate"),
        "the first row opens with who kept, switched, had no hour, stayed home and was never reached: {page}"
    );
    assert!(
        page.contains("80 households · 60 kept what they have · 10 switched to the slate that reached them · 0 would have voted and had no hour left · 10 stayed home · 70 never reached by any slate"),
        "{page}"
    );
}

#[test]
fn a_general_count_opens_on_each_row_and_the_seats_taken_without_a_count() {
    let count = CountyCount {
        election_year: 2028,
        counted_period: 51,
        seated_period: 53,
        count: BodyCount {
            body: COUNTY,
            seats: vec![contest(None)],
            hour_charges: Vec::new(),
        },
        unopposed: vec![Elected {
            seat: 9,
            organization: ORGANIZATION,
            line: None,
        }],
    };
    let page = page_of(DecisionKind::CountyElection, &count, GodMode::On);
    for words in [
        "    THE GENERAL ELECTION OF 2028 · counted in period 51 · seated in period 53",
        "    Seat 4 · the general election · held by organization 900900 · the payroll's standing vote goes to organization 900900",
        "    Seat 9 · taken without a count by organization 90 on no party's line",
    ] {
        assert!(page.lines().any(|line| line == words), "{words:?} is missing: {page}");
    }
    assert!(page.contains("55 stayed home"), "{page}");
}

#[test]
fn a_roll_call_opens_on_each_seat_s_vote() {
    let record = CountyRollCall {
        voted_period: 61,
        motion: motion(),
        roll_call: RollCall {
            mover: ORGANIZATION,
            bill: floor(),
            seats: vec![
                SeatRollCall {
                    seat: 1,
                    organization: ORGANIZATION,
                    vote: SeatVote::Aye,
                },
                SeatRollCall {
                    seat: 2,
                    organization: INCUMBENTS,
                    vote: SeatVote::Nay,
                },
            ],
            ayes: 1,
            nays: 1,
            passed: false,
            vetoed: false,
            overridden: false,
        },
    };
    let page = page_of(DecisionKind::CountyRollCall, &record, GodMode::On);
    for words in [
        "    THE ROLL CALL",
        "    The roll call of period 61 · on a pay floor for the county's own workers ($30.00 an hour from period 62) · moved by organization 90 in period 60",
        "    1 aye · 1 nay · FAILED",
        "      Seat 1 · organization 90 · aye",
        "      Seat 2 · organization 900900 · nay",
    ] {
        assert!(page.lines().any(|line| line == words), "{words:?} is missing: {page}");
    }
}

#[test]
fn the_filing_the_row_and_the_lapse_open_on_what_they_hold() {
    let filing = IncumbentsFiling {
        period: 148,
        candidacies: vec![Candidacy {
            organization: INCUMBENTS,
            seat: 1,
            road: Road::Primary(PartyLine::LargerParty),
            filing: Filing::Filed { period: 148 },
        }],
    };
    let page = page_of(DecisionKind::CountyFiling, &filing, GodMode::On);
    assert!(
        page.lines().any(|line| line
            == "    Seat 1 · organization 900900 · in the larger party's primary · filed in period 148"),
        "{page}"
    );
    let order = LawRow {
        lever: Lever::OrderWhenShort,
        scope: Lever::OrderWhenShort.scope(),
        value: LawValue::DebtOrder(CountyDebtOrder::Force),
        ..floor()
    };
    let page = page_of(DecisionKind::CountyLaw, &order, GodMode::On);
    assert!(
        page.lines().any(|line| line
            == "    THE ROW OF LAW · the county (26163) · the claim the county pays first when short · when short, it pays City PD's force first · in force from period 62"),
        "{page}"
    );
    let lapse = CountyLapsedMotion {
        lapsed_period: 61,
        motion: motion(),
        reason: LapseReason::MoverHoldsNoSeat,
    };
    let page = page_of(DecisionKind::CountyMotionLapsed, &lapse, GodMode::On);
    assert!(
        page.lines().any(|line| line
            == "    A bill lapsed in period 61 · a pay floor for the county's own workers · moved by organization 90 in period 60 · no roll call was taken, because its mover holds no seat"),
        "{page}"
    );
}

#[test]
fn outside_god_mode_a_count_is_only_its_kind() {
    let count = CountyCount {
        election_year: 2028,
        counted_period: 51,
        seated_period: 53,
        count: BodyCount {
            body: COUNTY,
            seats: vec![contest(None)],
            hour_charges: Vec::new(),
        },
        unopposed: Vec::new(),
    };
    let page = page_of(DecisionKind::CountyElection, &count, GodMode::Off);
    assert!(
        page.contains("decided by the households' votes in the county's election, seat by seat"),
        "{page}"
    );
    assert!(
        !page.contains("stayed home"),
        "no row outside god mode: {page}"
    );
}
