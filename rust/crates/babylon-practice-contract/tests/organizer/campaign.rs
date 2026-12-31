//! The organization's campaign acts (ADR364 R8; elections and government design B.6, C.1, C.3,
//! C.4, F.3 step 3): declare a campaign with a programme of bills, file for a seat of the county's
//! body, canvass at the neighbourhood hex, send the members' contact hours to doors or back to
//! their workplaces, and move a bill once the organization holds a seat.
//!
//! Each act is an organizer choice filed in its cell of the 3x3 grid. A canvass files as Organize,
//! a base practice, so every doctrine line may run a campaign, and no node changes what an act of
//! the campaign costs. A filing costs the Observed fee of MCL 46.411, which the organization's own
//! account pays as it pays bail. A campaign nobody declares writes nothing, so its bytes are the
//! bytes of a campaign without the county's election terms.

use babylon_practice_contract as practice_contract;
use practice_contract::{
    CountyDebtOrder, EventActor, EventCost, EventPractice, GridCell, LawJurisdiction, LawValue,
    Lever, MembershipDecision, OrganizationDetentions, OrganizationMemberId, OrganizationWorkplace,
    OrganizerActParties, OrganizerBill, OrganizerCampaignPayment, OrganizerCareTerms,
    OrganizerChoice, OrganizerConfig, OrganizerDoctrineTerms, OrganizerElectionBook,
    OrganizerElectionCycle, OrganizerElectionTerms, OrganizerError, OrganizerMaterialSupport,
    OrganizerMemberHours, OrganizerOutcome, OrganizerPartyTerms, OrganizerPeriodJournal,
    OrganizerProgramme, OrganizerRate, OrganizerRefusal, OrganizerState, OrganizerWorkplaceReach,
    PartyLine, PracticeId, PublicVenuePolicy, PublicVenueRecord, PublicVenueRecordKind,
    ResolvedOrganizerPeriod, Road, MICHIGAN_COUNTY_FILING_FEE_MICROS,
    MICHIGAN_QUALIFYING_PETITION_MINIMUM, SOCIAL_INVESTIGATION,
};

use super::{agitation, aid, doctrine, growth, organization, slices, support};
use babylon_practice_contract::{
    CivilDate, CountyElectionCalendar, OrganizerPartnerResponse, PartyTerms,
};

/// The district of the neighbourhood hex, where a canvass lands.
pub(super) const HOME_SEAT: u16 = 3;
/// The organizer body's standing hours in the fixture: participant 201.
const BODY_HOURS: u64 = 16;
/// What a contact costs the organizer in the fixture, and so each act of the campaign (the
/// national game's contact costs 2 hours, as the design's table reads).
pub(super) const CONTACT_HOURS: u64 = 8;
/// A county pay floor of $20 an hour.
pub(super) const TWENTY_DOLLARS: i128 = 20_000_000;

/// Wayne's Commission, its two parties and the first two elections of the game, as the calendar
/// dates them.
pub(super) fn election_terms() -> OrganizerElectionTerms {
    OrganizerElectionTerms {
        county_geoid: "26163".to_owned(),
        seats: 15,
        home_seat: HOME_SEAT,
        canvass_cell: agitation::neighbourhood().as_u64(),
        filing_fee_micros: MICHIGAN_COUNTY_FILING_FEE_MICROS,
        parties: Some(OrganizerPartyTerms {
            primaries: vec![PartyLine::LargerParty, PartyLine::SmallerParty],
            petition_signatures: MICHIGAN_QUALIFYING_PETITION_MINIMUM,
        }),
        cycles: vec![
            OrganizerElectionCycle {
                election_year: 2028,
                filing_closes: 44,
                qualifying_closes: 47,
                count: 51,
                seated: 53,
            },
            OrganizerElectionCycle {
                election_year: 2032,
                filing_closes: 96,
                qualifying_closes: 99,
                count: 103,
                seated: 105,
            },
        ],
    }
}

/// The agitating campaign with an account of its own, an organization book and the county's
/// election terms.
pub(super) fn campaigning() -> OrganizerConfig {
    let mut config = agitation::agitating();
    config.organization = Some(organization::terms());
    config.election = Some(election_terms());
    practice_contract::validate_organizer_config(&config)
        .expect("the fixture's election terms are valid");
    config
}

/// A programme of one bill: a pay floor of $20 an hour for the county's own workers.
pub(super) fn programme() -> OrganizerProgramme {
    OrganizerProgramme {
        county_pay_floor: Some(OrganizerRate {
            hourly_micros: TWENTY_DOLLARS,
        }),
        order_when_short: None,
        private_pay_floor: None,
        street_policing: None,
        county_relief: None,
    }
}

const fn declare(programme: OrganizerProgramme) -> OrganizerChoice {
    OrganizerChoice::DeclareCampaign { programme }
}

pub(super) fn organizer(state: &OrganizerState) -> OrganizationMemberId {
    state
        .organization
        .as_ref()
        .expect("the campaign keeps a book")
        .roster
        .organizer()
        .id
}

/// A filing in the larger party's primary.
fn file(seat: u16, member: OrganizationMemberId) -> OrganizerChoice {
    OrganizerChoice::FileCandidacy {
        seat,
        member,
        road: Road::Primary(PartyLine::LargerParty),
    }
}

pub(super) fn canvass() -> OrganizerChoice {
    OrganizerChoice::Canvass {
        site: agitation::neighbourhood().as_u64(),
    }
}

pub(super) fn election(state: &OrganizerState) -> &OrganizerElectionBook {
    state.election.as_ref().expect("the campaign keeps a book")
}

/// Resolve the next period's practice with `choice` accepted, the organizer's household giving
/// `BODY_HOURS` and the organization's account able to pay `funds_micros`.
pub(super) fn resolve(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
    funds_micros: i128,
) -> ResolvedOrganizerPeriod {
    let accepted =
        practice_contract::admit_organizer(config, state, &support::command(config, state, choice))
            .expect("the choice is admitted");
    let mut time = aid::time(config, 201, BODY_HOURS);
    time.period = state.period + 1;
    practice_contract::resolve_organizer_period_with_time(
        config,
        state,
        &support::facts(state.period + 1, 160),
        Some(&accepted),
        &time,
        OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros,
        },
    )
    .expect("the period resolves")
}

