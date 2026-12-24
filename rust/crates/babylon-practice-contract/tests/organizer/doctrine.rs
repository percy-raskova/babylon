//! The organization's declared line (PER-403): a doctrine holding with a dated adoption record, the act
//! that declares a node, the upkeep each period, the lapse cascade, and the acts the line opens.

use super::{agitation, aid, support};
use babylon_practice_contract::OrganizerInquiry;
use babylon_practice_contract::{
    DoctrineAdoption, DoctrineBook, DoctrineLines, EventActor, EventCause, EventCost,
    OrganizerActParties, OrganizerChoice, OrganizerConfig, OrganizerDoctrineNotice,
    OrganizerDoctrinePayment, OrganizerDoctrineTerms, OrganizerError, OrganizerHearingMandate,
    OrganizerHearingOffer, OrganizerOutcome, OrganizerPeriodJournal, OrganizerRefusal,
    OrganizerState, OrganizerStrikeTerms, OrganizerTimeUse, PracticeId, PracticeTargetTag,
    ResolvedOrganizerPeriod, StrikeLine, TreeKind, TreeNodeId, BINDING_MEETINGS, CLOSED_CELLS,
    CRITICISM_AND_SELF_CRITICISM, DOCTRINE_ADOPTION_CELL, FROM_THE_MASSES_TO_THE_MASSES,
    LABOUR_ARISTOCRACY_THESIS, SERVE_THE_PEOPLE, SOCIAL_INVESTIGATION, WORKPLACE_COMMITTEES,
};
use serde_json::Value;

/// The organizer body's standing hours in the fixture: participant 201.
const BODY_HOURS: u64 = 16;

pub(super) fn id(slug: &str) -> TreeNodeId {
    TreeNodeId::new(slug).expect("an authored slug")
}

pub(super) fn declare(slug: &str) -> OrganizerChoice {
    OrganizerChoice::DeclareDoctrine {
        node: id(slug).identity(TreeKind::Doctrine),
    }
}

/// The household-bound campaign with agitation terms, a strike site and the whole doctrine tree: the
/// nodes that are not open yet cost what they are authored to cost, so every price has a test.
pub(super) fn declaring() -> OrganizerConfig {
    let mut config = agitation::agitating();
    config.strike = Some(OrganizerStrikeTerms {
        site_id: [21; 32],
        unit_id: [22; 32],
    });
    config.doctrine = Some(OrganizerDoctrineTerms {
        lines: DoctrineLines::Whole,
    });
    babylon_practice_contract::validate_organizer_config(&config)
        .expect("the doctrine terms are valid");
    config
}

/// The organization's own account in the fixture: the account its collection mandate fills.
pub(super) fn account(config: &OrganizerConfig) -> [u8; 32] {
    config
        .collection
        .as_ref()
        .expect("the fixture collects dues")
        .organization_account_id
}

pub(super) fn book(state: &OrganizerState) -> &DoctrineBook {
    state.doctrine.as_ref().expect("the campaign keeps a book")
}

/// The nodes in study, each with the hours paid toward it.
pub(super) fn studying(state: &OrganizerState) -> Vec<(&str, u64)> {
    book(state)
        .study()
        .iter()
        .map(|row| (row.node.as_str(), row.hours_paid))
        .collect()
}

pub(super) fn held(state: &OrganizerState) -> Vec<(&str, u64)> {
    book(state)
        .adoptions()
        .iter()
        .map(|row| (row.node.as_str(), row.adopted_period))
        .collect()
}

/// Declare each slug in turn, one a period, the organizer's household giving `BODY_HOURS` each period.
fn declared(config: &OrganizerConfig, slugs: &[&str]) -> OrganizerState {
    let mut state = agitation::at_period(config, 3);
    for slug in slugs {
        let resolved = agitation::resolve(config, &state, Some(declare(slug)), BODY_HOURS);
        assert_eq!(
            resolved.journal.receipts[0].outcome,
            OrganizerOutcome::DoctrineDeclared,
            "{slug} is declared"
        );
        state = resolved.state;
    }
    state
}

fn view_notice(
    config: &OrganizerConfig,
    state: &OrganizerState,
    journal: &OrganizerPeriodJournal,
) -> Option<OrganizerDoctrineNotice> {
    babylon_practice_contract::organizer_view(config, state, journal, config.controlled_actor_id)
        .expect("the view projects")
        .doctrine
}

