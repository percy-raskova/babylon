use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    Band, CausalEvent, CityPdDecision, CityPdDecisionReceipt, CityPdIntent, CityPdOutcome,
    CityPdReceipt, EventActor, EventCause, EventCost, EventError, EventId, EventKind, EventLog,
    EventPractice, EventTarget, GridCell, OrganizerActParties, OrganizerChoice,
    OrganizerHearingOffer, OrganizerInquiry, OrganizerOutcome, OrganizerPartnerResponse,
    OrganizerPrisonHours, OrganizerPrisonWork, OrganizerReceipt, OrganizerStrikeTerms, PositionKey,
    PracticeId,
};

#[path = "organizer/support.rs"]
#[allow(
    dead_code,
    unused_imports,
    reason = "this file needs only the shared campaign the organizer tests read"
)]
mod support;

fn act(causes: Vec<EventCause>, period: u64, ordinal: u32) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::Organization(7)),
        cell: Some(GridCell {
            row: GridCell::ROW_PROJECT_POWER,
            column: GridCell::COLUMN_POPULATION,
        }),
        practice: Some(EventPractice::Practice(PracticeId::Agitate)),
        target: Some(EventTarget::Households),
        site: Some(0x0872_8308_7fff_ffff),
        causes,
        draws: vec![],
        writes: vec![],
        cost: EventCost {
            hours: 4,
            money_micros: 0,
        },
        period,
        ordinal,
    }
}

fn outcome(causes: Vec<EventCause>, period: u64, ordinal: u32) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes,
        draws: vec![],
        writes: vec![],
        cost: EventCost::default(),
        period,
        ordinal,
    }
}

fn order(byte: u8) -> EventCause {
    EventCause::Decision([byte; 32])
}

fn organizer_receipt(choice: OrganizerChoice) -> OrganizerReceipt {
    OrganizerReceipt {
        receipt_id: [1; 32],
        commitment_id: Some([2; 32]),
        actor_id: 41,
        period: 6,
        choice,
        standing_work: false,
        outcome: OrganizerOutcome::ContactCompleted,
        hours_spent: 3,
        partner_actor_id: None,
        partner_response: OrganizerPartnerResponse::NotRequested,
        observation_ids: vec![],
        contact_product_id: None,
        time_use: vec![],
    }
}

#[test]
fn an_event_log_appends_an_act_and_its_outcome() {
    let mut log = EventLog::new();
    let act_id = log
        .append(act(vec![order(9)], 1, 0))
        .expect("an act with an order");
    let outcome_id = log
        .append(outcome(vec![EventCause::Event(act_id)], 1, 1))
        .expect("an outcome caused by a recorded act");
    assert_ne!(act_id, outcome_id, "an act and its outcome differ");
    assert_eq!(log.len(), 2, "both events are recorded");
    assert!(
        log.contains(act_id) && log.contains(outcome_id),
        "the record knows both ids"
    );
}

#[test]
fn an_event_log_refuses_an_act_with_no_cause() {
    assert_eq!(
        EventLog::new().append(act(vec![], 1, 0)),
        Err(EventError::ActWithoutCause),
        "every act names at least one cause"
    );
}

#[test]
fn an_event_log_refuses_an_outcome_without_an_event_cause() {
    assert_eq!(
        EventLog::new().append(outcome(vec![order(9)], 1, 0)),
        Err(EventError::OutcomeWithoutEventCause),
        "an outcome must name the event that caused it, not only a decision"
    );
}

#[test]
fn an_event_log_refuses_an_unknown_event_cause() {
    let unknown = EventId([5; 32]);
    assert_eq!(
        EventLog::new().append(act(vec![EventCause::Event(unknown)], 1, 0)),
        Err(EventError::UnknownCause(unknown)),
        "a cause must already be in the record"
    );
}

#[test]
fn an_event_log_refuses_a_duplicate_event() {
    let mut log = EventLog::new();
    let event = act(vec![order(9)], 1, 0);
    log.append(event.clone()).expect("first act");
    // The id covers (period, ordinal), which strictly increases, so a repeat is
    // caught by its place before its id is compared.
    assert_eq!(
        log.append(event),
        Err(EventError::OutOfOrder),
        "an exact repeat is refused"
    );
    assert_eq!(log.len(), 1, "the refused repeat is not recorded");
}