/// The campaign declared in the period after `period`.
pub(super) fn declared_at(config: &OrganizerConfig, period: u64) -> OrganizerState {
    let state = agitation::at_period(config, period);
    let resolved = resolve(config, &state, declare(programme()), 0);
    assert_eq!(
        resolved.journal.receipts[0].outcome,
        OrganizerOutcome::CampaignDeclared
    );
    resolved.state
}

#[test]
fn a_campaign_with_election_terms_opens_an_empty_book_and_one_without_keeps_none() {
    let config = campaigning();
    let opening = practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    assert_eq!(opening.election, Some(OrganizerElectionBook::default()));
    let bytes = practice_contract::encode_organizer_state(&opening).expect("the state's bytes");
    assert!(
        std::str::from_utf8(&bytes)
            .expect("JSON after the domain")
            .contains("\"election\":{}"),
        "a campaign nobody declared writes an empty book"
    );
    let config_bytes =
        practice_contract::encode_organizer_config(&config).expect("the config's bytes");
    assert_eq!(
        practice_contract::decode_organizer_config(&config_bytes),
        Ok(config.clone())
    );

    let without = agitation::agitating();
    let state = agitation::at_period(&without, 3);
    assert_eq!(state.election, None);
    for bytes in [
        practice_contract::encode_organizer_config(&without).expect("the config's bytes"),
        practice_contract::encode_organizer_state(&state).expect("the state's bytes"),
    ] {
        assert!(
            !bytes.windows(8).any(|window| window == b"election"),
            "no field of a campaign is written where the county holds no election"
        );
    }
    for choice in [
        declare(programme()),
        canvass(),
        OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::Doors,
        },
    ] {
        assert_eq!(
            agitation::refusal(&without, &state, choice),
            Some(OrganizerRefusal::CampaignUnavailable),
            "{choice:?}"
        );
    }
    // The book stands exactly where the terms do.
    assert_eq!(
        practice_contract::validate_organizer_pair(&without, &opening),
        Err(OrganizerError::InvalidState)
    );
    assert_eq!(
        practice_contract::validate_organizer_pair(&config, &state),
        Err(OrganizerError::InvalidState)
    );
}

#[test]
fn election_terms_out_of_shape_are_refused() {
    let refused = |change: fn(&mut OrganizerElectionTerms)| {
        let mut config = campaigning();
        change(config.election.as_mut().expect("terms"));
        practice_contract::validate_organizer_config(&config)
    };
    assert_eq!(
        refused(|terms| terms.seats = 0),
        Err(OrganizerError::InvalidConfig)
    );
    assert_eq!(
        refused(|terms| terms.home_seat = 16),
        Err(OrganizerError::InvalidConfig)
    );
    assert_eq!(
        refused(|terms| terms.filing_fee_micros = 0),
        Err(OrganizerError::InvalidConfig)
    );
    assert_eq!(
        refused(|terms| terms.county_geoid = "Wayne".to_owned()),
        Err(OrganizerError::InvalidConfig)
    );
    assert_eq!(
        refused(|terms| terms.canvass_cell = 1),
        Err(OrganizerError::InvalidConfig)
    );
    assert_eq!(
        refused(|terms| terms.cycles.reverse()),
        Err(OrganizerError::InvalidConfig),
        "the elections stand in order"
    );
    assert_eq!(
        refused(|terms| terms.cycles[0].filing_closes = 52),
        Err(OrganizerError::InvalidConfig),
        "filing closes before the count"
    );
    assert_eq!(
        refused(|terms| terms.cycles.clear()),
        Err(OrganizerError::InvalidConfig)
    );
}

/// The election terms of the Commission's own calendar: the fee of MCL 46.411 and every election
/// whose count falls in the game.
#[test]
fn election_terms_read_the_commissions_calendar() {
    let calendar =
        CountyElectionCalendar::new(CivilDate::new(2025, 1, 1).expect("a date"), 2024, 4)
            .expect("the Commission's calendar");
    let terms = practice_contract::CountyGovernmentTerms {
        county: *b"26163",
        terms: practice_contract::wayne_county_commission_terms(),
        calendar,
        incumbents: 900,
        filing_fee_micros: MICHIGAN_COUNTY_FILING_FEE_MICROS,
        parties: Some(
            PartyTerms::new(
                practice_contract::michigan_parties(),
                practice_contract::wayne_county_commission_opening_lines(),
                MICHIGAN_QUALIFYING_PETITION_MINIMUM,
            )
            .expect("Wayne's party terms"),
        ),
    };
    let election = OrganizerElectionTerms::of_county(
        &terms,
        HOME_SEAT,
        agitation::neighbourhood().as_u64(),
        MICHIGAN_COUNTY_FILING_FEE_MICROS,
        260,
    )
    .expect("the county's election terms");
    assert_eq!(election.county_geoid, "26163");
    assert_eq!(election.seats, 15);
    assert_eq!(MICHIGAN_COUNTY_FILING_FEE_MICROS, 100_000_000);
    assert_eq!(
        election
            .cycles
            .iter()
            .map(|cycle| (
                cycle.election_year,
                cycle.filing_closes,
                cycle.qualifying_closes,
                cycle.count
            ))
            .collect::<Vec<_>>(),
        vec![
            (2028, 44, 47, 51),
            (2032, 96, 99, 103),
            (2036, 148, 151, 155),
            (2040, 200, 203, 207),
            (2044, 252, 256, 259),
        ]
    );
    assert_eq!(
        election.parties,
        Some(OrganizerPartyTerms {
            primaries: vec![PartyLine::LargerParty, PartyLine::SmallerParty],
            petition_signatures: MICHIGAN_QUALIFYING_PETITION_MINIMUM,
        }),
        "both parties nominate at the primary, and a petition needs the statute's minimum"
    );
    assert_eq!(election.cycles[0].seated, 53);
}

