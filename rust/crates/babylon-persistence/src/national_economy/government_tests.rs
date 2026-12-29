//! The county's government as the readers show it (ADR364; elections and government design F.3
//! steps 6 and 14, G.3): the known-only view holds only what the organization knows, the full view
//! holds the whole count, a seat opens the county's ledger, and a value not held is refused by name.

use babylon_practice_contract::{
    Band, Body, BodyCount, Candidacy, CountyCount, CountyDebtOrder, CountyElectionCalendar,
    CountyGovernment, CountyGovernmentTerms, CountyLapsedMotion, CountyLaw, CountyMotion,
    CountyPrimary, CountyReviewCrew, CountyRollCall, Elected, EnactingAct, EventId, Filing,
    FloorStep, LapseReason, LawEffective, LawJurisdiction, LawRow, LawStatus, LawValue, LedgerLine,
    LedgerLineKind, Lever, Nominee, OrganizerElectionBook, OrganizerStrikeTerms, PartyLine,
    PartyTerms, PayMode, PositionKey, PrimaryCount, Road, RowCount, SeatCount, SlateVotes,
    GOVERNMENT_OPENING,
};

use super::{
    ClosedRoadKind, CountyGovernmentPage, CountyLedgerPage, CountyPaymentLine, CountySpending,
    GovernmentKnowledge, GovernmentReader, GovernmentSources, Known, NotHeld,
    OrganizationKnowledge,
};

/// The holder of every seat as the game opens. A fixture.
const INCUMBENTS: u64 = 900_900;
/// The organization that reads its own view. A fixture.
const ORGANIZATION: u64 = 7;
/// The period the primary of 2028 is counted in, and the period its nominees are news.
const PRIMARY: u64 = 47;
/// The period the general election of 2028 is counted in.
const GENERAL: u64 = 51;

fn terms() -> CountyGovernmentTerms {
    CountyGovernmentTerms {
        county: *b"26163",
        terms: babylon_practice_contract::wayne_county_commission_terms(),
        calendar: CountyElectionCalendar::new(GOVERNMENT_OPENING, 2024, 4)
            .expect("the Commission's calendar"),
        incumbents: INCUMBENTS,
        filing_fee_micros: babylon_practice_contract::MICHIGAN_COUNTY_FILING_FEE_MICROS,
        parties: Some(
            PartyTerms::new(
                babylon_practice_contract::michigan_parties(),
                babylon_practice_contract::wayne_county_commission_opening_lines(),
                babylon_practice_contract::MICHIGAN_QUALIFYING_PETITION_MINIMUM,
            )
            .expect("Wayne's party terms"),
        ),
    }
}

/// The county's one crew, at the workplace site `[4; 32]`, unit `[5; 32]`.
fn crews() -> Vec<CountyReviewCrew> {
    vec![CountyReviewCrew {
        crew_id: [1; 32],
        group: 0,
        site_id: [4; 32],
        unit_id: [5; 32],
        workplace_label: "Wayne General".to_owned(),
        pay_mode: PayMode::Wage,
    }]
}

/// A position: of the crew where `crew` is some, else out of the labor force.
fn key(band: Band, crew: Option<u32>) -> PositionKey {
    PositionKey {
        group: 0,
        band,
        crew,
        at_work: u16::from(crew.is_some()),
        seeking: 0,
        units: 0,
    }
}

/// A position the organization contacted.
fn contacted() -> PositionKey {
    key(Band::Bottom50, None)
}

/// A position at the crew's workplace, which the organization investigated.
fn at_workplace() -> PositionKey {
    key(Band::Next40, Some(0))
}

/// A position the organization knows nothing of.
fn unknown() -> PositionKey {
    key(Band::Next9, None)
}

fn row(key: PositionKey, kept: u64, switched: u64) -> RowCount {
    RowCount {
        key,
        households: 100,
        reached: switched,
        kept,
        switched,
        without_hours: 0,
    }
}

/// Seat 1's contest, the organization against the incumbents, with a row of each kind.
fn contest(primary: Option<PartyLine>) -> SeatCount {
    SeatCount {
        seat: 1,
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
            row(contacted(), 10, 30),
            row(at_workplace(), 20, 10),
            row(unknown(), 40, 0),
        ],
        winner: INCUMBENTS,
    }
}

