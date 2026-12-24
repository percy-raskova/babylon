//! Study of a doctrine node over several periods (the Director's ruling of 2026-12-12): a declaration
//! builds up hours across periods until the node is paid, so deep nodes cost periods of other work.

use super::{aid, doctrine, support};
use babylon_practice_contract::{
    DoctrineStudy, OrganizerActParties, OrganizerChoice, OrganizerConfig, OrganizerDoctrinePayment,
    OrganizerDoctrineStudy, OrganizerError, OrganizerOutcome, OrganizerPeriodJournal,
    OrganizerPeriodJournalEntries, OrganizerRefusal, OrganizerState, OrganizerTimeUse, TreeKind,
    BINDING_MEETINGS, CLOSED_CELLS, CRITICISM_AND_SELF_CRITICISM, FROM_THE_MASSES_TO_THE_MASSES,
    SOCIAL_INVESTIGATION,
};
use serde_json::Value;

/// The organizer body's standing hours a period, as the national campaign's `contributor_hours_cap`.
const STANDING_HOURS: u64 = 8;

/// The body's household hours a period: more than the body's standing hours, so the standing hours
/// bind.
pub(super) const HOUSEHOLD_HOURS: u64 = 40;

/// Closed cells' money price, in micros: 100 dollars.
const CLOSED_CELLS_PRICE: i128 = 100_000_000;

/// A campaign played period by period from its opening, keeping the whole journal.
pub(super) struct Campaign {
    pub(super) config: OrganizerConfig,
    pub(super) state: OrganizerState,
    pub(super) journal: OrganizerPeriodJournal,
}

impl Campaign {
    /// The doctrine campaign with the organizer body shaped as the national campaign's.
    pub(super) fn open() -> Self {
        let mut config = doctrine::declaring();
        config.participants[0].available_hours = STANDING_HOURS;
        config.participants[0].commitments[0].hours = STANDING_HOURS;
        // The national campaign's contact and inquiry take 2 hours of the body's promise.
        config.contact_hours = 2;
        config.inquiry_hours = 2;
        babylon_practice_contract::validate_organizer_config(&config)
            .expect("the national-shaped body is valid");
        let state = babylon_practice_contract::initial_organizer_state(&config)
            .expect("the campaign opens");
        Self {
            config,
            state,
            journal: OrganizerPeriodJournal::empty(),
        }
    }

    /// Resolve the next period with `choice`, the body's household giving `household` hours and the
    /// organization's account able to pay `funds_micros`; check the evidence and keep it.
    pub(super) fn play_with(
        &mut self,
        choice: Option<OrganizerChoice>,
        household: u64,
        funds_micros: i128,
    ) -> OrganizerPeriodJournalEntries {
        let accepted = choice.map(|choice| {
            babylon_practice_contract::admit_organizer(
                &self.config,
                &self.state,
                &support::command(&self.config, &self.state, choice),
            )
            .expect("the choice is admitted")
        });
        let mut time = aid::time(&self.config, 201, household);
        time.period = self.state.period + 1;
        let resolved = babylon_practice_contract::resolve_organizer_period_with_time(
            &self.config,
            &self.state,
            &support::facts(self.state.period + 1, 160),
            accepted.as_ref(),
            &time,
            babylon_practice_contract::OrganizerMaterialSupport {
                aid: &[],
                collection: None,
                funds_micros,
            },
        )
        .expect("the period resolves");
        babylon_practice_contract::validate_organizer_period_entries(
            &self.config,
            &resolved.journal,
        )
        .expect("the period's evidence is valid");
        self.journal
            .append(resolved.journal.clone())
            .expect("the period joins the journal");
        self.state = resolved.state;
        babylon_practice_contract::validate_organizer_journal(
            &self.config,
            &self.state,
            &self.journal,
        )
        .expect("the journal is the state's evidence");
        resolved.journal
    }

    pub(super) fn play(&mut self, choice: OrganizerChoice) -> OrganizerPeriodJournalEntries {
        self.play_with(Some(choice), HOUSEHOLD_HOURS, 0)
    }

    pub(super) fn refusal(&self, choice: OrganizerChoice) -> Option<OrganizerRefusal> {
        babylon_practice_contract::preview_organizer(
            &self.config,
            &self.state,
            &support::command(&self.config, &self.state, choice),
        )
        .expect("the choice previews")
        .refusal
    }
}

/// The period's one receipt: its outcome and the hours it paid.
pub(super) fn paid(entries: &OrganizerPeriodJournalEntries) -> (OrganizerOutcome, u64) {
    let receipt = &entries.receipts[0];
    (receipt.outcome, receipt.hours_spent)
}