#[test]
fn a_declaration_keeps_its_programme_for_the_next_election() {
    let config = campaigning();
    let state = agitation::at_period(&config, 3);
    assert_eq!(
        agitation::refusal(&config, &state, declare(programme())),
        None
    );
    let resolved = resolve(&config, &state, declare(programme()), 0);
    let receipt = &resolved.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::CampaignDeclared);
    assert_eq!(
        receipt.hours_spent, CONTACT_HOURS,
        "a declaration costs a contact's hours"
    );
    let campaign = election(&resolved.state)
        .campaign
        .as_ref()
        .expect("the campaign stands");
    assert_eq!(campaign.declared_period, 4);
    assert_eq!(campaign.declared_by, receipt.receipt_id);
    assert_eq!(campaign.election_year, 2028, "the next count is in 2028");
    assert_eq!(campaign.programme, programme());
    assert_eq!(campaign.candidacies, vec![]);
    assert_eq!(campaign.members_to, OrganizerMemberHours::Workplaces);
    assert_eq!(campaign.doors, 0);

    // The pledge is a row of the county's law, in force two periods after the seating.
    let pledged = campaign
        .programme
        .programme(
            *b"26163",
            55,
            practice_contract::EventId(campaign.declared_by),
        )
        .expect("the pledge is a programme");
    assert_eq!(pledged.bills.len(), 1);
    assert_eq!(
        pledged.bills[0].jurisdiction,
        LawJurisdiction::Place(*b"26163")
    );
    assert_eq!(pledged.bills[0].lever, Lever::CountyPayFloor);
    assert!(matches!(&pledged.bills[0].value, LawValue::Floor(steps)
        if steps.len() == 1 && steps[0].hourly_micros == TWENTY_DOLLARS && steps[0].from_period == 55));

    // One campaign stands at a time.
    assert_eq!(
        agitation::refusal(&config, &resolved.state, declare(programme())),
        Some(OrganizerRefusal::CampaignStanding)
    );
    // A programme pledges at least one bill, each at a rate above nothing.
    let empty = OrganizerProgramme {
        county_pay_floor: None,
        order_when_short: None,
        private_pay_floor: None,
        street_policing: None,
        county_relief: None,
    };
    assert_eq!(
        agitation::refusal(&config, &state, declare(empty)),
        Some(OrganizerRefusal::InvalidCommand)
    );
    let nothing = OrganizerProgramme {
        county_pay_floor: Some(OrganizerRate { hourly_micros: 0 }),
        ..programme()
    };
    assert_eq!(
        agitation::refusal(&config, &state, declare(nothing)),
        Some(OrganizerRefusal::InvalidCommand)
    );
    // After the last election of the game no campaign can be declared.
    assert_eq!(
        agitation::refusal(
            &config,
            &agitation::at_period(&config, 103),
            declare(programme())
        ),
        Some(OrganizerRefusal::CampaignUnavailable)
    );
}

#[test]
fn every_act_of_the_campaign_but_its_declaration_needs_a_campaign() {
    let config = campaigning();
    let state = agitation::at_period(&config, 3);
    for choice in [
        file(HOME_SEAT, organizer(&state)),
        canvass(),
        OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::Doors,
        },
    ] {
        assert_eq!(
            agitation::refusal(&config, &state, choice),
            Some(OrganizerRefusal::NoCampaign),
            "{choice:?}"
        );
    }
}

#[test]
fn a_filing_is_admitted_up_to_the_filing_period_and_refused_after() {
    let config = campaigning();
    let state = declared_at(&config, 42);
    assert_eq!(state.period, 43);
    assert_eq!(
        agitation::refusal(&config, &state, file(HOME_SEAT, organizer(&state))),
        None,
        "a filing that resolves in period 44 is in time"
    );
    let state = declared_at(&config, 43);
    assert_eq!(
        election(&state)
            .campaign
            .as_ref()
            .expect("a campaign")
            .election_year,
        2028,
        "declared in the filing period, the campaign runs for its election"
    );
    assert_eq!(
        agitation::refusal(&config, &state, file(HOME_SEAT, organizer(&state))),
        Some(OrganizerRefusal::PastFilingPeriod),
        "a filing that resolves in period 45 is late"
    );
}

#[test]
fn a_filing_names_a_member_of_the_roster_for_a_seat_of_the_body() {
    let config = campaigning();
    let state = declared_at(&config, 3);
    let stranger = OrganizationMemberId::derive(organization::ORGANIZATION, [0xee; 32]);
    assert_eq!(
        agitation::refusal(&config, &state, file(HOME_SEAT, stranger)),
        Some(OrganizerRefusal::NoMemberToName)
    );
    for seat in [0, 16] {
        assert_eq!(
            agitation::refusal(&config, &state, file(seat, organizer(&state))),
            Some(OrganizerRefusal::InvalidCommand),
            "seat {seat} is none of the body's"
        );
    }
    let filed = resolve(
        &config,
        &state,
        file(HOME_SEAT, organizer(&state)),
        MICHIGAN_COUNTY_FILING_FEE_MICROS,
    );
    assert_eq!(
        filed.journal.receipts[0].outcome,
        OrganizerOutcome::CandidacyFiled
    );
    assert_eq!(
        agitation::refusal(&config, &filed.state, file(HOME_SEAT, organizer(&state))),
        Some(OrganizerRefusal::CandidacyStands),
        "an organization stands once for a seat in a cycle"
    );
    assert_eq!(
        agitation::refusal(
            &config,
            &filed.state,
            file(HOME_SEAT + 1, organizer(&state))
        ),
        None,
        "it may stand in another district"
    );

    // A campaign without an organization book has no member to name.
    let mut bookless = campaigning();
    bookless.organization = None;
    let state = declared_at(&bookless, 3);
    assert_eq!(
        agitation::refusal(&bookless, &state, file(HOME_SEAT, stranger)),
        Some(OrganizerRefusal::NoMemberToName)
    );
}