#[test]
fn a_campaign_with_doctrine_terms_opens_an_empty_book_and_one_without_keeps_none() {
    let config = declaring();
    let opening =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    assert_eq!(opening.doctrine, Some(DoctrineBook::default()));
    assert_eq!(
        view_notice(&config, &opening, &OrganizerPeriodJournal::empty()),
        Some(OrganizerDoctrineNotice {
            held: vec![],
            upkeep_hours: 0,
            hours_available: BODY_HOURS,
            organization_account_id: Some(account(&config)),
            studying: vec![],
            lines: DoctrineLines::Whole,
        })
    );

    let without = agitation::agitating();
    let state = agitation::at_period(&without, 3);
    assert_eq!(state.doctrine, None);
    assert_eq!(
        view_notice(
            &without,
            &babylon_practice_contract::initial_organizer_state(&without).expect("it opens"),
            &OrganizerPeriodJournal::empty()
        ),
        None
    );
    assert_eq!(
        agitation::refusal(&without, &state, declare(SOCIAL_INVESTIGATION)),
        Some(OrganizerRefusal::DoctrineUnavailable)
    );
    let config_bytes =
        babylon_practice_contract::encode_organizer_config(&without).expect("the config's bytes");
    let state_bytes =
        babylon_practice_contract::encode_organizer_state(&state).expect("the state's bytes");
    for bytes in [&config_bytes, &state_bytes] {
        assert!(
            !bytes.windows(8).any(|window| window == b"doctrine"),
            "no field of doctrine is written where there is none"
        );
    }
    // The book stands exactly where the terms do.
    assert_eq!(
        babylon_practice_contract::validate_organizer_pair(&without, &opening_at(&config)),
        Err(OrganizerError::InvalidState)
    );
    assert_eq!(
        babylon_practice_contract::validate_organizer_pair(&config, &state),
        Err(OrganizerError::InvalidState)
    );
}

fn opening_at(config: &OrganizerConfig) -> OrganizerState {
    agitation::at_period(config, 3)
}

#[test]
fn declaring_a_root_spends_its_hours_and_dates_the_adoption() {
    let config = declaring();
    let state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    assert_eq!(
        agitation::refusal(&config, &state, declare(SOCIAL_INVESTIGATION)),
        None
    );
    let resolved = agitation::resolve(
        &config,
        &state,
        Some(declare(SOCIAL_INVESTIGATION)),
        BODY_HOURS,
    );
    let receipt = &resolved.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::DoctrineDeclared);
    assert_eq!(receipt.hours_spent, 4, "social investigation costs 4 hours");
    assert_eq!(
        receipt.time_use,
        vec![OrganizerTimeUse {
            contributor_id: 201,
            actor_id: 101,
            hours: 4,
        }],
        "the organizer's own body gives the hours"
    );
    assert_eq!(held(&resolved.state), vec![(SOCIAL_INVESTIGATION, 1)]);
    assert_eq!(
        resolved.journal.doctrine, None,
        "nothing was held, so no upkeep fell due"
    );
    assert_eq!(
        view_notice(
            &config,
            &resolved.state,
            &support::journal_of(&resolved.journal)
        ),
        Some(OrganizerDoctrineNotice {
            held: vec![DoctrineAdoption {
                node: id(SOCIAL_INVESTIGATION),
                adopted_period: 1,
            }],
            upkeep_hours: 1,
            hours_available: BODY_HOURS,
            organization_account_id: Some(account(&config)),
            studying: vec![],
            lines: DoctrineLines::Whole,
        })
    );
    let bytes = babylon_practice_contract::encode_organizer_state(&resolved.state)
        .expect("the state's bytes");
    assert_eq!(
        babylon_practice_contract::decode_organizer_state(&bytes),
        Ok(resolved.state)
    );
}

#[test]
fn a_declaration_needs_its_requirements_and_no_excluding_node() {
    let config = declaring();
    let empty = opening_at(&config);
    assert_eq!(
        agitation::refusal(&config, &empty, declare(FROM_THE_MASSES_TO_THE_MASSES)),
        Some(OrganizerRefusal::DoctrineRequirementMissing)
    );
    assert_eq!(
        agitation::refusal(
            &config,
            &empty,
            OrganizerChoice::DeclareDoctrine { node: [9; 32] }
        ),
        Some(OrganizerRefusal::InvalidCommand),
        "an identity that names no doctrine node is no command"
    );
    let economist = declared(&config, &[WORKPLACE_COMMITTEES]);
    assert_eq!(
        agitation::refusal(&config, &economist, declare(LABOUR_ARISTOCRACY_THESIS)),
        Some(OrganizerRefusal::DoctrineExcluded),
        "economism excludes the anti-imperialist line"
    );
    assert_eq!(
        agitation::refusal(&config, &economist, declare(WORKPLACE_COMMITTEES)),
        Some(OrganizerRefusal::DoctrineAlreadyHeld)
    );
    let thesis = declared(&config, &[LABOUR_ARISTOCRACY_THESIS]);
    assert_eq!(
        agitation::refusal(&config, &thesis, declare(WORKPLACE_COMMITTEES)),
        Some(OrganizerRefusal::DoctrineExcluded),
        "and the anti-imperialist line excludes economism"
    );
    assert_eq!(
        agitation::refusal(&config, &economist, declare(BINDING_MEETINGS)),
        None,
        "another trunk stays open"
    );
}