#[test]
fn an_event_log_refuses_an_ordinal_going_backwards() {
    let mut log = EventLog::new();
    log.append(act(vec![order(9)], 2, 5)).expect("first act");
    assert_eq!(
        log.append(act(vec![order(8)], 2, 4)),
        Err(EventError::OutOfOrder),
        "the ordinal must increase within a period"
    );
    assert_eq!(
        log.append(act(vec![order(8)], 1, 9)),
        Err(EventError::OutOfOrder),
        "the period must not decrease"
    );
    log.append(act(vec![order(8)], 3, 0))
        .expect("a later period restarts the ordinal");
}

#[test]
fn an_event_log_checks_actor_cell_and_cost() {
    let mut no_target = act(vec![order(9)], 1, 0);
    no_target.target = None;
    let mut outcome_at = outcome(vec![order(9)], 1, 0);
    outcome_at.target = Some(VISITED);
    let mut no_actor = act(vec![order(9)], 1, 0);
    no_actor.actor = None;
    let mut actor_outcome = outcome(vec![], 1, 0);
    actor_outcome.actor = Some(EventActor::StateApparatus(3));
    let mut wide_cell = act(vec![order(9)], 1, 0);
    wide_cell.cell = Some(GridCell { row: 3, column: 0 });
    let mut negative = act(vec![order(9)], 1, 0);
    negative.cost.money_micros = -1;
    let cases = [
        (no_actor, EventError::ActWithoutActor),
        (no_target, EventError::ActWithoutTarget),
        (outcome_at, EventError::OutcomeWithActFields),
        (actor_outcome, EventError::OutcomeWithActor),
        (wide_cell, EventError::GridCellOutOfRange),
        (negative, EventError::NegativeCost),
        (
            act(vec![order(9), order(9)], 1, 0),
            EventError::DuplicateCause(order(9)),
        ),
    ];
    for (event, expected) in cases {
        assert_eq!(
            EventLog::new().append(event),
            Err(expected),
            "the event breaks one shape rule"
        );
    }
}

#[test]
fn validate_event_dag_accepts_a_good_sequence_and_refuses_a_bad_one() {
    let first = act(vec![order(9)], 1, 0);
    let first_id = first.event_id();
    let answer = act(vec![EventCause::Event(first_id), order(4)], 1, 1);
    let answer_id = answer.event_id();
    let closing = outcome(
        vec![EventCause::Event(first_id), EventCause::Event(answer_id)],
        2,
        0,
    );
    let good = vec![first.clone(), answer.clone(), closing.clone()];
    assert_eq!(
        practice_contract::validate_event_dag(&good),
        Ok(()),
        "every cause is earlier and every act has a cause"
    );
    let reversed_closing = outcome(vec![EventCause::Event(answer_id)], 1, 0);
    let bad = vec![reversed_closing, first, answer];
    assert_eq!(
        practice_contract::validate_event_dag(&bad),
        Err(EventError::UnknownCause(answer_id)),
        "an outcome recorded before its cause is refused"
    );
}

#[test]
fn event_ids_follow_content() {
    let base = act(vec![order(9)], 1, 0);
    assert_eq!(
        base.event_id(),
        base.clone().event_id(),
        "equal content gives an equal id"
    );
    assert_ne!(
        base.event_id(),
        act(vec![order(8)], 1, 0).event_id(),
        "a changed cause gives a different id"
    );
}

#[test]
fn an_event_round_trips_through_serde() {
    let mut event = act(vec![order(9)], 1, 0);
    event.cost.money_micros = 12_500_000;
    let text = serde_json::to_string(&event).expect("an event serializes");
    let back: CausalEvent = serde_json::from_str(&text).expect("an event deserializes");
    assert_eq!(back, event, "the round trip keeps every field");
    assert!(
        serde_json::from_str::<CausalEvent>(&text.replacen('{', "{\"extra\":1,", 1)).is_err(),
        "an unknown field is refused"
    );
}