/// The fee is paid as bail is: the organization's own account pays the county's, by an order the
/// tick moves (design B.6). The account is judged when the period resolves, so a filing it is a
/// micro short of spends nothing and files nothing.
#[test]
fn a_filing_pays_the_fee_from_the_organizations_account() {
    let config = campaigning();
    let state = declared_at(&config, 3);
    let member = organizer(&state);
    let filed = resolve(
        &config,
        &state,
        file(HOME_SEAT, member),
        MICHIGAN_COUNTY_FILING_FEE_MICROS,
    );
    let receipt = &filed.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::CandidacyFiled);
    assert_eq!(receipt.hours_spent, CONTACT_HOURS);
    assert_eq!(
        filed.journal.campaign_payment,
        Some(OrganizerCampaignPayment {
            receipt_id: receipt.receipt_id,
            payer_account_id: doctrine::account(&config),
            seat: HOME_SEAT,
            amount_micros: MICHIGAN_COUNTY_FILING_FEE_MICROS,
        })
    );
    let campaign = election(&filed.state)
        .campaign
        .as_ref()
        .expect("a campaign");
    assert_eq!(campaign.candidacies.len(), 1);
    assert_eq!(campaign.candidacies[0].seat, HOME_SEAT);
    assert_eq!(campaign.candidacies[0].member, member);
    assert_eq!(campaign.candidacies[0].filed_period, state.period + 1);
    assert_eq!(campaign.candidacies[0].receipt_id, receipt.receipt_id);
    practice_contract::validate_organizer_period_entries(&config, &filed.journal)
        .expect("the period's evidence is valid");
    let events = practice_contract::organizer_receipt_events(
        receipt,
        Some(&filed.journal),
        &OrganizerActParties::of(&config),
        [7; 32],
        0,
    )
    .expect("the receipt's events");
    assert_eq!(
        events.act.cost,
        EventCost {
            hours: CONTACT_HOURS,
            money_micros: MICHIGAN_COUNTY_FILING_FEE_MICROS,
        },
        "the filing's act shows the fee it paid"
    );

    // A micro short: nothing is filed and nothing spent.
    let short = resolve(
        &config,
        &state,
        file(HOME_SEAT, member),
        MICHIGAN_COUNTY_FILING_FEE_MICROS - 1,
    );
    assert_eq!(
        short.journal.receipts[0].outcome,
        OrganizerOutcome::FilingFeeShort
    );
    assert_eq!(short.journal.receipts[0].hours_spent, 0);
    assert_eq!(short.journal.receipts[0].time_use, vec![]);
    assert_eq!(short.journal.campaign_payment, None);
    assert_eq!(
        election(&short.state)
            .campaign
            .as_ref()
            .expect("a campaign")
            .candidacies,
        vec![]
    );

    // A forged payment is no evidence.
    let mut forged = filed.journal.clone();
    forged
        .campaign_payment
        .as_mut()
        .expect("a payment")
        .amount_micros -= 1;
    assert_eq!(
        practice_contract::validate_organizer_period_entries(&config, &forged),
        Err(OrganizerError::InvalidState)
    );

    // An organization with no account of its own cannot cover the fee at all.
    let mut accountless = campaigning();
    accountless.collection = None;
    accountless.agitation = None;
    practice_contract::validate_organizer_config(&accountless).expect("a campaign with no account");
    let state = declared_at(&accountless, 3);
    assert_eq!(
        agitation::refusal(&accountless, &state, file(HOME_SEAT, organizer(&state))),
        Some(OrganizerRefusal::FilingFeeUncovered)
    );
}

/// A canvass is a contact at a door of the neighbourhood hex: it reaches one household there, and
/// one more for each unit of readiness agitation left at the hex, which it spends (design B.6, as
/// the workplace contact reads readiness).
#[test]
fn a_canvass_reaches_a_door_and_the_readiness_at_its_hex_reaches_more() {
    let config = campaigning();
    let state = declared_at(&config, 3);
    let canvassed = resolve(&config, &state, canvass(), 0);
    let receipt = &canvassed.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::CanvassMade);
    assert_eq!(receipt.hours_spent, CONTACT_HOURS);
    assert_eq!(
        election(&canvassed.state)
            .campaign
            .as_ref()
            .expect("a campaign")
            .doors,
        1
    );

    // Agitation at the neighbourhood hex leaves readiness there; the canvass spends it on doors.
    let agitated = resolve(
        &config,
        &state,
        OrganizerChoice::Agitate {
            site: agitation::neighbourhood().as_u64(),
        },
        0,
    );
    let units = |state: &OrganizerState| {
        state
            .agitation
            .as_ref()
            .expect("a stock")
            .units(agitation::neighbourhood(), agitation::class(&config))
    };
    let mut faded = agitated.state.agitation.clone().expect("a stock");
    faded.fade();
    let ready = faded.units(agitation::neighbourhood(), agitation::class(&config));
    assert!(ready > 0, "readiness stands at the hex after the fade");
    let canvassed = resolve(&config, &agitated.state, canvass(), 0);
    assert_eq!(
        election(&canvassed.state)
            .campaign
            .as_ref()
            .expect("a campaign")
            .doors,
        1 + u64::from(ready)
    );
    assert_eq!(
        units(&canvassed.state),
        0,
        "the canvass spends the readiness"
    );

    // A canvass happens at the neighbourhood hex and nowhere else.
    assert_eq!(
        agitation::refusal(
            &config,
            &state,
            OrganizerChoice::Canvass {
                site: agitation::HEXAGON,
            }
        ),
        Some(OrganizerRefusal::InvalidCommand)
    );
}

