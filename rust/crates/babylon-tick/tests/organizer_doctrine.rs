//! A declaration of doctrine and the upkeep of the held line run through the real tick (PER-403):
//! the register keeps the holding, the household's time book takes the hours, and the adoption is
//! in the period's causal events.
#[allow(dead_code, reason = "reuse the existing typed material fixture")]
#[path = "../../babylon-persistence/src/michigan_dynamic_hex_foundation.rs"]
mod michigan_dynamic_hex_foundation;
#[allow(dead_code, reason = "reuse the existing typed material fixture")]
#[path = "support/organizer_aid_fixture.rs"]
mod organizer_aid_fixture;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_practice_contract::{
    EventPractice, OrganizerActParties, OrganizerChoice, OrganizerDoctrineTerms, OrganizerOutcome,
    TreeKind, TreeNodeId, DOCTRINE_ADOPTION_CELL, WORKPLACE_COMMITTEES,
};

#[test]
fn a_declaration_and_its_upkeep_go_through_the_tick() {
    let mut config = organizer_aid_fixture::config();
    config.doctrine = Some(OrganizerDoctrineTerms::default());
    let foundation = michigan_dynamic_hex_foundation::michigan_dynamic_hex_foundation()
        .expect("the fixture foundation loads");
    let mut session =
        organizer_aid_fixture::authored_session(foundation, config.clone(), false, false);
    let node = TreeNodeId::new(WORKPLACE_COMMITTEES).expect("an authored slug");
    let identity = node.identity(TreeKind::Doctrine);

    let accepted = organizer_aid_fixture::commitment(
        &session,
        OrganizerChoice::DeclareDoctrine { node: identity },
    );
    let candidate = organizer_aid_fixture::prepare(&session, Some(&accepted));
    let mut sink = CollectingSink::default();
    organizer_aid_fixture::commit(&mut session, &mut sink, candidate);
    let register = session.material();
    let state = register.organizer_state().expect("organizer state");
    let entries = register
        .organizer_journal()
        .expect("organizer journal")
        .latest()
        .expect("the period's entries");
    let receipt = &entries.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::DoctrineDeclared);
    assert_eq!(receipt.hours_spent, 4);
    let held = state.doctrine.as_ref().expect("the campaign keeps a book");
    assert_eq!(held.adoptions().len(), 1);
    assert_eq!(held.adoptions()[0].node, node);
    assert_eq!(held.adoptions()[0].adopted_period, entries.period);
    let witness = state
        .last_period_time_witness
        .as_ref()
        .expect("a household-bound period keeps a witness");
    assert!(
        witness.contribution_use_ids.contains(
            &babylon_practice_contract::household_contribution_use_id(
                &receipt.receipt_id,
                receipt.actor_id,
                receipt.time_use[0].contributor_id
            )
        ),
        "the declaration's hours are charged to the organizer's household"
    );
    let events = babylon_practice_contract::organizer_receipt_events(
        receipt,
        None,
        &OrganizerActParties::of(&config),
        accepted.commitment_id,
        0,
    )
    .expect("the receipt's events");
    assert_eq!(events.act.practice, Some(EventPractice::TreeNode(identity)));
    assert_eq!(events.act.cell, Some(DOCTRINE_ADOPTION_CELL));

    // The next period keeps the routine: the held node's upkeep is paid first.
    let candidate = organizer_aid_fixture::prepare(&session, None);
    organizer_aid_fixture::commit(&mut session, &mut sink, candidate);
    let register = session.material();
    let entries = register
        .organizer_journal()
        .expect("organizer journal")
        .latest()
        .expect("the period's entries");
    let upkeep = entries.doctrine.as_ref().expect("upkeep fell due");
    assert_eq!(upkeep.upkeep_hours, 1);
    assert_eq!(upkeep.lapsed.len(), 0);
    let state = register.organizer_state().expect("organizer state");
    assert_eq!(
        state.doctrine.as_ref().expect("a book").adoptions().len(),
        1,
        "the paid node is still held"
    );
    assert!(
        state
            .last_period_time_witness
            .as_ref()
            .expect("a witness")
            .contribution_use_ids
            .contains(&babylon_practice_contract::household_contribution_use_id(
                &upkeep.receipt_id,
                upkeep.time_use[0].actor_id,
                upkeep.time_use[0].contributor_id
            )),
        "the upkeep hours are charged to the organizer's household"
    );
}