#[test]
fn the_organizer_adapter_files_each_choice_in_its_event_cell() {
    let manage_other = GridCell {
        row: GridCell::ROW_MANAGE_RESOURCES,
        column: GridCell::COLUMN_OTHER_ACTORS,
    };
    let power_population = GridCell {
        row: GridCell::ROW_PROJECT_POWER,
        column: GridCell::COLUMN_POPULATION,
    };
    let power_other = GridCell {
        row: GridCell::ROW_PROJECT_POWER,
        column: GridCell::COLUMN_OTHER_ACTORS,
    };
    let manage_population = GridCell {
        row: GridCell::ROW_MANAGE_RESOURCES,
        column: GridCell::COLUMN_POPULATION,
    };
    let position = PositionKey {
        group: 1,
        band: Band::Next40,
        crew: Some(2),
        at_work: 1,
        seeking: 0,
        units: 1,
    };
    let cases = [
        (
            OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
            Some((PracticeId::Investigate, manage_other)),
        ),
        (
            OrganizerChoice::Inquiry(OrganizerInquiry::MaintenanceReceived),
            Some((PracticeId::Investigate, manage_other)),
        ),
        (
            OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(COUNTY_WORKPLACE)),
            Some((PracticeId::Investigate, manage_other)),
        ),
        (
            OrganizerChoice::Reinforce,
            Some((PracticeId::Organize, power_population)),
        ),
        (
            OrganizerChoice::OrganizeAt {
                workplace: COUNTY_WORKPLACE,
            },
            Some((PracticeId::Organize, power_population)),
        ),
        (
            OrganizerChoice::ReviewContact(position),
            Some((PracticeId::Organize, power_population)),
        ),
        (
            OrganizerChoice::InviteToHearing(OrganizerHearingOffer::ClaimantOnly),
            Some((PracticeId::Organize, power_population)),
        ),
        (
            OrganizerChoice::Collect,
            Some((PracticeId::MutualAid, manage_population)),
        ),
        (
            OrganizerChoice::LocalAid,
            Some((PracticeId::MutualAid, manage_population)),
        ),
        (
            OrganizerChoice::RemoteAid,
            Some((PracticeId::MutualAid, manage_population)),
        ),
        (OrganizerChoice::Hold, None),
        (OrganizerChoice::PauseStanding, None),
        (OrganizerChoice::ResumeStanding, None),
        (
            OrganizerChoice::CallStrike {
                asked_steps: 2,
                workplace: None,
            },
            Some((PracticeId::Strike, power_other)),
        ),
        (OrganizerChoice::WithdrawStrike, None),
        (
            OrganizerChoice::Agitate {
                site: AGITATION_SITE,
            },
            Some((PracticeId::Agitate, power_population)),
        ),
    ];
    for (choice, filed) in cases {
        assert_organizer_choice_filed(choice, filed);
    }
}

/// The workplace City PD visits.
const VISITED: EventTarget = EventTarget::Workplace {
    site_id: [0x43; 32],
    unit_id: [0x44; 32],
};

/// A resolution-7 H3 cell index: where the fixture's agitation happens.
const AGITATION_SITE: u64 = 0x0872_8308_28ff_ffff;

/// A workplace of the organization's county, which an organize-at or a workplace question names.
const COUNTY_WORKPLACE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x33; 32],
    unit_id: [0x34; 32],
};

#[test]
fn an_act_of_agitation_happens_at_its_hex_and_costs_hours_and_no_money() {
    let mut receipt = organizer_receipt(OrganizerChoice::Agitate {
        site: AGITATION_SITE,
    });
    receipt.outcome = OrganizerOutcome::AgitationHeld;
    let events = practice_contract::organizer_receipt_events(
        &receipt,
        None,
        &OrganizerActParties::of(&support::config()),
        [7; 32],
        2,
    )
    .expect("an organizer receipt maps to events");
    assert_eq!(
        events.act.site,
        Some(AGITATION_SITE),
        "the hex is where the act happens"
    );
    assert_eq!(
        events.act.target,
        Some(EventTarget::Households),
        "the hex is where the act happens, and its people are whom it is done to"
    );
    assert_eq!(
        (events.act.cost.hours, events.act.cost.money_micros),
        (3, 0),
        "agitation costs organizer hours and no money"
    );
    let outcome = events.outcome.expect("the act has an outcome");
    assert_eq!(outcome.site, None, "the act, not its outcome, has a site");
    assert_eq!(outcome.writes, ["organizer/AgitationHeld"]);
    let mut log = EventLog::new();
    log.append(events.act).expect("the act is valid");
    log.append(outcome).expect("the outcome follows its act");
}