/// C.4: the electoral road is open to every trunk. No node gives a vote, a discount or a bonus: an
/// organization that plays the tree and holds no node may campaign, and a node it holds changes
/// nothing a campaign's act costs. Only agitation, which the mass line opens, adds doors.
#[test]
fn every_doctrine_trunk_may_campaign_and_no_node_changes_an_act_of_the_campaign() {
    let mut config = campaigning();
    config.doctrine = Some(OrganizerDoctrineTerms::default());
    config.strike = Some(practice_contract::OrganizerStrikeTerms {
        site_id: [21; 32],
        unit_id: [22; 32],
    });
    practice_contract::validate_organizer_config(&config).expect("a campaign on the tree");
    let state = agitation::at_period(&config, 3);
    assert_eq!(
        agitation::refusal(
            &config,
            &state,
            OrganizerChoice::Agitate {
                site: agitation::neighbourhood().as_u64()
            }
        ),
        Some(OrganizerRefusal::DoctrineLineMissing),
        "agitation waits for its line"
    );
    let preview = |state: &OrganizerState, choice| {
        practice_contract::preview_organizer(
            &config,
            state,
            &support::command(&config, state, choice),
        )
        .expect("the choice previews")
    };
    assert_eq!(preview(&state, declare(programme())).refusal, None);
    let declared = resolve(&config, &state, declare(programme()), 0).state;
    let held = resolve(
        &config,
        &declared,
        doctrine::declare(SOCIAL_INVESTIGATION),
        0,
    )
    .state;
    for choice in [canvass(), file(HOME_SEAT, organizer(&declared))] {
        let without = preview(&declared, choice);
        let with = preview(&held, choice);
        assert_eq!(without.refusal, None, "{choice:?} is the base loop");
        assert_eq!(with.refusal, None);
        assert_eq!(without.required_hours, with.required_hours, "{choice:?}");
    }
}

/// C.1: each act in its cell of the 3x3 grid. A canvass is Organize, a base practice; the
/// declaration, the filings, the members' order and a motion file in their cells with no practice,
/// because the practice list is closed and pinned. A declaration of a campaign shares its cell
/// with a doctrine adoption, and is told from it by carrying no node.
#[test]
fn each_act_of_the_campaign_files_in_its_cell_of_the_grid() {
    let cell = |row, column| GridCell { row, column };
    let member = OrganizationMemberId::derive(organization::ORGANIZATION, [7; 32]);
    let cases = [
        (
            declare(programme()),
            None,
            cell(
                GridCell::ROW_BUILD_ORGANIZATION,
                GridCell::COLUMN_ORGANIZATION,
            ),
        ),
        (
            file(HOME_SEAT, member),
            None,
            cell(
                GridCell::ROW_BUILD_ORGANIZATION,
                GridCell::COLUMN_OTHER_ACTORS,
            ),
        ),
        (
            canvass(),
            Some(PracticeId::Organize),
            cell(GridCell::ROW_PROJECT_POWER, GridCell::COLUMN_POPULATION),
        ),
        (
            OrganizerChoice::SendMembers {
                to: OrganizerMemberHours::Doors,
            },
            None,
            cell(
                GridCell::ROW_MANAGE_RESOURCES,
                GridCell::COLUMN_ORGANIZATION,
            ),
        ),
        (
            OrganizerChoice::MoveBill {
                bill: OrganizerBill::CountyPayFloor(OrganizerRate {
                    hourly_micros: TWENTY_DOLLARS,
                }),
            },
            None,
            cell(GridCell::ROW_PROJECT_POWER, GridCell::COLUMN_OTHER_ACTORS),
        ),
    ];
    let config = support::config();
    let parties = OrganizerActParties::of(&config);
    for (choice, practice, expected) in cases {
        assert_eq!(
            practice_contract::organizer_choice_cell(choice),
            Some(expected),
            "{choice:?}"
        );
        assert_eq!(
            practice_contract::organizer_choice_practice(choice).map(|(practice, _)| practice),
            practice,
            "{choice:?}"
        );
        let receipt = practice_contract::OrganizerReceipt {
            receipt_id: [1; 32],
            commitment_id: Some([2; 32]),
            actor_id: organization::ORGANIZATION,
            period: 6,
            choice,
            standing_work: false,
            outcome: OrganizerOutcome::CanvassMade,
            hours_spent: 0,
            partner_actor_id: None,
            partner_response: OrganizerPartnerResponse::NotRequested,
            observation_ids: vec![],
            contact_product_id: None,
            time_use: vec![],
        };
        let events =
            practice_contract::organizer_receipt_events(&receipt, None, &parties, [7; 32], 0)
                .expect("the receipt's events");
        assert_eq!(events.act.cell, Some(expected), "{choice:?}");
        assert_eq!(
            events.act.practice,
            practice.map(EventPractice::Practice),
            "{choice:?}"
        );
        assert_eq!(
            events.act.actor,
            Some(EventActor::Organization(organization::ORGANIZATION))
        );
        assert_eq!(
            events.act.site,
            matches!(choice, OrganizerChoice::Canvass { .. })
                .then(|| agitation::neighbourhood().as_u64()),
            "only a canvass happens at a hex"
        );
    }
}

