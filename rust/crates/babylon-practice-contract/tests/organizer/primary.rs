//! Filing on a party's line or without one (ADR364 R17, R21, R22; elections and government design
//! B.9.2, B.9.6, B.9.7, C.1, F.3 step 12).
//!
//! An organization files for a seat in a party's primary by the filing period, at the act's hours
//! and the Observed fee (MCL 46.411), or without party affiliation by the qualifying period, with a
//! qualifying petition and no fee (MCL 168.590, 168.590c): a signature is a household of the
//! district the campaign has reached. It stands once for a seat in a cycle (MCL 168.695). An
//! organization that holds a seat stands again only by filing. The incumbents file against every
//! seat another organization holds, at each filing period, as an act of their own in the one
//! schema: its fee and hours are named and not moved.

use babylon_practice_contract as practice_contract;
use practice_contract::{
    Ballot, Body, Candidacy, CausalEvent, DecisionKind, EventActor, EventCause, EventCost,
    EventKind, Filing, GridCell, IncumbentsFiling, OrganizationMemberId, OrganizerChoice,
    OrganizerConfig, OrganizerElectionBook, OrganizerOutcome, OrganizerPartyTerms,
    OrganizerRefusal, OrganizerState, OrganizerWorkplaceReach, PartyLine, PartyTerms, Road,
    INCUMBENTS_FILING_HOURS, MICHIGAN_COUNTY_FILING_FEE_MICROS, WAYNE_COUNTY,
};

use super::campaign::{self, CONTACT_HOURS, HOME_SEAT};
use super::{agitation, growth};
use babylon_practice_contract::{LawJurisdiction, OrganizerActParties};

/// The holder of every seat as the game opens. A fixture.
const INCUMBENTS: u64 = 900;
const ADMINISTRATION: u64 = 901;
/// The player's organization, as the organizer fixtures name it.
const ORGANIZATION: u64 = super::organization::ORGANIZATION;
const LARGER: Road = Road::Primary(PartyLine::LargerParty);
const SMALLER: Road = Road::Primary(PartyLine::SmallerParty);
const WITHOUT: Road = Road::WithoutAffiliation;

const fn file(seat: u16, member: OrganizationMemberId, road: Road) -> OrganizerChoice {
    OrganizerChoice::FileCandidacy { seat, member, road }
}

/// The campaign's fixture, its petition needing `signatures`.
fn petitioning(signatures: u64) -> OrganizerConfig {
    let mut config = campaign::campaigning();
    let terms = config.election.as_mut().expect("election terms");
    terms.parties = Some(OrganizerPartyTerms {
        primaries: vec![PartyLine::LargerParty, PartyLine::SmallerParty],
        petition_signatures: signatures,
    });
    practice_contract::validate_organizer_config(&config).expect("valid party terms");
    config
}

/// `state` with the campaign standing having reached `doors` households at the doors of the home
/// district and `at_work` at one workplace.
fn reached(state: &OrganizerState, doors: u64, at_work: u64) -> OrganizerState {
    let mut state = state.clone();
    let campaign = state
        .election
        .as_mut()
        .and_then(|book| book.campaign.as_mut())
        .expect("a campaign stands");
    campaign.doors = doors;
    campaign.workplaces = if at_work == 0 {
        vec![]
    } else {
        vec![OrganizerWorkplaceReach {
            workplace: growth::THERE,
            households: at_work,
        }]
    };
    state
}

fn candidacies(state: &OrganizerState) -> Vec<(u16, Road)> {
    campaign::election(state)
        .campaign
        .as_ref()
        .expect("a campaign")
        .candidacies
        .iter()
        .map(|row| (row.seat, row.road))
        .collect()
}