/// An order that sends the members' hours to a prison is done to it as a workplace, by its number (ADR450, ADR452).
/// The order that calls them back is done to the organization itself.
#[test]
fn an_order_to_a_prison_is_done_to_it_as_a_workplace() {
    let config = support::config();
    let parties = OrganizerActParties::of(&config);
    let target = |work| {
        let receipt = organizer_receipt(OrganizerChoice::SendToPrison { work });
        parties.target(&receipt)
    };
    let send = |prison, to| target(Some(OrganizerPrisonWork { prison, to }));
    let third = send(3, OrganizerPrisonHours::Study);
    assert!(matches!(third, EventTarget::Workplace { .. }));
    assert_eq!(third, send(3, OrganizerPrisonHours::Families));
    assert_eq!(third, practice_contract::prison_workplace(3).into());
    assert_ne!(third, send(4, OrganizerPrisonHours::Study));
    let receipt = organizer_receipt(OrganizerChoice::SendToPrison { work: None });
    assert_eq!(
        target(None),
        EventTarget::Actor(EventActor::Organization(receipt.actor_id))
    );
}

#[test]
fn an_organizer_act_that_names_no_hex_has_no_site() {
    for choice in [
        OrganizerChoice::Reinforce,
        OrganizerChoice::OrganizeAt {
            workplace: COUNTY_WORKPLACE,
        },
        OrganizerChoice::CallStrike {
            asked_steps: 2,
            workplace: None,
        },
        OrganizerChoice::Hold,
    ] {
        let events = practice_contract::organizer_receipt_events(
            &organizer_receipt(choice),
            None,
            &OrganizerActParties::of(&support::config()),
            [7; 32],
            2,
        )
        .expect("an organizer receipt maps to events");
        assert_eq!(events.act.site, None, "{choice:?} names no hex");
    }
}

/// Checks the events one organizer receipt for `choice` maps to.
fn assert_organizer_choice_filed(choice: OrganizerChoice, filed: Option<(PracticeId, GridCell)>) {
    let events = practice_contract::organizer_receipt_events(
        &organizer_receipt(choice),
        None,
        &OrganizerActParties::of(&support::config()),
        [7; 32],
        2,
    )
    .expect("an organizer receipt maps to events");
    assert_eq!(
        events.act.practice,
        filed.map(|(practice, _)| EventPractice::Practice(practice)),
        "{choice:?} files the reference's practice"
    );
    assert_eq!(
        events.act.cell,
        filed.map(|(_, cell)| cell),
        "{choice:?} files the reference's cell"
    );
    assert_eq!(
        events.act.actor,
        Some(EventActor::Organization(41)),
        "the organizer decided"
    );
    assert_eq!(events.act.cost.hours, 3, "the receipt's hours are the cost");
    assert_eq!(
        events.act.causes,
        vec![EventCause::Decision([7; 32])],
        "the order is the act's root cause"
    );
    let outcome = events.outcome.expect("an organizer receipt has an outcome");
    let mut log = EventLog::new();
    let act_id = log.append(events.act).expect("the act is valid");
    assert_eq!(
        outcome.causes,
        vec![EventCause::Event(act_id)],
        "the act caused the outcome"
    );
    log.append(outcome)
        .expect("the outcome follows its act in the record");
}