/// A motion needs a seat. The county's seating writes the seats the organization holds into its
/// book; the motion's bill is a row of the county's law for the body to vote on.
#[test]
fn moving_a_bill_needs_a_seat() {
    let config = campaigning();
    let state = agitation::at_period(&config, 60);
    let motion = OrganizerChoice::MoveBill {
        bill: OrganizerBill::OrderWhenShort(CountyDebtOrder::Force),
    };
    assert_eq!(
        agitation::refusal(&config, &state, motion),
        Some(OrganizerRefusal::NoSeat)
    );
    let mut seated = state.clone();
    seated.election = Some(OrganizerElectionBook {
        campaign: None,
        seats: vec![HOME_SEAT],
    });
    practice_contract::validate_organizer_pair(&config, &seated).expect("a seat in the book");
    assert_eq!(agitation::refusal(&config, &seated, motion), None);
    let moved = resolve(&config, &seated, motion, 0);
    let receipt = &moved.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::BillMoved);
    assert_eq!(receipt.hours_spent, CONTACT_HOURS);
    let row = &moved.journal.motion.as_ref().expect("the motion").bill;
    assert_eq!(
        moved
            .journal
            .motion
            .as_ref()
            .expect("the motion")
            .receipt_id,
        receipt.receipt_id
    );
    assert_eq!(row.lever, Lever::OrderWhenShort);
    assert_eq!(row.jurisdiction, LawJurisdiction::Place(*b"26163"));
    assert_eq!(row.value, LawValue::DebtOrder(CountyDebtOrder::Force));
    assert_eq!(
        row.effective.from,
        seated.period + 3,
        "moved in N, voted at N+1, in force at N+2"
    );
    // A seat the body does not have is no seat.
    seated.election = Some(OrganizerElectionBook {
        campaign: None,
        seats: vec![16],
    });
    assert_eq!(
        practice_contract::validate_organizer_pair(&config, &seated),
        Err(OrganizerError::InvalidState)
    );
}

/// C.3: a candidacy names a person. The member the filing names is named by its receipt, so City
/// PD's file can know them once it captures the record; a canvass names the organizer alone, as
/// agitation does.
#[test]
fn a_candidacy_names_its_member_and_a_canvass_the_organizer() {
    let config = campaigning();
    let opening = practice_contract::initial_organizer_state(&config).expect("opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let period = |state: &OrganizerState, journal: &mut OrganizerPeriodJournal, choice, funds| {
        let accepted = organization::accept(&config, state, choice);
        let resources = organization::resources(&config, state.period + 1);
        let practice = practice_contract::resolve_organizer_period_with_time(
            &config,
            state,
            &support::facts(state.period + 1, 160),
            Some(&accepted),
            &resources,
            OrganizerMaterialSupport {
                aid: &[],
                collection: None,
                funds_micros: funds,
            },
        )
        .expect("the practice resolves");
        let resolved = practice_contract::resolve_organization_period(
            &config,
            state,
            journal,
            Some(&accepted),
            practice,
            &resources,
            &[],
            &OrganizationWorkplace::none(),
            &OrganizationDetentions::none(),
            &[],
        )
        .expect("the organization's period resolves");
        journal.append(resolved.journal.clone()).expect("appends");
        practice_contract::validate_organizer_journal(&config, &resolved.state, journal)
            .expect("the state and its evidence validate together");
        resolved
    };
    let one = period(&opening, &mut journal, declare(programme()), 0);
    let member = organizer(&one.state);
    let two = period(
        &one.state,
        &mut journal,
        file(HOME_SEAT, member),
        MICHIGAN_COUNTY_FILING_FEE_MICROS,
    );
    let filed = &two.journal.receipts[0];
    assert_eq!(filed.outcome, OrganizerOutcome::CandidacyFiled);
    let named = |state: &OrganizerState, receipt: [u8; 32]| {
        state
            .organization
            .as_ref()
            .expect("the book")
            .roster
            .member(member)
            .expect("the organizer")
            .named_by
            .contains(&receipt)
    };
    assert!(named(&two.state, filed.receipt_id));
    let three = period(&two.state, &mut journal, canvass(), 0);
    assert!(named(&three.state, three.journal.receipts[0].receipt_id));
}

/// B.6: the members' contact hours go to their workplaces, where they grow the organization, or to
/// doors in the home district, where they carry the programme, and never both. The order stands
/// until it is changed, and it costs the organizer no hours. Contacts at a workplace carry the
/// programme too: the campaign keeps the households they reach there.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one campaign's members are sent to doors, kept there and sent back, period by period"
)]
fn members_hours_go_to_doors_or_to_workplaces_and_never_both() {
    let mut config = growth::config(1);
    config.election = Some(election_terms());
    practice_contract::validate_organizer_config(&config).expect("a campaign with members");
    let (five, mut journal) = growth::joined(&config);
    let facts = growth::both(40);
    let workplace = OrganizationWorkplace {
        pools: &growth::POOLS,
        slices: &facts,
        strike_pay: &[],
        walked_out: &[],
        care: &[],
    };
    let next = |state: &OrganizerState, journal: &mut OrganizerPeriodJournal, choice| {
        slices::period_at(
            &config,
            state,
            journal,
            Some(&slices::choose(&config, state, choice)),
            &workplace,
        )
    };
    // Period 6: the campaign is declared; the members' hours still go to their workplace.
    let six = next(&five.state, &mut journal, declare(programme()));
    let met = six.journal.meeting.as_ref().expect("met");
    assert_eq!(met.member_contacts.len(), 1);
    assert!(!met.member_contacts[0].at_doors);
    assert_eq!(met.member_contacts[0].households_reached, 3);
    let campaign = election(&six.state).campaign.as_ref().expect("a campaign");
    assert_eq!(
        campaign.workplaces,
        vec![OrganizerWorkplaceReach {
            workplace: growth::THERE,
            households: 3,
        }],
        "the contacts at the workplace carry the programme"
    );
    assert_eq!(campaign.doors, 0);

    // Period 7: to doors. The same hours reach three households at doors and invite nobody.
    let seven = next(
        &six.state,
        &mut journal,
        OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::Doors,
        },
    );
    assert_eq!(
        seven.journal.receipts[0].outcome,
        OrganizerOutcome::MembersSent
    );
    assert_eq!(seven.journal.receipts[0].hours_spent, 0, "a standing order");
    let met = seven.journal.meeting.as_ref().expect("met");
    assert_eq!(met.member_contacts.len(), 1);
    assert!(met.member_contacts[0].at_doors);
    assert_eq!(met.member_contacts[0].households_reached, 3);
    assert_eq!(
        met.member_contacts[0].hours,
        six.journal.meeting.as_ref().expect("met").member_contacts[0].hours,
        "the same hours, given at doors"
    );
    assert!(
        met.invitations.iter().all(|row| row.slice.is_none()),
        "hours at doors invite nobody at the workplace"
    );
    let campaign = election(&seven.state)
        .campaign
        .as_ref()
        .expect("a campaign");
    assert_eq!(campaign.members_to, OrganizerMemberHours::Doors);
    assert_eq!(campaign.doors, 3);
    assert_eq!(campaign.workplaces[0].households, 3, "nothing more at work");

    // Period 8: the order stands.
    let eight = next(&seven.state, &mut journal, OrganizerChoice::PauseStanding);
    assert!(eight.journal.meeting.as_ref().expect("met").member_contacts[0].at_doors);
    assert_eq!(
        election(&eight.state)
            .campaign
            .as_ref()
            .expect("a campaign")
            .doors,
        6
    );

    // Period 9: back to the workplace.
    let nine = next(
        &eight.state,
        &mut journal,
        OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::Workplaces,
        },
    );
    let met = nine.journal.meeting.as_ref().expect("met");
    assert!(!met.member_contacts[0].at_doors);
    let campaign = election(&nine.state).campaign.as_ref().expect("a campaign");
    assert_eq!(campaign.doors, 6, "no door this period");
    assert!(campaign.workplaces[0].households > 3);
    assert!(
        nine.journal
            .meeting
            .as_ref()
            .expect("met")
            .membership
            .iter()
            .all(|row| row.decision != MembershipDecision::Leave),
        "the order changes no member's weighing"
    );
    practice_contract::validate_organizer_journal(&config, &nine.state, &journal)
        .expect("the state and its evidence validate together");

    // An organization with no member slice to give hours has no member to send.
    let bare = campaigning();
    let state = declared_at(&bare, 3);
    assert_eq!(
        agitation::refusal(
            &bare,
            &state,
            OrganizerChoice::SendMembers {
                to: OrganizerMemberHours::Doors,
            }
        ),
        Some(OrganizerRefusal::NoMemberToName)
    );
}