#[test]
fn a_filing_in_a_partys_primary_is_admitted_up_to_the_filing_period_at_its_hours_and_the_fee() {
    let config = campaign::campaigning();
    let state = campaign::declared_at(&config, 42);
    let member = campaign::organizer(&state);
    for road in [LARGER, SMALLER] {
        assert_eq!(
            agitation::refusal(&config, &state, file(HOME_SEAT, member, road)),
            None,
            "a filing in {road:?} that resolves in period 44 is in time: the primary is open"
        );
    }
    let filed = campaign::resolve(
        &config,
        &state,
        file(HOME_SEAT, member, SMALLER),
        MICHIGAN_COUNTY_FILING_FEE_MICROS,
    );
    let receipt = &filed.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::CandidacyFiled);
    assert_eq!(receipt.hours_spent, CONTACT_HOURS);
    assert_eq!(
        filed
            .journal
            .campaign_payment
            .as_ref()
            .map(|payment| payment.amount_micros),
        Some(MICHIGAN_COUNTY_FILING_FEE_MICROS)
    );
    assert_eq!(candidacies(&filed.state), vec![(HOME_SEAT, SMALLER)]);

    // A micro short of the fee files nothing.
    let short = campaign::resolve(
        &config,
        &state,
        file(HOME_SEAT, member, LARGER),
        MICHIGAN_COUNTY_FILING_FEE_MICROS - 1,
    );
    assert_eq!(
        short.journal.receipts[0].outcome,
        OrganizerOutcome::FilingFeeShort
    );

    // From the period after filing closes, a party's primary is shut.
    let late = campaign::declared_at(&config, 43);
    for road in [LARGER, SMALLER] {
        assert_eq!(
            agitation::refusal(&config, &late, file(HOME_SEAT, member, road)),
            Some(OrganizerRefusal::PastFilingPeriod),
            "{road:?} after period 44"
        );
    }
}

#[test]
fn a_filing_without_affiliation_needs_its_petition_by_the_qualifying_period_and_no_fee() {
    let config = petitioning(2);
    let declared = campaign::declared_at(&config, 3);
    let member = campaign::organizer(&declared);
    let filing = |seat| file(seat, member, WITHOUT);
    assert_eq!(
        agitation::refusal(&config, &declared, filing(HOME_SEAT)),
        Some(OrganizerRefusal::PetitionShort),
        "a campaign that has reached nobody holds no signature"
    );
    let one_door = reached(&declared, 1, 0);
    assert_eq!(
        agitation::refusal(&config, &one_door, filing(HOME_SEAT)),
        Some(OrganizerRefusal::PetitionShort),
        "one signature of two"
    );
    let two_doors = reached(&declared, 2, 0);
    assert_eq!(
        agitation::refusal(&config, &two_doors, filing(HOME_SEAT)),
        None
    );
    assert_eq!(
        agitation::refusal(&config, &two_doors, filing(HOME_SEAT + 1)),
        Some(OrganizerRefusal::PetitionShort),
        "doors land in the home district only"
    );
    // A workplace's people live anywhere in the county: 30 reached there are 2 in each district.
    let at_work = reached(&declared, 0, 30);
    let terms = config.election.as_ref().expect("terms");
    let standing = campaign::election(&at_work)
        .campaign
        .as_ref()
        .expect("a campaign");
    for seat in 1..=15 {
        assert_eq!(
            practice_contract::petition_signatures(terms, standing, seat),
            2,
            "seat {seat}"
        );
        assert_eq!(
            agitation::refusal(&config, &at_work, filing(seat)),
            None,
            "seat {seat}"
        );
    }
    // 31 reached at work leave one over, for the district of the lowest number.
    let odd = reached(&declared, 1, 31);
    let standing = campaign::election(&odd)
        .campaign
        .as_ref()
        .expect("a campaign");
    assert_eq!(
        (1..=15)
            .map(|seat| practice_contract::petition_signatures(terms, standing, seat))
            .collect::<Vec<_>>(),
        vec![3, 2, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2]
    );

    // No fee: the filing resolves with an empty account, spends the act's hours and pays nothing.
    let filed = campaign::resolve(&config, &two_doors, filing(HOME_SEAT), 0);
    let journal = &filed.journal;
    let receipt = &journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::CandidacyFiled);
    assert_eq!(receipt.hours_spent, CONTACT_HOURS);
    assert_eq!(journal.campaign_payment, None, "no fee in its place");
    assert_eq!(candidacies(&filed.state), vec![(HOME_SEAT, WITHOUT)]);
    practice_contract::validate_organizer_period_entries(&config, &filed.journal)
        .expect("a filing without a fee owes none");
    let parties = OrganizerActParties::of(&config);
    let events =
        practice_contract::organizer_receipt_events(receipt, Some(journal), &parties, [7; 32], 0)
            .expect("the receipt's events");
    assert_eq!(
        events.act.cost,
        EventCost {
            hours: CONTACT_HOURS,
            money_micros: 0,
        }
    );

    // Up to the qualifying period, after the filing period has shut the primaries.
    let late = reached(&campaign::declared_at(&config, 45), 2, 0);
    assert_eq!(late.period, 46);
    assert_eq!(
        campaign::election(&late)
            .campaign
            .as_ref()
            .expect("a campaign")
            .election_year,
        2028,
        "declared while petitions are open, the campaign runs for 2028"
    );
    assert_eq!(
        agitation::refusal(&config, &late, file(HOME_SEAT, member, LARGER)),
        Some(OrganizerRefusal::PastFilingPeriod)
    );
    assert_eq!(
        agitation::refusal(&config, &late, filing(HOME_SEAT)),
        None,
        "a petition that resolves in period 47 is in time"
    );
    let late = reached(&campaign::declared_at(&config, 46), 2, 0);
    assert_eq!(
        agitation::refusal(&config, &late, filing(HOME_SEAT)),
        Some(OrganizerRefusal::PastFilingPeriod),
        "the qualifying period has passed"
    );
}