#[test]
fn the_city_pd_adapter_writes_state_act_and_outcome_events() {
    let intent = CityPdIntent {
        intent_id: [3; 32],
        schema_version: 2,
        campaign_id: [1; 16],
        actor_id: 9,
        authority_id: [2; 16],
        config_digest: [4; 32],
        decision_basis_digest: [5; 32],
        case_id: [6; 32],
        subject_id: 77,
        source_period: 3,
        resolve_period: 5,
        cost_micros: 24_000_000,
    };
    let decision = CityPdDecisionReceipt {
        decision_id: [8; 32],
        campaign_id: [1; 16],
        actor_id: 9,
        period: 4,
        decision_basis_digest: [5; 32],
        decision: CityPdDecision::Selected(intent),
        roll: None,
    };
    let receipt = CityPdReceipt {
        receipt_id: [10; 32],
        campaign_id: [1; 16],
        actor_id: 9,
        case_id: [6; 32],
        intent_id: [3; 32],
        resolve_period: 5,
        outcome: CityPdOutcome::Completed,
        attendance_hours: 1,
        wage_micros: 24_000_000,
        shift_receipt_id: Some([11; 32]),
        payment_receipt_id: Some([12; 32]),
        acquired_public_fact_ids: vec![],
        case_source_evidence_id: None,
        player_witness_evidence_id: None,
    };
    let events = practice_contract::city_pd_events(&decision, Some(&receipt), VISITED, 0, 1)
        .expect("a matching decision and resolution");
    assert_eq!(
        events.act.period, 5,
        "a resolved act is filed in the resolve period, not the decision's"
    );
    assert_eq!(
        events.act.actor,
        Some(EventActor::StateApparatus(9)),
        "the State decided"
    );
    assert_eq!(
        events.act.target,
        Some(VISITED),
        "the visit is done to the workplace"
    );
    assert_eq!(
        events.act.causes,
        vec![EventCause::Decision([8; 32])],
        "the decision receipt is the root cause"
    );
    let outcome = events
        .outcome
        .clone()
        .expect("a resolution gives an outcome");
    assert_eq!(
        (outcome.period, outcome.ordinal),
        (5, 1),
        "the outcome follows its act within the resolve period"
    );
    practice_contract::validate_event_dag(&[events.act, outcome])
        .expect("the act and outcome form a valid record");

    let mut other = receipt;
    other.intent_id = [13; 32];
    assert_eq!(
        practice_contract::city_pd_events(&decision, Some(&other), VISITED, 0, 1),
        Err(EventError::InputMismatch),
        "a resolution of another intent is refused"
    );
    let idle = CityPdDecisionReceipt {
        decision: CityPdDecision::NoCases,
        ..decision
    };
    let events =
        practice_contract::city_pd_events(&idle, None, VISITED, 0, 0).expect("a decision alone");
    assert_eq!(events.outcome, None, "no case selected, nothing resolved");
    assert!(events.act.on_itself(), "and nobody visited");
    assert_eq!(
        events.act.period, 4,
        "an unresolved act stays in the decision's period"
    );
}

#[test]
fn the_grid_and_the_practices_carry_their_player_facing_names() {
    let rows = [
        (GridCell::ROW_BUILD_ORGANIZATION, "Build organization"),
        (GridCell::ROW_PROJECT_POWER, "Project power"),
        (GridCell::ROW_MANAGE_RESOURCES, "Manage resources"),
    ];
    let columns = [
        (GridCell::COLUMN_ORGANIZATION, "Organization"),
        (GridCell::COLUMN_POPULATION, "Population"),
        (GridCell::COLUMN_OTHER_ACTORS, "Other actors"),
    ];
    for (row, row_name) in rows {
        for (column, column_name) in columns {
            let cell = GridCell { row, column };
            assert_eq!(cell.row_label(), Some(row_name));
            assert_eq!(cell.column_label(), Some(column_name));
        }
    }
    let outside = GridCell {
        row: GridCell::SIZE,
        column: GridCell::SIZE,
    };
    assert_eq!(outside.row_label(), None);
    assert_eq!(outside.column_label(), None);
    for (practice, verb) in [
        (PracticeId::Organize, "Organize"),
        (PracticeId::Agitate, "Agitate"),
        (PracticeId::MutualAid, "Mutual aid"),
        (PracticeId::Strike, "Strike"),
        (PracticeId::Blockade, "Blockade"),
        (PracticeId::Occupation, "Occupation"),
        (PracticeId::Damage, "Damage"),
        (PracticeId::CapitalStrike, "Capital strike"),
        (PracticeId::Investigate, "Investigate"),
    ] {
        assert_eq!(practice.label(), verb);
    }
}