/// Serve the people's money price, in micros: 200 dollars.
const SERVE_THE_PEOPLE_PRICE: i128 = 200_000_000;

/// Resolve the next period with the declaration of `slug` accepted, the organizer's household giving
/// `hours` and the organization's account able to pay `funds_micros`.
fn declare_paying(
    config: &OrganizerConfig,
    state: &OrganizerState,
    slug: &str,
    hours: u64,
    funds_micros: i128,
) -> ResolvedOrganizerPeriod {
    let accepted = babylon_practice_contract::admit_organizer(
        config,
        state,
        &support::command(config, state, declare(slug)),
    )
    .expect("the declaration is admitted");
    let mut time = aid::time(config, 201, hours);
    time.period = state.period + 1;
    babylon_practice_contract::resolve_organizer_period_with_time(
        config,
        state,
        &support::facts(state.period + 1, 160),
        Some(&accepted),
        &time,
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros,
        },
    )
    .expect("the period resolves")
}

/// The mass line held: social investigation and from the masses, the two nodes serve the people
/// requires.
fn mass_line(config: &OrganizerConfig) -> OrganizerState {
    declared(
        config,
        &[SOCIAL_INVESTIGATION, FROM_THE_MASSES_TO_THE_MASSES],
    )
}

#[test]
fn a_node_that_costs_money_is_admitted_only_where_the_organization_has_an_account() {
    let config = declaring();
    let state = mass_line(&config);
    assert_eq!(
        agitation::refusal(&config, &state, declare(SERVE_THE_PEOPLE)),
        None,
        "the account is judged when the period resolves, not at admission"
    );
    // The household-bound campaign with no collection mandate: its organization keeps no account.
    let mut without = support::captured_household_config();
    without.doctrine = Some(OrganizerDoctrineTerms {
        lines: DoctrineLines::Whole,
    });
    babylon_practice_contract::validate_organizer_config(&without)
        .expect("the doctrine terms are valid without an account");
    assert_eq!(without.collection, None);
    let mut state = agitation::at_period(&without, state.period);
    state.doctrine = mass_line(&config).doctrine;
    assert_eq!(
        agitation::refusal(&without, &state, declare(SERVE_THE_PEOPLE)),
        Some(OrganizerRefusal::DoctrineFundsShort),
        "no account of its own can pay the price"
    );
    let notice = OrganizerDoctrineNotice {
        held: book(&state).adoptions().to_vec(),
        upkeep_hours: 2,
        hours_available: BODY_HOURS,
        organization_account_id: None,
        studying: vec![],
        lines: DoctrineLines::Whole,
    };
    assert_eq!(
        notice.declaration_refusal(id(SERVE_THE_PEOPLE).identity(TreeKind::Doctrine)),
        Some(OrganizerRefusal::DoctrineFundsShort)
    );
}

#[test]
fn a_node_the_account_can_pay_is_declared_and_owes_its_exact_price() {
    let config = declaring();
    let state = mass_line(&config);
    let resolved = declare_paying(
        &config,
        &state,
        SERVE_THE_PEOPLE,
        BODY_HOURS,
        SERVE_THE_PEOPLE_PRICE,
    );
    let receipt = &resolved.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::DoctrineDeclared);
    assert_eq!(receipt.hours_spent, 8, "serve the people costs 8 hours");
    assert_eq!(
        resolved.journal.doctrine_payment,
        Some(OrganizerDoctrinePayment {
            receipt_id: receipt.receipt_id,
            payer_account_id: account(&config),
            node: id(SERVE_THE_PEOPLE),
            amount_micros: SERVE_THE_PEOPLE_PRICE,
        }),
        "the organization owes the whole price, from its own account, for this declaration"
    );
    assert_eq!(
        held(&resolved.state).last(),
        Some(&(SERVE_THE_PEOPLE, state.period + 1))
    );
    babylon_practice_contract::validate_organizer_period_entries(&config, &resolved.journal)
        .expect("the period's evidence is valid");
    let act = |entries| {
        babylon_practice_contract::organizer_receipt_events(
            receipt,
            entries,
            &OrganizerActParties::of(&config),
            [7; 32],
            0,
        )
        .expect("the receipt's events")
        .act
        .cost
    };
    let paid = act(Some(&resolved.journal));
    assert_eq!(
        (paid.hours, paid.money_micros),
        (8, SERVE_THE_PEOPLE_PRICE),
        "the adoption act shows the price the declaration paid"
    );
    let mut other = resolved.journal.clone();
    other
        .doctrine_payment
        .as_mut()
        .expect("the payment")
        .receipt_id = [1; 32];
    assert_eq!(
        act(Some(&other)).money_micros,
        0,
        "a payment that names another receipt is not this act's cost"
    );

    // A node that costs no money owes none.
    let free = declare_paying(&config, &state, BINDING_MEETINGS, BODY_HOURS, 0);
    assert_eq!(
        free.journal.receipts[0].outcome,
        OrganizerOutcome::DoctrineDeclared
    );
    assert_eq!(free.journal.doctrine_payment, None);
}