fn county_floor(from: u64) -> LawRow {
    LawRow {
        jurisdiction: LawJurisdiction::Place(*b"26163"),
        lever: Lever::CountyPayFloor,
        scope: Lever::CountyPayFloor.scope(),
        value: LawValue::Floor(vec![FloorStep {
            from_period: from,
            hourly_micros: 30_000_000,
        }]),
        band: None,
        effective: LawEffective { from, until: None },
        enacting_act: EnactingAct::Event(EventId([7; 32])),
    }
}

fn private_floor(from: u64) -> LawRow {
    LawRow {
        lever: Lever::PrivatePayFloor,
        scope: Lever::PrivatePayFloor.scope(),
        ..county_floor(from)
    }
}

/// The Commission with the organization in the first `won` seats.
fn body_with(won: usize) -> Body {
    let mut body = terms().opening_body().expect("the Commission opens");
    for seat in body.seats.iter_mut().take(won) {
        seat.organization = ORGANIZATION;
        seat.seated_period = 53;
        seat.term_ends_period = 105;
    }
    body
}

/// The government of 2028 at the primary: the organization filed in the larger party's primary
/// for seat 1, which the primary counted at 47.
fn at_the_primary() -> CountyGovernment {
    CountyGovernment {
        candidacies: vec![Candidacy {
            organization: ORGANIZATION,
            seat: 1,
            road: Road::Primary(PartyLine::LargerParty),
            filing: Filing::Filed { period: 40 },
        }],
        primary: Some(CountyPrimary {
            election_year: 2028,
            counted_period: PRIMARY,
            news_period: PRIMARY + 1,
            count: PrimaryCount {
                count: BodyCount {
                    body: LawJurisdiction::Place(*b"26163"),
                    seats: vec![contest(Some(PartyLine::LargerParty))],
                    hour_charges: Vec::new(),
                },
                nominees: vec![Nominee {
                    seat: 1,
                    line: PartyLine::LargerParty,
                    organization: INCUMBENTS,
                }],
            },
        }),
        ..CountyGovernment::standing(body_with(0))
    }
}

/// The government of 2028 after the general count, waiting to seat the winners at 53.
fn after_the_general() -> CountyGovernment {
    CountyGovernment {
        waiting: Some(CountyCount {
            election_year: 2028,
            counted_period: GENERAL,
            seated_period: 53,
            count: BodyCount {
                body: LawJurisdiction::Place(*b"26163"),
                seats: vec![contest(None)],
                hour_charges: Vec::new(),
            },
            unopposed: vec![Elected {
                seat: 9,
                organization: ORGANIZATION,
                line: None,
            }],
        }),
        ..CountyGovernment::standing(body_with(0))
    }
}

fn ledger() -> CountyLedgerPage {
    CountyLedgerPage {
        cash_micros: 5_000_000_000,
        spending_limit_micros: 9_000_000_000,
        spending: None,
        lines: vec![LedgerLine {
            kind: LedgerLineKind::PublicWorkplace,
            label: "Wayne General".to_owned(),
            amount_micros: 2_000_000_000,
            first_class: true,
        }],
        debt: None,
    }
}

fn organization() -> GovernmentReader {
    GovernmentReader::Organization(OrganizationKnowledge {
        organization: ORGANIZATION,
        contacted: vec![contacted()],
        workplaces: vec![OrganizerStrikeTerms {
            site_id: [4; 32],
            unit_id: [5; 32],
        }],
    })
}

fn page(
    government: Option<&CountyGovernment>,
    period: u64,
    reader: &GovernmentReader,
) -> CountyGovernmentPage {
    let terms = terms();
    let crews = crews();
    super::county_government_page(
        &GovernmentSources {
            terms: &terms,
            government,
            crews: &crews,
            period,
            ledger: ledger(),
            book: Some(OrganizerElectionBook::default()),
            home_seat: Some(1),
        },
        reader,
    )
    .expect("the page reads")
}

/// The figures of a contest's rows that the page holds, by position.
fn held_rows(page: &CountyGovernmentPage, primary: bool) -> Vec<PositionKey> {
    let contests = if primary {
        &page.primary.as_ref().expect("the primary").contests
    } else {
        &page.general.as_ref().expect("the general").contests
    };
    contests[0]
        .rows
        .iter()
        .filter_map(|row| row.get().ok().map(|row| row.key))
        .collect()
}