#[test]
fn an_organization_stands_once_for_a_seat_in_a_cycle() {
    let config = petitioning(1);
    let state = reached(&campaign::declared_at(&config, 3), 1, 0);
    let member = campaign::organizer(&state);
    let filed = campaign::resolve(
        &config,
        &state,
        file(HOME_SEAT, member, LARGER),
        MICHIGAN_COUNTY_FILING_FEE_MICROS,
    );
    for road in [LARGER, SMALLER, WITHOUT] {
        assert_eq!(
            agitation::refusal(&config, &filed.state, file(HOME_SEAT, member, road)),
            Some(OrganizerRefusal::CandidacyStands),
            "MCL 168.695: once for the seat, on any road ({road:?})"
        );
    }
    assert_eq!(
        agitation::refusal(&config, &filed.state, file(HOME_SEAT + 1, member, SMALLER)),
        None,
        "another road in another district"
    );
}

#[test]
fn a_line_without_a_primary_of_the_game_is_refused() {
    let mut config = campaign::campaigning();
    config
        .election
        .as_mut()
        .and_then(|terms| terms.parties.as_mut())
        .expect("party terms")
        .primaries = vec![PartyLine::LargerParty];
    practice_contract::validate_organizer_config(&config).expect("one primary");
    let state = campaign::declared_at(&config, 3);
    let member = campaign::organizer(&state);
    assert_eq!(
        agitation::refusal(&config, &state, file(HOME_SEAT, member, SMALLER)),
        Some(OrganizerRefusal::InvalidCommand)
    );
    assert_eq!(
        agitation::refusal(&config, &state, file(HOME_SEAT, member, LARGER)),
        None
    );
    // Party terms list each line once, in order, and a petition needs a signature.
    for primaries in [
        vec![],
        vec![PartyLine::SmallerParty, PartyLine::LargerParty],
        vec![PartyLine::LargerParty, PartyLine::LargerParty],
    ] {
        let mut refused = config.clone();
        refused
            .election
            .as_mut()
            .and_then(|terms| terms.parties.as_mut())
            .expect("party terms")
            .primaries = primaries.clone();
        assert!(
            practice_contract::validate_organizer_config(&refused).is_err(),
            "{primaries:?}"
        );
    }
    let mut unsigned = config.clone();
    unsigned
        .election
        .as_mut()
        .and_then(|terms| terms.parties.as_mut())
        .expect("party terms")
        .petition_signatures = 0;
    assert!(practice_contract::validate_organizer_config(&unsigned).is_err());
}

/// In a game without parties no seat has a line and no primary is held (design F.3 step 10): every
/// slate stands without affiliation, and the county's one road is filing by the filing period at
/// the fee.
#[test]
fn without_parties_the_one_road_is_filing_without_affiliation_at_the_fee() {
    let mut config = campaign::campaigning();
    config.election.as_mut().expect("terms").parties = None;
    practice_contract::validate_organizer_config(&config).expect("terms without parties");
    let state = campaign::declared_at(&config, 42);
    let member = campaign::organizer(&state);
    assert_eq!(
        agitation::refusal(&config, &state, file(HOME_SEAT, member, LARGER)),
        Some(OrganizerRefusal::InvalidCommand),
        "no line to file on"
    );
    assert_eq!(
        agitation::refusal(&config, &state, file(HOME_SEAT, member, WITHOUT)),
        None,
        "no petition is asked"
    );
    let filed = campaign::resolve(
        &config,
        &state,
        file(HOME_SEAT, member, WITHOUT),
        MICHIGAN_COUNTY_FILING_FEE_MICROS,
    );
    assert_eq!(
        filed
            .journal
            .campaign_payment
            .as_ref()
            .map(|payment| payment.amount_micros),
        Some(MICHIGAN_COUNTY_FILING_FEE_MICROS)
    );
    let late = campaign::declared_at(&config, 43);
    assert_eq!(
        agitation::refusal(&config, &late, file(HOME_SEAT, member, WITHOUT)),
        Some(OrganizerRefusal::PastFilingPeriod)
    );
}