#[test]
fn a_node_the_account_is_one_micro_short_of_is_not_declared_and_spends_nothing() {
    let config = declaring();
    let state = mass_line(&config);
    let resolved = declare_paying(
        &config,
        &state,
        SERVE_THE_PEOPLE,
        BODY_HOURS,
        SERVE_THE_PEOPLE_PRICE - 1,
    );
    let receipt = &resolved.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::DoctrineFundsShort);
    assert_eq!(receipt.hours_spent, 0);
    assert_eq!(receipt.time_use.len(), 0);
    assert_eq!(resolved.journal.doctrine_payment, None);
    assert_eq!(held(&resolved.state), held(&state), "nothing was declared");
    babylon_practice_contract::validate_organizer_period_entries(&config, &resolved.journal)
        .expect("the period's evidence is valid");
    let events = babylon_practice_contract::organizer_receipt_events(
        receipt,
        None,
        &OrganizerActParties::of(&config),
        [7; 32],
        0,
    )
    .expect("the receipt's events");
    assert_eq!(
        events.outcome.expect("an outcome").writes,
        vec!["organizer/DoctrineFundsShort".to_owned()]
    );
}

#[test]
fn a_money_node_the_hours_cannot_complete_is_studied_and_owes_nothing_yet() {
    let config = declaring();
    let state = mass_line(&config);
    // Two hours of upkeep leave five of seven, short of the eight the node costs: five are studied.
    let resolved = declare_paying(&config, &state, SERVE_THE_PEOPLE, 7, SERVE_THE_PEOPLE_PRICE);
    let receipt = &resolved.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::DoctrineStudied);
    assert_eq!(receipt.hours_spent, 5);
    assert_eq!(
        resolved.journal.doctrine_payment, None,
        "the price is owed only in the period the hours complete the node"
    );
    assert_eq!(held(&resolved.state), held(&state));
    assert_eq!(studying(&resolved.state), vec![(SERVE_THE_PEOPLE, 5)]);
}

#[test]
fn a_payment_that_does_not_match_its_declaration_is_not_evidence() {
    let config = declaring();
    let state = mass_line(&config);
    let resolved = declare_paying(
        &config,
        &state,
        SERVE_THE_PEOPLE,
        BODY_HOURS,
        SERVE_THE_PEOPLE_PRICE,
    );
    let payment = resolved
        .journal
        .doctrine_payment
        .clone()
        .expect("the declaration owes money");
    let cases: [&dyn Fn(&mut OrganizerDoctrinePayment); 4] = [
        &|row| row.amount_micros -= 1,
        &|row| row.payer_account_id = [1; 32],
        &|row| row.node = id(CLOSED_CELLS),
        &|row| row.receipt_id = [1; 32],
    ];
    for change in cases {
        let mut entries = resolved.journal.clone();
        let mut row = payment.clone();
        change(&mut row);
        entries.doctrine_payment = Some(row);
        assert_eq!(
            babylon_practice_contract::validate_organizer_period_entries(&config, &entries),
            Err(OrganizerError::InvalidState)
        );
    }
    let mut missing = resolved.journal.clone();
    missing.doctrine_payment = None;
    assert_eq!(
        babylon_practice_contract::validate_organizer_period_entries(&config, &missing),
        Err(OrganizerError::InvalidState),
        "a money declaration with no payment would leave the price unspent"
    );
}

#[test]
fn a_declaration_is_refused_only_when_upkeep_leaves_the_body_no_hour() {
    let config = declaring();
    let state = declared(&config, &[BINDING_MEETINGS]);
    let mut short = config.clone();
    short.participants[0].available_hours = 8;
    short.participants[0].commitments[0].hours = 8;
    let choice = declare(CRITICISM_AND_SELF_CRITICISM);
    let preview = babylon_practice_contract::preview_organizer(
        &short,
        &state,
        &support::command(&short, &state, choice),
    )
    .expect("the declaration previews");
    assert_eq!(
        (
            preview.refusal,
            preview.required_hours,
            preview.available_hours
        ),
        (None, 7, 7),
        "8 hours of cost and 1 of upkeep: the period studies the 7 the body keeps"
    );
    let mut spent = config.clone();
    spent.participants[0].available_hours = 1;
    spent.participants[0].commitments[0].hours = 1;
    assert_eq!(
        agitation::refusal(&spent, &state, choice),
        Some(OrganizerRefusal::InsufficientCommittedTime),
        "the upkeep takes the body's only hour"
    );
}