#[test]
fn the_known_view_holds_only_what_the_organization_knows() {
    let government = at_the_primary();
    let known = page(Some(&government), PRIMARY, &organization());
    assert_eq!(known.knowledge, GovernmentKnowledge::KnownOnly);
    assert_eq!(known.organization, Some(ORGANIZATION));
    let primary = known.primary.as_ref().expect("the primary was counted");
    let contest = &primary.contests[0];
    assert_eq!((contest.seat, contest.holder), (1, INCUMBENTS));
    assert_eq!(
        contest.totals.get(),
        Err(NotHeld::CountTotals {
            news_period: PRIMARY + 1
        }),
        "the primary's count is news at 48"
    );
    assert_eq!(
        primary.nominees.get(),
        Err(NotHeld::Nominees {
            news_period: PRIMARY + 1
        })
    );
    assert_eq!(
        held_rows(&known, true),
        vec![contacted(), at_workplace()],
        "its count as far as it knows it: the rows it contacted and the workplace it investigated"
    );
    assert_eq!(
        contest.rows[2],
        Known::NotHeld(NotHeld::RowFigures { key: unknown() })
    );
    assert_eq!(
        known.candidacies, government.candidacies,
        "a filing is a public record"
    );
    assert_eq!(known.ledger, Known::NotHeld(NotHeld::CountyLedger));
}

#[test]
fn the_full_view_holds_the_whole_count() {
    let government = at_the_primary();
    let full = page(Some(&government), PRIMARY, &GovernmentReader::Full);
    assert_eq!(full.knowledge, GovernmentKnowledge::Full);
    assert_eq!(full.organization, None);
    let primary = full.primary.as_ref().expect("the primary was counted");
    let totals = primary.contests[0].totals.get().expect("the whole count");
    assert_eq!(totals.winner, INCUMBENTS);
    assert_eq!(totals.slates, contest(Some(PartyLine::LargerParty)).slates);
    assert_eq!(
        held_rows(&full, true),
        vec![contacted(), at_workplace(), unknown()],
        "every household row"
    );
    assert_eq!(
        primary.nominees.get().map(Vec::len),
        Ok(1),
        "god mode sees the nominees before they are news"
    );
    assert!(full.ledger.is_held(), "god mode sees the county's ledger");

    let waiting = after_the_general();
    let general = page(Some(&waiting), GENERAL, &GovernmentReader::Full);
    let counted = general.general.as_ref().expect("the general was counted");
    assert!(counted.contests[0].totals.is_held());
    assert_eq!(counted.unopposed.get().map(Vec::len), Ok(1));
    assert_eq!(
        (
            counted.counted_period,
            counted.news_period,
            counted.seated_period
        ),
        (GENERAL, GENERAL + 1, 53)
    );
}

#[test]
fn a_count_is_public_once_it_is_news_and_its_rows_stay_the_organizations() {
    let waiting = after_the_general();
    let at_count = page(Some(&waiting), GENERAL, &organization());
    let general = at_count.general.as_ref().expect("the general was counted");
    assert_eq!(
        general.contests[0].totals.get(),
        Err(NotHeld::CountTotals {
            news_period: GENERAL + 1
        })
    );
    assert_eq!(
        general.unopposed.get(),
        Err(NotHeld::Unopposed {
            news_period: GENERAL + 1
        })
    );
    let news = page(Some(&waiting), GENERAL + 1, &organization());
    let general = news
        .general
        .as_ref()
        .expect("the count waits for its seating");
    let totals = general.contests[0].totals.get().expect("the count is news");
    assert_eq!(totals.winner, INCUMBENTS);
    assert_eq!(general.unopposed.get().map(Vec::len), Ok(1));
    assert_eq!(held_rows(&news, false), vec![contacted(), at_workplace()]);
}

#[test]
fn a_seat_opens_the_countys_ledger() {
    let seated = CountyGovernment::standing(body_with(1));
    let known = page(Some(&seated), 60, &organization());
    assert_eq!(known.ledger.get(), Ok(&ledger()));
    let unseated = CountyGovernment::standing(body_with(0));
    let known = page(Some(&unseated), 60, &organization());
    assert_eq!(known.ledger.get(), Err(NotHeld::CountyLedger));
}