/// The act's cost and the outcome's writes of the period's receipt, as the event store files them.
fn act(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
) -> ((u64, i128), Vec<String>) {
    let events = babylon_practice_contract::organizer_receipt_events(
        &entries.receipts[0],
        Some(entries),
        &OrganizerActParties::of(config),
        [7; 32],
        0,
    )
    .expect("the receipt's events");
    (
        (events.act.cost.hours, events.act.cost.money_micros),
        events.outcome.expect("an outcome").writes,
    )
}

/// Binding meetings held, then criticism and self-criticism studied over two periods: 7 of 8 hours
/// after the root's upkeep, then the last hour.
fn criticism_held() -> Campaign {
    let mut campaign = Campaign::open();
    let root = campaign.play(doctrine::declare(BINDING_MEETINGS));
    assert_eq!(paid(&root), (OrganizerOutcome::DoctrineDeclared, 4));
    assert_eq!(
        root.doctrine_study, None,
        "a node paid in one period is not studied"
    );
    campaign.play(doctrine::declare(CRITICISM_AND_SELF_CRITICISM));
    campaign.play(doctrine::declare(CRITICISM_AND_SELF_CRITICISM));
    campaign
}

#[test]
fn a_node_the_period_cannot_pay_is_studied_and_adopted_when_its_hours_are_paid() {
    let mut campaign = Campaign::open();
    campaign.play(doctrine::declare(BINDING_MEETINGS));
    let preview = babylon_practice_contract::preview_organizer(
        &campaign.config,
        &campaign.state,
        &support::command(
            &campaign.config,
            &campaign.state,
            doctrine::declare(CRITICISM_AND_SELF_CRITICISM),
        ),
    )
    .expect("the declaration previews");
    assert_eq!(
        (preview.refusal, preview.required_hours),
        (None, 7),
        "the 8-hour node is admitted to study the 7 hours the root's upkeep leaves"
    );

    // The root's upkeep takes 1 of the body's 8 hours: 7 are studied.
    let first = campaign.play(doctrine::declare(CRITICISM_AND_SELF_CRITICISM));
    assert_eq!(paid(&first), (OrganizerOutcome::DoctrineStudied, 7));
    assert_eq!(
        first.receipts[0].time_use,
        vec![OrganizerTimeUse {
            contributor_id: 201,
            actor_id: 101,
            hours: 7,
        }],
        "the organizer's own body gives the study hours"
    );
    assert_eq!(
        first.doctrine_study,
        Some(OrganizerDoctrineStudy {
            receipt_id: first.receipts[0].receipt_id,
            node: doctrine::id(CRITICISM_AND_SELF_CRITICISM),
            hours_before: 0,
            hours_paid: 7,
        })
    );
    assert_eq!(doctrine::held(&campaign.state), vec![(BINDING_MEETINGS, 1)]);
    assert_eq!(
        doctrine::studying(&campaign.state),
        vec![(CRITICISM_AND_SELF_CRITICISM, 7)]
    );
    assert_eq!(
        act(&campaign.config, &first),
        ((7, 0), vec!["organizer/DoctrineStudied".to_owned()]),
        "a study period is an act of the node costing the hours it paid"
    );

    // The last hour completes it: the node is adopted that period.
    let second = campaign.play(doctrine::declare(CRITICISM_AND_SELF_CRITICISM));
    assert_eq!(paid(&second), (OrganizerOutcome::DoctrineDeclared, 1));
    assert_eq!(
        second
            .doctrine_study
            .as_ref()
            .map(|row| (row.hours_before, row.hours_paid)),
        Some((7, 1))
    );
    assert_eq!(
        doctrine::held(&campaign.state),
        vec![(BINDING_MEETINGS, 1), (CRITICISM_AND_SELF_CRITICISM, 3)]
    );
    assert_eq!(doctrine::studying(&campaign.state), vec![]);
    assert_eq!(
        act(&campaign.config, &second),
        ((8, 0), vec!["organizer/DoctrineDeclared".to_owned()]),
        "the adoption act costs the node's whole price"
    );
}