/// ADR441: the members' hours go to common land by a standing order that needs no campaign, and come back by another.
/// They invite nobody meanwhile, and a campaign's order to its doors takes them off the land.
#[test]
fn members_tend_common_land_by_a_standing_order_until_they_are_brought_back() {
    let mut config = growth::config(1);
    let send = |to| OrganizerChoice::SendMembers { to };
    let (five, mut journal) = growth::joined(&config);
    assert_eq!(
        agitation::refusal(&config, &five.state, send(OrganizerMemberHours::CommonLand)),
        Some(OrganizerRefusal::InvalidCommand),
        "a country without land has none to tend"
    );
    config
        .organization
        .as_mut()
        .expect("the terms")
        .common_land_hours = 20;
    practice_contract::validate_organizer_config(&config).expect("a campaign with land");
    let (five, fresh) = growth::joined(&config);
    journal.clone_from(&fresh);
    let facts = growth::both(40);
    let workplace = OrganizationWorkplace {
        pools: &growth::POOLS,
        slices: &facts,
        strike_pay: &[],
        walked_out: &[],
        care: &[],
    };
    let next = |state: &OrganizerState, journal: &mut OrganizerPeriodJournal, choice| {
        slices::period_at(
            &config,
            state,
            journal,
            Some(&slices::choose(&config, state, choice)),
            &workplace,
        )
    };
    let known = |state: &OrganizerState, journal: &OrganizerPeriodJournal| {
        practice_contract::organizer_view(&config, state, journal, config.controlled_actor_id)
            .expect("the view")
            .common_land
            .expect("the campaign has common land")
    };
    let before = known(&five.state, &journal);
    assert_eq!(
        (before.ordered, before.hours, before.members),
        (false, 0, true)
    );

    // Period 6: the order. The hours they would have given at work go to the land and invite nobody.
    let six = next(
        &five.state,
        &mut journal,
        send(OrganizerMemberHours::CommonLand),
    );
    assert_eq!(
        six.journal.receipts[0].outcome,
        OrganizerOutcome::MembersSent
    );
    assert_eq!(six.journal.receipts[0].hours_spent, 0, "a standing order");
    let met = six.journal.meeting.as_ref().expect("met");
    let made = &met.member_contacts[0];
    assert!(made.on_common_land && !made.at_doors);
    assert!(met.invitations.iter().all(|row| row.slice.is_none()));
    let after = known(&six.state, &journal);
    assert!(after.ordered);
    assert_eq!(Some(after.hours), made.hours_given());
    // Five households of one group and one of another, 20 hours each, and each group has 40 free.
    assert_eq!(after.hours, 40 + 20);

    // Period 7: the order stands. Without a campaign there are no doors to send them to.
    let seven = next(&six.state, &mut journal, OrganizerChoice::PauseStanding);
    let met = seven.journal.meeting.as_ref().expect("met");
    assert!(met.member_contacts[0].on_common_land);
    assert_eq!(
        agitation::refusal(&config, &seven.state, send(OrganizerMemberHours::Doors)),
        Some(OrganizerRefusal::CampaignUnavailable)
    );

    // Period 8: back at work, where they invite again.
    let eight = next(
        &seven.state,
        &mut journal,
        send(OrganizerMemberHours::Workplaces),
    );
    let met = eight.journal.meeting.as_ref().expect("met");
    assert!(!met.member_contacts[0].on_common_land);
    assert!(met.invitations.iter().any(|row| row.slice.is_some()));
    assert!(!known(&eight.state, &journal).ordered);
    practice_contract::validate_organizer_journal(&config, &eight.state, &journal)
        .expect("the state and its evidence validate together");
}