#[test]
fn only_a_held_ledger_carries_the_same_periods_requests() {
    let close = CountySpending {
        period: 60,
        rows: vec![CountyPaymentLine {
            label: "Hospital families (relief)".to_owned(),
            asked_micros: 90,
            paid_micros: 70,
            cut_micros: 20,
        }],
    };
    let seated = CountyGovernment::standing(body_with(1));
    let unseated = CountyGovernment::standing(body_with(0));
    let mut known = page(Some(&unseated), 60, &organization());
    crate::organizer_runtime::county_debt::disclose_page(&mut known, None, Some(&close));
    assert_eq!(known.ledger.get(), Err(NotHeld::CountyLedger));
    assert!(!serde_json::to_string(&known)
        .expect("organizer page")
        .contains("Hospital families"));
    for mut held in [
        page(Some(&seated), 60, &organization()),
        page(Some(&unseated), 60, &GovernmentReader::Full),
    ] {
        crate::organizer_runtime::county_debt::disclose_page(&mut held, None, Some(&close));
        let bytes = serde_json::to_vec(&held).expect("ledger");
        let read: CountyGovernmentPage = serde_json::from_slice(&bytes).expect("read");
        assert_eq!(
            read.ledger.get().expect("held").spending.as_ref(),
            Some(&close)
        );
        held.period += 1;
        crate::organizer_runtime::county_debt::disclose_page(&mut held, None, Some(&close));
        assert_eq!(held.ledger.get().expect("held").spending, None);
    }
}

#[test]
fn a_value_not_held_is_refused_by_name() {
    let known = page(None, 10, &organization());
    let refusal = known.ledger.get().expect_err("no seat, no ledger");
    assert_eq!(refusal, NotHeld::CountyLedger);
    assert_eq!(refusal.name(), "the county's ledger");
    assert!(
        refusal.to_string().contains("the county's ledger"),
        "{refusal}"
    );
    let totals = NotHeld::CountTotals { news_period: 48 };
    assert!(totals.to_string().contains("48"), "{totals}");
    assert_eq!(
        NotHeld::RowFigures { key: unknown() }.name(),
        "a row of the count"
    );
}

#[test]
fn the_commission_reads_seat_by_seat_on_its_lines_with_the_cycle() {
    let known = page(None, 10, &organization());
    assert_eq!(known.body.seats.len(), 15);
    assert_eq!(known.body.held_by(), Ok(Some(INCUMBENTS)));
    assert_eq!(known.held_by, Some(INCUMBENTS));
    assert_eq!(known.body.seats[8].line, Some(PartyLine::SmallerParty));
    assert_eq!(known.body.seats[0].line, Some(PartyLine::LargerParty));
    assert_eq!((known.votes_to_pass, known.votes_to_override), (8, 10));
    let cycle = known.cycle.expect("an election is ahead");
    assert_eq!(
        (
            cycle.election_year,
            cycle.filing_closes,
            cycle.qualifying_closes,
            cycle.primary,
            cycle.nominees_news,
            cycle.count,
            cycle.count_news,
            cycle.seated
        ),
        (2028, 44, 47, 47, 48, 51, 52, 53)
    );
    let later = page(None, 53, &organization());
    assert_eq!(
        later.cycle.map(|cycle| cycle.election_year),
        Some(2032),
        "after the seating the next election is ahead"
    );
    assert_eq!(
        later.body.seats[0].seated_period, 53,
        "the incumbents' term as the county's step opens it"
    );
    assert_eq!(known.campaign, Some(OrganizerElectionBook::default()));
}