#[test]
fn a_twelve_hour_node_with_six_hours_free_is_adopted_on_its_second_study_period() {
    let mut campaign = criticism_held();
    // Two roots' upkeep leaves 6 of the body's 8 hours; closed cells costs 12 and 100 dollars.
    let first = campaign.play_with(
        Some(doctrine::declare(CLOSED_CELLS)),
        HOUSEHOLD_HOURS,
        CLOSED_CELLS_PRICE,
    );
    assert_eq!(
        first.doctrine.as_ref().map(|row| row.upkeep_hours),
        Some(2),
        "upkeep is paid first"
    );
    assert_eq!(paid(&first), (OrganizerOutcome::DoctrineStudied, 6));
    assert_eq!(
        first.doctrine_payment, None,
        "no money moves while the node is studied"
    );
    assert_eq!(act(&campaign.config, &first).0, (6, 0));
    assert_eq!(doctrine::studying(&campaign.state), vec![(CLOSED_CELLS, 6)]);

    let second = campaign.play_with(
        Some(doctrine::declare(CLOSED_CELLS)),
        HOUSEHOLD_HOURS,
        CLOSED_CELLS_PRICE,
    );
    assert_eq!(paid(&second), (OrganizerOutcome::DoctrineDeclared, 6));
    assert_eq!(
        second.doctrine_payment,
        Some(OrganizerDoctrinePayment {
            receipt_id: second.receipts[0].receipt_id,
            payer_account_id: doctrine::account(&campaign.config),
            node: doctrine::id(CLOSED_CELLS),
            amount_micros: CLOSED_CELLS_PRICE,
        }),
        "the whole price is owed in the period the hours complete the node"
    );
    assert_eq!(
        doctrine::held(&campaign.state).last(),
        Some(&(CLOSED_CELLS, campaign.state.period))
    );
    assert_eq!(doctrine::studying(&campaign.state), vec![]);
    assert_eq!(
        act(&campaign.config, &second).0,
        (12, CLOSED_CELLS_PRICE),
        "the adoption act carries the node's whole hours and money"
    );
}

#[test]
fn upkeep_takes_its_hours_before_the_study_and_a_short_household_studies_less() {
    let mut campaign = criticism_held();
    // The household has 5 hours: 2 go to upkeep, 3 to the study.
    let short = campaign.play_with(Some(doctrine::declare(CLOSED_CELLS)), 5, 0);
    assert_eq!(paid(&short), (OrganizerOutcome::DoctrineStudied, 3));
    assert_eq!(doctrine::studying(&campaign.state), vec![(CLOSED_CELLS, 3)]);
    // The household has 2 hours: upkeep takes both, and the declaration spends nothing.
    let none = campaign.play_with(Some(doctrine::declare(CLOSED_CELLS)), 2, 0);
    assert_eq!(paid(&none), (OrganizerOutcome::InsufficientTime, 0));
    assert_eq!(none.doctrine_study, None);
    assert_eq!(doctrine::studying(&campaign.state), vec![(CLOSED_CELLS, 3)]);
}

#[test]
fn study_hours_stay_with_their_node_through_other_acts_and_other_nodes() {
    let mut campaign = Campaign::open();
    campaign.play(doctrine::declare(BINDING_MEETINGS));
    campaign.play(doctrine::declare(CRITICISM_AND_SELF_CRITICISM));
    assert_eq!(
        doctrine::studying(&campaign.state),
        vec![(CRITICISM_AND_SELF_CRITICISM, 7)]
    );

    // A period of other work leaves the study where it was.
    let other = campaign.play(OrganizerChoice::Reinforce);
    assert_eq!(other.doctrine_study, None);
    assert_eq!(
        doctrine::studying(&campaign.state),
        vec![(CRITICISM_AND_SELF_CRITICISM, 7)]
    );

    // Another node declared in one period, then a third studied: each keeps its own hours.
    let root = campaign.play(doctrine::declare(SOCIAL_INVESTIGATION));
    assert_eq!(paid(&root), (OrganizerOutcome::DoctrineDeclared, 4));
    let masses = campaign.play(doctrine::declare(FROM_THE_MASSES_TO_THE_MASSES));
    assert_eq!(paid(&masses), (OrganizerOutcome::DoctrineStudied, 6));
    assert_eq!(
        doctrine::studying(&campaign.state),
        vec![
            (CRITICISM_AND_SELF_CRITICISM, 7),
            (FROM_THE_MASSES_TO_THE_MASSES, 6)
        ],
        "two nodes in study, in node order"
    );

    // Back to the first: it owes one hour, and is adopted with it.
    let back = campaign.play(doctrine::declare(CRITICISM_AND_SELF_CRITICISM));
    assert_eq!(paid(&back), (OrganizerOutcome::DoctrineDeclared, 1));
    assert_eq!(
        doctrine::studying(&campaign.state),
        vec![(FROM_THE_MASSES_TO_THE_MASSES, 6)]
    );
    let view = babylon_practice_contract::organizer_view(
        &campaign.config,
        &campaign.state,
        &campaign.journal,
        101,
    )
    .expect("the view projects")
    .doctrine
    .expect("the campaign plays the tree");
    assert_eq!(
        view.studying,
        vec![DoctrineStudy {
            node: doctrine::id(FROM_THE_MASSES_TO_THE_MASSES),
            hours_paid: 6,
        }]
    );
    let masses_identity = doctrine::id(FROM_THE_MASSES_TO_THE_MASSES).identity(TreeKind::Doctrine);
    assert_eq!(view.studied_hours(masses_identity), 6);
    assert_eq!(view.hours_owed(masses_identity), Some(2));
    assert_eq!(
        view.declaration_refusal(doctrine::id(CLOSED_CELLS).identity(TreeKind::Doctrine)),
        None,
        "a node that costs more than the period leaves is open to study"
    );
}