#[test]
fn a_declaration_the_household_has_no_hour_for_at_resolution_spends_nothing() {
    let config = declaring();
    let resolved = agitation::resolve(
        &config,
        &opening_at(&config),
        Some(declare(SOCIAL_INVESTIGATION)),
        0,
    );
    let receipt = &resolved.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::InsufficientTime);
    assert_eq!(receipt.hours_spent, 0);
    assert_eq!(receipt.time_use.len(), 0);
    assert_eq!(book(&resolved.state).adoptions().len(), 0);
    assert_eq!(book(&resolved.state).study().len(), 0);
    assert_eq!(resolved.journal.doctrine_study, None);

    // Three hours of the four the node costs are studied.
    let short = agitation::resolve(
        &config,
        &opening_at(&config),
        Some(declare(SOCIAL_INVESTIGATION)),
        3,
    );
    assert_eq!(
        short.journal.receipts[0].outcome,
        OrganizerOutcome::DoctrineStudied
    );
    assert_eq!(studying(&short.state), vec![(SOCIAL_INVESTIGATION, 3)]);
}

fn routine(
    config: &OrganizerConfig,
    state: &OrganizerState,
    hours: u64,
) -> ResolvedOrganizerPeriod {
    let paused = babylon_practice_contract::admit_organizer(
        config,
        state,
        &support::command(config, state, OrganizerChoice::PauseStanding),
    )
    .expect("a pause is admitted");
    let mut time = aid::time(config, 201, hours);
    time.period = state.period + 1;
    babylon_practice_contract::resolve_organizer_period_with_time(
        config,
        state,
        &support::facts(state.period + 1, 160),
        Some(&paused),
        &time,
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the period resolves")
}

#[test]
fn upkeep_is_paid_each_period_from_the_bodys_hours_before_the_periods_act() {
    let config = declaring();
    let state = declared(&config, &[BINDING_MEETINGS, CRITICISM_AND_SELF_CRITICISM]);
    let resolved = routine(&config, &state, BODY_HOURS);
    let upkeep = resolved.journal.doctrine.as_ref().expect("upkeep fell due");
    assert_eq!(upkeep.upkeep_hours, 2);
    assert_eq!(upkeep.lapsed.len(), 0);
    assert_eq!(
        upkeep.time_use,
        vec![OrganizerTimeUse {
            contributor_id: 201,
            actor_id: 101,
            hours: 2,
        }]
    );
    assert_eq!(
        held(&resolved.state),
        vec![(BINDING_MEETINGS, 4), (CRITICISM_AND_SELF_CRITICISM, 5)]
    );
    babylon_practice_contract::validate_organizer_period_entries(&config, &resolved.journal)
        .expect("the period's evidence is valid");
    let witness = resolved
        .state
        .last_period_time_witness
        .as_ref()
        .expect("a household-bound period keeps a witness");
    assert_eq!(
        witness.contribution_use_ids,
        vec![babylon_practice_contract::household_contribution_use_id(
            &upkeep.receipt_id,
            101,
            201
        )],
        "the upkeep hours are charged to the household once"
    );

    // The declaration of the same period pays after the upkeep: 16 hours, 2 of upkeep, 12 of cost.
    let mut tight = aid::time(&config, 201, 13);
    tight.period = state.period + 1;
    let accepted = babylon_practice_contract::admit_organizer(
        &config,
        &state,
        &support::command(&config, &state, declare(SOCIAL_INVESTIGATION)),
    )
    .expect("the declaration is admitted");
    let after = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &state,
        &support::facts(state.period + 1, 160),
        Some(&accepted),
        &tight,
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the period resolves");
    assert_eq!(
        after.journal.receipts[0].outcome,
        OrganizerOutcome::DoctrineDeclared,
        "13 hours pay 2 of upkeep and 4 of cost"
    );
    let mut short = tight.clone();
    for capacity in &mut short.capacities {
        if capacity.available == 13 {
            capacity.available = 5;
        }
    }
    let unpaid = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &state,
        &support::facts(state.period + 1, 160),
        Some(&accepted),
        &short,
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the period resolves");
    assert_eq!(
        (
            unpaid.journal.receipts[0].outcome,
            unpaid.journal.receipts[0].hours_spent
        ),
        (OrganizerOutcome::DoctrineStudied, 3),
        "5 hours pay 2 of upkeep and leave 3 to study, short of the 4 the declaration costs"
    );
    assert_eq!(
        unpaid.journal.doctrine.as_ref().map(|row| row.upkeep_hours),
        Some(2)
    );
}

#[test]
fn an_unpaid_node_lapses_and_takes_every_node_that_needs_it() {
    let config = declaring();
    let state = declared(
        &config,
        &[
            BINDING_MEETINGS,
            CRITICISM_AND_SELF_CRITICISM,
            WORKPLACE_COMMITTEES,
        ],
    );
    // No hour: everything lapses, in settlement order (depth, then slug).
    let none = routine(&config, &state, 0);
    let upkeep = none.journal.doctrine.as_ref().expect("upkeep fell due");
    assert_eq!(upkeep.upkeep_hours, 0);
    assert_eq!(upkeep.time_use.len(), 0);
    assert_eq!(
        upkeep.lapsed,
        vec![
            id(BINDING_MEETINGS),
            id(WORKPLACE_COMMITTEES),
            id(CRITICISM_AND_SELF_CRITICISM)
        ]
    );
    assert_eq!(book(&none.state).adoptions().len(), 0);

    // Two hours pay the two roots; the third node cannot be paid and lapses alone.
    let two = routine(&config, &state, 2);
    let upkeep = two.journal.doctrine.as_ref().expect("upkeep fell due");
    assert_eq!(upkeep.upkeep_hours, 2);
    assert_eq!(upkeep.lapsed, vec![id(CRITICISM_AND_SELF_CRITICISM)]);
    assert_eq!(
        held(&two.state),
        vec![(BINDING_MEETINGS, 4), (WORKPLACE_COMMITTEES, 6)]
    );
}

#[test]
fn a_lapsed_requirement_stops_the_declaration_that_rested_on_it() {
    let config = declaring();
    let state = declared(&config, &[BINDING_MEETINGS]);
    let accepted = babylon_practice_contract::admit_organizer(
        &config,
        &state,
        &support::command(&config, &state, declare(CRITICISM_AND_SELF_CRITICISM)),
    )
    .expect("the declaration is admitted while the root stands");
    let mut time = aid::time(&config, 201, 0);
    time.period = state.period + 1;
    let resolved = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &state,
        &support::facts(state.period + 1, 160),
        Some(&accepted),
        &time,
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the period resolves");
    assert_eq!(
        resolved.journal.receipts[0].outcome,
        OrganizerOutcome::DoctrineNotDeclared
    );
    assert_eq!(resolved.journal.receipts[0].hours_spent, 0);
    assert_eq!(book(&resolved.state).adoptions().len(), 0);
}

#[test]
fn the_declared_line_opens_agitation_and_the_strike() {
    let config = declaring();
    let empty = opening_at(&config);
    let agitate = OrganizerChoice::Agitate {
        site: agitation::HEXAGON,
    };
    let call = OrganizerChoice::CallStrike {
        asked_steps: 1,
        workplace: None,
    };
    assert_eq!(
        agitation::refusal(&config, &empty, agitate),
        Some(OrganizerRefusal::DoctrineLineMissing),
        "no node opens agitation yet"
    );
    assert_eq!(
        agitation::refusal(&config, &empty, call),
        Some(OrganizerRefusal::DoctrineLineMissing),
        "no node opens the strike yet"
    );
    for base in [
        OrganizerChoice::Hold,
        OrganizerChoice::Reinforce,
        OrganizerChoice::PauseStanding,
        OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
    ] {
        assert_ne!(
            agitation::refusal(&config, &empty, base),
            Some(OrganizerRefusal::DoctrineLineMissing),
            "{base:?} is the base loop every organization has"
        );
    }
    let mass_line = declared(
        &config,
        &[SOCIAL_INVESTIGATION, FROM_THE_MASSES_TO_THE_MASSES],
    );
    assert_eq!(agitation::refusal(&config, &mass_line, agitate), None);
    assert_eq!(
        agitation::refusal(&config, &mass_line, call),
        Some(OrganizerRefusal::DoctrineLineMissing),
        "the mass line opens agitation, not the strike"
    );
    for root in [WORKPLACE_COMMITTEES, LABOUR_ARISTOCRACY_THESIS] {
        let line = declared(&config, &[root]);
        assert_ne!(
            agitation::refusal(&config, &line, call),
            Some(OrganizerRefusal::DoctrineLineMissing),
            "{root} opens the strike"
        );
    }
    // A campaign that does not play the doctrine tree is not gated.
    let without = agitation::agitating();
    assert_eq!(
        agitation::refusal(&without, &agitation::at_period(&without, 3), agitate),
        None
    );
    let catalog = babylon_practice_contract::doctrine_tree_catalog();
    assert!(babylon_practice_contract::doctrine_opens(
        &catalog,
        &babylon_practice_contract::TreeHolding::new(),
        PracticeId::Organize,
        PracticeTargetTag::Organization
    ));
    assert!(!babylon_practice_contract::doctrine_opens(
        &catalog,
        &babylon_practice_contract::TreeHolding::new(),
        PracticeId::Strike,
        PracticeTargetTag::LaborProcess
    ));
}

/// The Director's ruling of 2026-12-17 on trade-union strikes: a strike's line is the root that
/// opened it, stamped on the call as it is put (workplace committees, the trade-union line; the
/// labour aristocracy thesis, the anti-imperialist line). Mass-line nodes held beside a root do
/// not change it, and a campaign that does not play the tree calls under no line.
#[test]
fn a_call_is_stamped_with_the_line_that_opened_the_strike() {
    // The strike campaign without agitation, so a call needs no readiness.
    let mut config = aid::captured_collection();
    config.strike = Some(OrganizerStrikeTerms {
        site_id: [21; 32],
        unit_id: [22; 32],
    });
    config.doctrine = Some(OrganizerDoctrineTerms {
        lines: DoctrineLines::Whole,
    });
    babylon_practice_contract::validate_organizer_config(&config)
        .expect("the doctrine terms are valid");
    let call = OrganizerChoice::CallStrike {
        asked_steps: 1,
        workplace: None,
    };
    for (roots, line) in [
        (&[WORKPLACE_COMMITTEES][..], StrikeLine::TradeUnion),
        (
            &[LABOUR_ARISTOCRACY_THESIS][..],
            StrikeLine::AntiImperialist,
        ),
        (
            &[
                SOCIAL_INVESTIGATION,
                FROM_THE_MASSES_TO_THE_MASSES,
                LABOUR_ARISTOCRACY_THESIS,
            ][..],
            StrikeLine::AntiImperialist,
        ),
    ] {
        let state = declared(&config, roots);
        assert_eq!(book(&state).strike_line(), Some(line), "{roots:?}");
        let resolved = agitation::resolve(&config, &state, Some(call), BODY_HOURS);
        assert_eq!(
            resolved.journal.receipts[0].outcome,
            OrganizerOutcome::StrikeCalled,
            "{roots:?} opens the strike"
        );
        let stamped = resolved.state.strike_call.expect("the call stands");
        assert_eq!(stamped.line, Some(line), "{roots:?}");
    }
    let mass_line = declared(
        &config,
        &[SOCIAL_INVESTIGATION, FROM_THE_MASSES_TO_THE_MASSES],
    );
    assert_eq!(
        book(&mass_line).strike_line(),
        None,
        "the mass line opens no strike"
    );
    // A campaign that does not play the tree is not gated, and its call carries no line.
    let mut without = config.clone();
    without.doctrine = None;
    let state = agitation::at_period(&without, 3);
    assert_eq!(state.doctrine, None);
    let resolved = agitation::resolve(&without, &state, Some(call), BODY_HOURS);
    let stamped = resolved.state.strike_call.expect("the call stands");
    assert_eq!(stamped.line, None);
}

#[test]
fn a_declaration_is_written_as_the_adoption_act_of_its_node() {
    let config = declaring();
    let resolved = agitation::resolve(
        &config,
        &opening_at(&config),
        Some(declare(WORKPLACE_COMMITTEES)),
        BODY_HOURS,
    );
    let receipt = &resolved.journal.receipts[0];
    let events = babylon_practice_contract::organizer_receipt_events(
        receipt,
        None,
        &OrganizerActParties::of(&config),
        [7; 32],
        0,
    )
    .expect("the receipt's events");
    let catalog = babylon_practice_contract::doctrine_tree_catalog();
    let node = catalog.get(&id(WORKPLACE_COMMITTEES)).expect("a node");
    let adoption = babylon_practice_contract::adoption_event(
        node,
        EventActor::Organization(101),
        Some(DOCTRINE_ADOPTION_CELL),
        4,
        0,
        vec![EventCause::Decision([7; 32])],
        EventCost {
            hours: 4,
            money_micros: 0,
        },
    )
    .expect("the adoption act");
    assert_eq!(events.act, adoption);
    assert_eq!(
        events.outcome.expect("an outcome").writes,
        vec!["organizer/DoctrineDeclared".to_owned()]
    );
}

#[test]
fn a_book_out_of_adoption_order_or_ahead_of_its_period_is_not_a_state() {
    let config = declaring();
    let state = declared(&config, &[BINDING_MEETINGS, CRITICISM_AND_SELF_CRITICISM]);
    let rewrite = |change: &dyn Fn(&mut Value)| {
        let mut wire = serde_json::to_value(&state).expect("the state serializes");
        change(&mut wire["doctrine"]["adoptions"]);
        serde_json::from_value::<OrganizerState>(wire).expect("the shape decodes")
    };
    let cases: [&dyn Fn(&mut Value); 5] = [
        &|rows| rows.as_array_mut().expect("rows").reverse(),
        &|rows| {
            rows.as_array_mut().expect("rows").remove(0);
        },
        &|rows| rows[1]["adopted_period"] = serde_json::json!(99),
        &|rows| rows[1]["node"] = serde_json::json!("no-such-node"),
        &|rows| rows[1]["node"] = serde_json::json!(CLOSED_CELLS),
    ];
    for change in cases {
        assert_eq!(
            babylon_practice_contract::validate_organizer_state(&rewrite(change)),
            Err(OrganizerError::InvalidState)
        );
    }
    babylon_practice_contract::validate_organizer_state(&state).expect("the book is canonical");
}

#[test]
fn the_notice_refuses_a_declaration_as_admission_does() {
    let config = declaring();
    let mut state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    let mut journal = OrganizerPeriodJournal::empty();
    for slug in [WORKPLACE_COMMITTEES, SOCIAL_INVESTIGATION] {
        let resolved = agitation::resolve(&config, &state, Some(declare(slug)), BODY_HOURS);
        journal.append(resolved.journal).expect("the period joins");
        state = resolved.state;
    }
    let notice = view_notice(&config, &state, &journal).expect("the campaign plays the tree");
    for node in babylon_practice_contract::doctrine_tree_catalog().nodes() {
        let choice = OrganizerChoice::DeclareDoctrine {
            node: node.identity(),
        };
        assert_eq!(
            notice.declaration_refusal(node.identity()),
            agitation::refusal(&config, &state, choice),
            "{} reads the same on the view and at admission",
            node.id
        );
    }
    assert_eq!(
        notice.declaration_refusal([9; 32]),
        Some(OrganizerRefusal::InvalidCommand)
    );
    assert!(notice.opens(PracticeId::Strike, PracticeTargetTag::LaborProcess));
    assert!(!notice.opens(PracticeId::Agitate, PracticeTargetTag::SocialClass));
}

/// The hearing's campaign playing the tree, its organizer body shaped as the national campaign's: a
/// short promise to the organization's practice (`PROMISED`) beside the body's longer standing hours.
pub(super) fn hearing_and_doctrine() -> OrganizerConfig {
    const PROMISED: u64 = 2;
    let mut config = super::hearing::config(
        OrganizerHearingMandate::SpeakOnly,
        OrganizerHearingMandate::Settle(OrganizerHearingOffer::JointMinutes),
    );
    config.doctrine = Some(OrganizerDoctrineTerms {
        lines: DoctrineLines::Whole,
    });
    let body = config
        .participants
        .iter_mut()
        .find(|row| row.contributor_id == 201)
        .expect("the organizer body");
    body.commitments[0].hours = PROMISED;
    assert_eq!(body.available_hours, BODY_HOURS);
    babylon_practice_contract::validate_organizer_config(&config)
        .expect("the hearing's campaign plays the tree");
    config
}

#[test]
fn a_declaration_in_the_hearings_period_draws_on_the_body_and_leaves_the_hearing_its_seats() {
    let config = hearing_and_doctrine();
    let hearing_period = config.hearing.as_ref().expect("the hearing").period;
    let opening =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    assert_eq!(
        opening.period + 1,
        hearing_period,
        "the act resolves in the hearing's period"
    );
    let choice = declare(SOCIAL_INVESTIGATION);
    assert_eq!(
        agitation::refusal(&config, &opening, choice),
        None,
        "the preview is clean: 4 hours of the body's 16"
    );
    let commitment = babylon_practice_contract::admit_organizer(
        &config,
        &opening,
        &support::command(&config, &opening, choice),
    )
    .expect("the declaration is admitted");
    // The claimants' delegate household has its 2 hours; every other household its standing hours.
    let resolved = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &opening,
        &support::facts(hearing_period, 160),
        Some(&commitment),
        &aid::time(&config, 206, 2),
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("a declaration admitted in the hearing's period resolves");
    let receipt = &resolved.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::DoctrineDeclared);
    assert_eq!(
        receipt.time_use,
        vec![OrganizerTimeUse {
            contributor_id: 201,
            actor_id: 101,
            hours: 4,
        }],
        "the body's standing hours pay, beyond its 2 promised hours"
    );
    assert_eq!(held(&resolved.state), vec![(SOCIAL_INVESTIGATION, 1)]);
    let hearing = resolved.journal.hearing.as_ref().expect("the hearing met");
    assert_eq!(
        hearing.claimant.response,
        babylon_practice_contract::OrganizerHearingResponse::Attended
    );
    assert_eq!(
        hearing.time_use,
        vec![OrganizerTimeUse {
            contributor_id: 206,
            actor_id: 107,
            hours: 2,
        }],
        "the claimants' delegate attends on their own household's hours"
    );
    babylon_practice_contract::validate_organizer_period_entries(&config, &resolved.journal)
        .expect("the period's evidence is valid");
}