/// B.9.2 item 1: an organization that holds a seat stands again only by filing, by one of the two
/// roads, and pays what any slate pays.
#[test]
fn an_organization_that_holds_a_seat_stands_again_only_by_filing() {
    let config = campaign::campaigning();
    let mut state = agitation::at_period(&config, 60);
    state.election = Some(OrganizerElectionBook {
        campaign: None,
        seats: vec![HOME_SEAT],
    });
    let declared = campaign::resolve(
        &config,
        &state,
        OrganizerChoice::DeclareCampaign {
            programme: campaign::programme(),
        },
        0,
    )
    .state;
    let campaign_year = campaign::election(&declared)
        .campaign
        .as_ref()
        .expect("a campaign")
        .election_year;
    assert_eq!(campaign_year, 2032);
    let member = campaign::organizer(&declared);
    let filed = campaign::resolve(
        &config,
        &declared,
        file(HOME_SEAT, member, LARGER),
        MICHIGAN_COUNTY_FILING_FEE_MICROS,
    );
    assert_eq!(
        filed.journal.receipts[0].outcome,
        OrganizerOutcome::CandidacyFiled
    );
    assert!(filed.journal.campaign_payment.is_some(), "it pays the fee");
    assert_eq!(candidacies(&filed.state), vec![(HOME_SEAT, LARGER)]);
}

/// The Commission at the opening, on its lines, with seats 3 and 9 held by the organization: seat
/// 3 won without affiliation, seat 9 on the smaller party's line.
fn body_with_two_seats_lost() -> (Body, PartyTerms) {
    let parties = PartyTerms::new(
        practice_contract::michigan_parties(),
        practice_contract::wayne_county_commission_opening_lines(),
        practice_contract::MICHIGAN_QUALIFYING_PETITION_MINIMUM,
    )
    .expect("Wayne's party terms");
    let mut body = Body::opening_on_lines(
        LawJurisdiction::Place(WAYNE_COUNTY),
        practice_contract::wayne_county_commission_terms(),
        INCUMBENTS,
        53,
        105,
        &parties,
    )
    .expect("the Commission");
    for (number, line) in [(3_u16, None), (9, Some(PartyLine::SmallerParty))] {
        let seat = body.seats[usize::from(number) - 1];
        body = body
            .with_seat(practice_contract::Seat {
                organization: ORGANIZATION,
                line,
                ..seat
            })
            .expect("the seat changes hands");
    }
    (body, parties)
}

/// B.9.7: at each filing period the incumbents file against every seat another organization
/// holds, in the primary of the line they held it on at the opening.
#[test]
fn the_incumbents_file_against_every_seat_another_organization_holds() {
    let (body, parties) = body_with_two_seats_lost();
    let filed = practice_contract::incumbents_filings(&body, Some(&parties), INCUMBENTS, 96)
        .expect("the incumbents file");
    assert_eq!(
        filed,
        vec![
            Candidacy {
                organization: INCUMBENTS,
                seat: 3,
                road: LARGER,
                filing: Filing::Filed { period: 96 },
            },
            Candidacy {
                organization: INCUMBENTS,
                seat: 9,
                road: SMALLER,
                filing: Filing::Filed { period: 96 },
            },
        ],
        "seat 3 was won without affiliation and is contested on its opening line"
    );
    // The ballot takes them: in seat 3 the incumbents are the larger party's only slate, and the
    // organization meets them in the general unless it files in that primary too.
    let ballot = Ballot::new(&body, Some(&parties), INCUMBENTS, filed.clone())
        .expect("the incumbents' filings are of the ballot");
    assert_eq!(ballot.seats_of(INCUMBENTS).len(), 15);

    // Without parties they file without affiliation.
    let plain = Body::opening(
        LawJurisdiction::Place(WAYNE_COUNTY),
        practice_contract::wayne_county_commission_terms(),
        INCUMBENTS,
        53,
        105,
    )
    .expect("the Commission");
    let seat = plain.seats[2];
    let plain = plain
        .with_seat(practice_contract::Seat {
            organization: ORGANIZATION,
            ..seat
        })
        .expect("seat 3 changes hands");
    assert_eq!(
        practice_contract::incumbents_filings(&plain, None, INCUMBENTS, 96)
            .expect("the incumbents file")
            .iter()
            .map(|candidacy| (candidacy.seat, candidacy.road))
            .collect::<Vec<_>>(),
        vec![(3, WITHOUT)]
    );
}