#[test]
fn law_reads_with_its_status_the_row_that_voids_it_and_whether_the_economy_reads_it() {
    let row = county_floor(62);
    let void = private_floor(58);
    let motion = CountyMotion {
        moved_period: 60,
        mover: ORGANIZATION,
        receipt_id: [7; 32],
        bill: county_floor(62),
    };
    let body = body_with(10);
    let roll_call = CountyRollCall {
        voted_period: 57,
        roll_call: body
            .roll_call(&void, ORGANIZATION, INCUMBENTS)
            .expect("the body votes"),
        motion: CountyMotion {
            moved_period: 56,
            bill: void.clone(),
            ..motion.clone()
        },
    };
    let lapse = CountyLapsedMotion {
        lapsed_period: 59,
        motion: CountyMotion {
            moved_period: 58,
            bill: LawRow {
                lever: Lever::OrderWhenShort,
                scope: Lever::OrderWhenShort.scope(),
                value: LawValue::DebtOrder(CountyDebtOrder::Force),
                ..county_floor(60)
            },
            ..motion.clone()
        },
        reason: LapseReason::MoverHoldsNoSeat,
    };
    let government = CountyGovernment {
        law: CountyLaw {
            motion: Some(motion.clone()),
            roll_call: Some(roll_call.clone()),
            lapsed: vec![lapse.clone()],
            enacted: vec![void.clone(), row.clone()],
        },
        ..CountyGovernment::standing(body)
    };
    for reader in [organization(), GovernmentReader::Full] {
        let page = page(Some(&government), 62, &reader);
        assert_eq!(page.motion, Some(motion.clone()));
        assert_eq!(page.roll_call, Some(roll_call.clone()));
        assert_eq!(page.lapsed, vec![lapse.clone()]);
        let line = |lever: Lever, jurisdiction: LawJurisdiction| {
            page.law
                .iter()
                .find(|line| line.row.lever == lever && line.row.jurisdiction == jurisdiction)
                .unwrap_or_else(|| panic!("a row of {lever} in {jurisdiction:?}"))
        };
        let county = LawJurisdiction::Place(*b"26163");
        let by = babylon_practice_contract::michigan_local_labour_preemption_row()
            .id()
            .expect("the Michigan row is named");
        let floor = line(Lever::CountyPayFloor, county);
        assert_eq!(floor.status, Some(LawStatus::InForce));
        assert!(floor.read_by_economy);
        assert_eq!(floor.id, row.id().expect("the row is named"));
        let preempted = line(Lever::PrivatePayFloor, county);
        assert_eq!(preempted.status, Some(LawStatus::Preempted { by }));
        let michigan = line(Lever::MinimumWage, LawJurisdiction::State(*b"26"));
        assert!(
            !michigan.read_by_economy,
            "the economy does not read the minimum wage yet, and the page says so"
        );
        line(Lever::MinimumWage, LawJurisdiction::Nation);
        assert!(!line(Lever::PublicStrikeBan, LawJurisdiction::State(*b"26")).read_by_economy);
        assert_eq!(page.election_law.len(), 4);
        assert!(page.election_law.iter().all(|rule| !rule.source.is_empty()));
        assert!(page
            .closed_roads
            .iter()
            .any(|road| road.road == ClosedRoadKind::NewParty && !road.reason.is_empty()));
        for jurisdiction in [LawJurisdiction::State(*b"26"), LawJurisdiction::Nation] {
            assert!(
                page.closed_roads.iter().any(|road| road.road
                    == ClosedRoadKind::Legislature(jurisdiction)
                    && !road.reason.is_empty()),
                "{jurisdiction:?}'s body shows as held and its road as closed"
            );
        }
    }
}

#[test]
fn a_county_seat_cannot_open_a_statewide_ballot_initiative() {
    let mut seated = CountyGovernment::standing(terms().opening_body().expect("the Commission"));
    seated.body.seats[0].organization = ORGANIZATION;
    for reader in [organization(), GovernmentReader::Full] {
        for government in [None, Some(&seated)] {
            let page = page(government, 1, &reader);
            let reasons: Vec<_> = page
                .closed_roads
                .iter()
                .filter(|road| road.road == ClosedRoadKind::StatewideBallotInitiative)
                .map(|road| road.reason.as_str())
                .collect();
            assert_eq!(reasons, ["The campaign counts votes only in Wayne County. An initiative needs a count across Michigan."]);
        }
    }
}

#[test]
fn a_page_reads_back_from_its_wire() {
    let government = at_the_primary();
    for reader in [organization(), GovernmentReader::Full] {
        let page = page(Some(&government), PRIMARY, &reader);
        let bytes = serde_json::to_vec(&page).expect("the page serializes");
        assert_eq!(
            serde_json::from_slice::<CountyGovernmentPage>(&bytes).expect("the page reads back"),
            page
        );
    }
}