#[test]
fn an_account_short_at_completion_keeps_the_study_and_completes_when_the_money_is_there() {
    let mut campaign = criticism_held();
    campaign.play_with(
        Some(doctrine::declare(CLOSED_CELLS)),
        HOUSEHOLD_HOURS,
        CLOSED_CELLS_PRICE - 1,
    );
    assert_eq!(
        doctrine::studying(&campaign.state),
        vec![(CLOSED_CELLS, 6)],
        "a study period owes no money, so a short account does not stop it"
    );
    let short = campaign.play_with(
        Some(doctrine::declare(CLOSED_CELLS)),
        HOUSEHOLD_HOURS,
        CLOSED_CELLS_PRICE - 1,
    );
    assert_eq!(paid(&short), (OrganizerOutcome::DoctrineFundsShort, 0));
    assert_eq!(short.receipts[0].time_use, vec![]);
    assert_eq!(short.doctrine_payment, None);
    assert_eq!(short.doctrine_study, None);
    assert_eq!(
        doctrine::studying(&campaign.state),
        vec![(CLOSED_CELLS, 6)],
        "the hours paid stay"
    );
    assert!(!doctrine::held(&campaign.state)
        .iter()
        .any(|(node, _)| *node == CLOSED_CELLS));

    let paid_up = campaign.play_with(
        Some(doctrine::declare(CLOSED_CELLS)),
        HOUSEHOLD_HOURS,
        CLOSED_CELLS_PRICE,
    );
    assert_eq!(paid(&paid_up), (OrganizerOutcome::DoctrineDeclared, 6));
    assert_eq!(
        paid_up
            .doctrine_payment
            .as_ref()
            .map(|row| row.amount_micros),
        Some(CLOSED_CELLS_PRICE)
    );
    assert_eq!(doctrine::studying(&campaign.state), vec![]);
}

#[test]
fn a_node_whose_requirement_lapses_keeps_its_hours_frozen() {
    let mut campaign = Campaign::open();
    campaign.play(doctrine::declare(BINDING_MEETINGS));
    campaign.play(doctrine::declare(CRITICISM_AND_SELF_CRITICISM));
    // A period with no household hour: the root's upkeep goes unpaid and it lapses.
    let lapse = campaign.play_with(Some(OrganizerChoice::PauseStanding), 0, 0);
    assert_eq!(
        lapse.doctrine.as_ref().map(|row| row.lapsed.clone()),
        Some(vec![doctrine::id(BINDING_MEETINGS)])
    );
    assert_eq!(doctrine::held(&campaign.state), vec![]);
    assert_eq!(
        doctrine::studying(&campaign.state),
        vec![(CRITICISM_AND_SELF_CRITICISM, 7)],
        "the study is frozen, not lost"
    );
    assert_eq!(
        campaign.refusal(doctrine::declare(CRITICISM_AND_SELF_CRITICISM)),
        Some(OrganizerRefusal::DoctrineRequirementMissing)
    );
    campaign.play(doctrine::declare(BINDING_MEETINGS));
    let resumed = campaign.play(doctrine::declare(CRITICISM_AND_SELF_CRITICISM));
    assert_eq!(paid(&resumed), (OrganizerOutcome::DoctrineDeclared, 1));
}

/// Rewrite the state's study rows and decode the result.
fn rewritten(state: &OrganizerState, change: &dyn Fn(&mut Value)) -> OrganizerState {
    let mut wire = serde_json::to_value(state).expect("the state serializes");
    change(&mut wire["doctrine"]["study"]);
    serde_json::from_value(wire).expect("the shape decodes")
}