/// A play in which the organization never holds a seat sees no act of the incumbents, and so
/// keeps every byte (design B.9.7, F.4).
#[test]
fn while_they_hold_every_seat_the_incumbents_file_nothing() {
    let (body, parties) = body_with_two_seats_lost();
    let mut opening = body;
    for seat in [3_u16, 9] {
        let held = opening.seats[usize::from(seat) - 1];
        opening = opening
            .with_seat(practice_contract::Seat {
                organization: INCUMBENTS,
                ..held
            })
            .expect("the incumbents hold it");
    }
    assert_eq!(
        practice_contract::incumbents_filings(&opening, Some(&parties), INCUMBENTS, 44),
        Ok(vec![])
    );
    let none = IncumbentsFiling {
        period: 44,
        candidacies: vec![],
    };
    assert_eq!(
        practice_contract::incumbents_filing_events(
            &none,
            INCUMBENTS,
            ADMINISTRATION,
            MICHIGAN_COUNTY_FILING_FEE_MICROS,
            0
        ),
        Ok(vec![])
    );
}

/// The filing is an act of `EventActor::Organization` in the one schema (ADR340), in the cell the
/// organization's own filing takes. Its fee and its hours are named in its cost and moved nowhere:
/// the incumbents keep no books in the engine (B.9.7, as ADR347 names the forces' payrolls).
#[test]
fn the_incumbents_filing_is_an_act_of_an_organization_its_fee_named_and_not_moved() {
    let (body, parties) = body_with_two_seats_lost();
    let filing = IncumbentsFiling {
        period: 96,
        candidacies: practice_contract::incumbents_filings(&body, Some(&parties), INCUMBENTS, 96)
            .expect("the incumbents file"),
    };
    let events: Vec<CausalEvent> = practice_contract::incumbents_filing_events(
        &filing,
        INCUMBENTS,
        ADMINISTRATION,
        MICHIGAN_COUNTY_FILING_FEE_MICROS,
        4,
    )
    .expect("the filing's events");
    assert_eq!(events.len(), 2, "one act for each seat filed for");
    for (index, (event, seat)) in events
        .iter()
        .zip([(3, "larger_party"), (9, "smaller_party")])
        .enumerate()
    {
        assert_eq!(event.kind, EventKind::Act);
        assert_eq!(event.actor, Some(EventActor::Organization(INCUMBENTS)));
        assert_eq!(
            event.target,
            Some(practice_contract::EventTarget::Actor(
                EventActor::StateApparatus(ADMINISTRATION)
            )),
            "the county that takes the filing"
        );
        assert_eq!(
            event.cell,
            practice_contract::organizer_choice_cell(file(
                1,
                OrganizationMemberId::derive(1, [1; 32]),
                LARGER
            )),
            "the cell of a filing"
        );
        assert_eq!(
            event.cell,
            Some(GridCell {
                row: GridCell::ROW_BUILD_ORGANIZATION,
                column: GridCell::COLUMN_OTHER_ACTORS,
            })
        );
        assert_eq!(event.practice, None);
        assert_eq!(event.causes, vec![EventCause::Decision(filing.digest())]);
        assert_eq!(
            event.cost,
            EventCost {
                hours: INCUMBENTS_FILING_HOURS,
                money_micros: MICHIGAN_COUNTY_FILING_FEE_MICROS,
            },
            "the fee and the hours are named"
        );
        assert_eq!(
            event.writes,
            vec![format!("county_candidacy_filed/{}/{}", seat.0, seat.1)],
            "it writes the candidacy and no payment"
        );
        assert_eq!(event.period, 96);
        assert_eq!(event.ordinal, 4 + u32::try_from(index).expect("small"));
    }
    assert_eq!(INCUMBENTS_FILING_HOURS, 2);
    let decision = filing.decision().expect("the filing's decision");
    assert_eq!(decision.kind, DecisionKind::CountyFiling);
    assert_eq!(decision.digest, filing.digest());
    assert_eq!(
        "county_filing".parse::<DecisionKind>(),
        Ok(DecisionKind::CountyFiling)
    );
}