/// Where a campaign stands, its members' hours go to one place at a time: the land, then doors.
#[test]
fn a_campaigns_order_to_its_doors_takes_the_members_off_the_land() {
    let mut config = growth::config(1);
    config.election = Some(election_terms());
    config
        .organization
        .as_mut()
        .expect("the terms")
        .common_land_hours = 20;
    practice_contract::validate_organizer_config(&config).expect("a campaign with land");
    let (five, mut journal) = growth::joined(&config);
    let facts = growth::both(40);
    let workplace = OrganizationWorkplace {
        pools: &growth::POOLS,
        slices: &facts,
        strike_pay: &[],
        walked_out: &[],
        care: &[],
    };
    let mut state = five.state;
    let mut went = Vec::new();
    for choice in [
        declare(programme()),
        OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::CommonLand,
        },
        OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::Doors,
        },
    ] {
        let command = slices::choose(&config, &state, choice);
        let closed = slices::period_at(&config, &state, &mut journal, Some(&command), &workplace);
        let made = &closed
            .journal
            .meeting
            .as_ref()
            .expect("met")
            .member_contacts[0];
        let campaign = election(&closed.state)
            .campaign
            .as_ref()
            .expect("a campaign");
        went.push((made.on_common_land, made.at_doors, campaign.doors));
        state = closed.state;
    }
    assert_eq!(
        went,
        [(false, false, 0), (true, false, 0), (false, true, 3)]
    );
}

/// The members' hours go to a care program by the same standing order, and to one program at a time.
#[test]
fn members_leave_the_land_for_a_care_program_and_invite_nobody_there() {
    let mut config = growth::config(1);
    let send = |to| OrganizerChoice::SendMembers { to };
    let (five, _) = growth::joined(&config);
    assert_eq!(
        agitation::refusal(&config, &five.state, send(OrganizerMemberHours::Care)),
        Some(OrganizerRefusal::InvalidCommand),
        "this campaign offers no care program"
    );
    let terms = config.organization.as_mut().expect("the terms");
    terms.common_land_hours = 20;
    terms.care = Some(OrganizerCareTerms {
        good_id: [8; 32],
        unit_id: [9; 32],
        hours_per_household: 10,
        units: 500,
        units_take_hours: 250,
    });
    practice_contract::validate_organizer_config(&config).expect("a campaign with both");
    let (five, mut journal) = growth::joined(&config);
    let facts = growth::both(40);
    let workplace = OrganizationWorkplace {
        pools: &growth::POOLS,
        slices: &facts,
        strike_pay: &[],
        walked_out: &[],
        care: &[],
    };
    let mut state = five.state;
    let mut went = Vec::new();
    for to in [
        OrganizerMemberHours::CommonLand,
        OrganizerMemberHours::Care,
        OrganizerMemberHours::Workplaces,
    ] {
        let command = slices::choose(&config, &state, send(to));
        let closed = slices::period_at(&config, &state, &mut journal, Some(&command), &workplace);
        let met = closed.journal.meeting.as_ref().expect("met");
        let made = &met.member_contacts[0];
        let view = practice_contract::organizer_view(
            &config,
            &closed.state,
            &journal,
            config.controlled_actor_id,
        )
        .expect("the view");
        let care = view.care.expect("the campaign offers one");
        assert_eq!(care.ordered, to == OrganizerMemberHours::Care);
        let invites = met.invitations.iter().any(|row| row.slice.is_some());
        went.push((
            made.on_common_land,
            made.giving_care,
            made.at_work(),
            invites,
            care.hours,
        ));
        state = closed.state;
    }
    assert_eq!(
        went,
        [
            (true, false, false, false, 0),
            // Four of five households of one group, whose 40 free hours hold no fifth, and the one of another: 10 hours each.
            (false, true, false, false, 50),
            (false, false, true, true, 0),
        ]
    );
    let terms = config.organization.expect("the terms").care.expect("care");
    assert_eq!(terms.units_in(60), Some(120));
}

/// The two public record kinds of the campaign. Each names the organizer's receipt and nothing
/// else, so City PD opens a case from it as from every record that carries a receipt (design
/// C.2, C.3): a campaign is lawful, and the law makes it public.
#[test]
fn a_candidacy_and_a_canvass_are_public_records_of_their_receipt() {
    let policy = PublicVenuePolicy::new([1; 16], 2, 3, 4, [5; 16], 6, 3, [7; 32], [8; 32])
        .expect("public venue fixture supplies valid evidence");
    for (kind, slug) in [
        (
            PublicVenueRecordKind::CandidacyFiled {
                organizer_receipt_id: [9; 32],
            },
            "candidacy_filed",
        ),
        (
            PublicVenueRecordKind::CanvassMade {
                organizer_receipt_id: [9; 32],
            },
            "canvass_made",
        ),
    ] {
        assert_eq!(kind.organizer_receipt_id(), Some([9; 32]));
        let record =
            PublicVenueRecord::from_policy(&policy, 3, kind.clone()).expect("a record of period 3");
        let bytes = practice_contract::encode_public_venue_record(&policy, &record)
            .expect("the record encodes");
        assert!(std::str::from_utf8(&bytes)
            .expect("JSON after the domain")
            .contains(&format!("\"kind\":\"{slug}\",\"organizer_receipt_id\"")));
        assert_eq!(
            practice_contract::decode_public_venue_record(&policy, &bytes).expect("reads back"),
            record
        );
        assert!(PublicVenueRecord::from_policy(&policy, 0, kind).is_err());
    }
}

/// A campaign nobody declares leaves every byte: a period resolved with the county's election
/// terms and no act of the campaign is the period without them, but for the empty book.
#[test]
fn a_campaign_nobody_declares_leaves_every_byte() {
    let with = campaigning();
    let mut without = with.clone();
    without.election = None;
    for choice in [
        OrganizerChoice::Reinforce,
        OrganizerChoice::Agitate {
            site: agitation::HEXAGON,
        },
    ] {
        let a = resolve(&with, &agitation::at_period(&with, 3), choice, 0);
        let b = resolve(&without, &agitation::at_period(&without, 3), choice, 0);
        assert_eq!(a.journal, b.journal, "{choice:?}");
        assert_eq!(a.state.election, Some(OrganizerElectionBook::default()));
        let mut a_state = a.state;
        a_state.election = None;
        assert_eq!(a_state, b.state, "{choice:?}");
    }
}