#[test]
fn a_tampered_study_is_not_evidence() {
    let mut campaign = criticism_held();
    let studied = campaign.play(doctrine::declare(CLOSED_CELLS));
    babylon_practice_contract::validate_organizer_state(&campaign.state)
        .expect("the study is canonical");

    // The book's rows: within the cost, of a node not held, one a node in node order.
    let rows: [&dyn Fn(&mut Value); 6] = [
        &|rows| rows[0]["hours_paid"] = serde_json::json!(12),
        &|rows| rows[0]["hours_paid"] = serde_json::json!(0),
        &|rows| rows[0]["node"] = serde_json::json!("no-such-node"),
        &|rows| rows[0]["node"] = serde_json::json!(BINDING_MEETINGS),
        &|rows| {
            rows.as_array_mut().expect("rows").insert(
                0,
                serde_json::json!({"node": SOCIAL_INVESTIGATION, "hours_paid": 1}),
            );
        },
        &|rows| {
            let row = rows[0].clone();
            rows.as_array_mut().expect("rows").push(row);
        },
    ];
    for change in rows {
        assert_eq!(
            babylon_practice_contract::validate_organizer_state(&rewritten(
                &campaign.state,
                change
            )),
            Err(OrganizerError::InvalidState)
        );
    }

    // The period's record: exactly the receipt's hours, short of the cost, naming its receipt.
    let record = studied.doctrine_study.clone().expect("a study record");
    let records: [&dyn Fn(&mut OrganizerDoctrineStudy); 5] = [
        &|row| row.hours_paid -= 1,
        &|row| row.hours_before = 6,
        &|row| row.node = doctrine::id(SOCIAL_INVESTIGATION),
        &|row| row.receipt_id = [1; 32],
        &|row| row.hours_paid = 0,
    ];
    for change in records {
        let mut entries = studied.clone();
        let mut row = record.clone();
        change(&mut row);
        entries.doctrine_study = Some(row);
        assert_eq!(
            babylon_practice_contract::validate_organizer_period_entries(
                &campaign.config,
                &entries
            ),
            Err(OrganizerError::InvalidState)
        );
    }
    let mut missing = studied.clone();
    missing.doctrine_study = None;
    assert_eq!(
        babylon_practice_contract::validate_organizer_period_entries(&campaign.config, &missing),
        Err(OrganizerError::InvalidState),
        "a study period with no record"
    );
    let mut padded = studied.clone();
    padded.receipts[0].hours_spent = 12;
    padded.receipts[0].time_use[0].hours = 12;
    padded.doctrine_study.as_mut().expect("a record").hours_paid = 12;
    assert_eq!(
        babylon_practice_contract::validate_organizer_period_entries(&campaign.config, &padded),
        Err(OrganizerError::InvalidState),
        "a study that pays the whole cost is an adoption"
    );

    // The book's hours must be what the journal's records leave.
    let drifted = rewritten(&campaign.state, &|rows| {
        rows[0]["hours_paid"] = serde_json::json!(5);
    });
    babylon_practice_contract::validate_organizer_state(&drifted).expect("a canonical shape");
    assert_eq!(
        babylon_practice_contract::validate_organizer_journal(
            &campaign.config,
            &drifted,
            &campaign.journal
        ),
        Err(OrganizerError::InvalidState)
    );
    let mut forgotten = campaign.state.clone();
    forgotten.doctrine = Some(
        doctrine::book(&rewritten(&campaign.state, &|rows| {
            rows.as_array_mut().expect("rows").clear();
        }))
        .clone(),
    );
    assert_eq!(
        babylon_practice_contract::validate_organizer_journal(
            &campaign.config,
            &forgotten,
            &campaign.journal
        ),
        Err(OrganizerError::InvalidState),
        "a book that forgets studied hours"
    );
}

#[test]
fn a_declaration_in_the_hearings_period_studies_from_the_body_and_leaves_the_hearing_its_seats() {
    let mut config = doctrine::hearing_and_doctrine();
    let body = config
        .participants
        .iter_mut()
        .find(|row| row.contributor_id == 201)
        .expect("the organizer body");
    body.available_hours = 3;
    babylon_practice_contract::validate_organizer_config(&config)
        .expect("a body of 3 standing hours is valid");
    let hearing_period = config.hearing.as_ref().expect("the hearing").period;
    let opening =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    let commitment = babylon_practice_contract::admit_organizer(
        &config,
        &opening,
        &support::command(&config, &opening, doctrine::declare(SOCIAL_INVESTIGATION)),
    )
    .expect("the declaration is admitted to study");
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
    .expect("a study in the hearing's period resolves");
    assert_eq!(
        paid(&resolved.journal),
        (OrganizerOutcome::DoctrineStudied, 3)
    );
    assert_eq!(
        doctrine::studying(&resolved.state),
        vec![(SOCIAL_INVESTIGATION, 3)]
    );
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
        }]
    );
    babylon_practice_contract::validate_organizer_period_entries(&config, &resolved.journal)
        .expect("the period's evidence is valid");
}
