//! The organizer's call of a stoppage crosses the real BSL/tick boundary into the pay fight's weighings
//! (ADR323 PF10): the call the organization records in its practice is the call the close weighs, at the
//! workplace captured for its members, and the world keeps the book through a checkpoint.

// Shared fixture modules contain helpers used by other integration targets.
#[allow(
    dead_code,
    reason = "the shared fixture module serves other integration targets"
)]
#[path = "../../babylon-persistence/src/michigan_dynamic_hex_foundation.rs"]
mod michigan_dynamic_hex_foundation;
#[allow(
    dead_code,
    reason = "the shared fixture module serves other integration targets"
)]
#[path = "support/organizer_aid_fixture.rs"]
mod organizer_aid_fixture;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_practice_contract::{
    OrganizerChoice, OrganizerConfig, OrganizerOutcome, OrganizerStrikeCall, OrganizerStrikeTerms,
};
use babylon_tick::material_world::{MaterialWorldRegister, PayFightRegister};

use crate::organizer_aid_fixture::{Candidate, Session, MATERIAL, PRACTICE, PRODUCTS};

fn rules() -> String {
    format!("{MATERIAL}\n{PRODUCTS}\n{PRACTICE}")
}

fn organizer() -> OrganizerConfig {
    let mut config = organizer_aid_fixture::config();
    // The household's hours left after work and provisioning fund a short meeting, not a full contact.
    config.contact_hours = 2;
    config.strike = Some(OrganizerStrikeTerms {
        site_id: organizer_aid_fixture::site(1).as_bytes(),
        unit_id: organizer_aid_fixture::hours().as_bytes(),
    });
    config
}

fn session(pay_fight: Option<PayFightRegister>) -> Session {
    let foundation = michigan_dynamic_hex_foundation::michigan_dynamic_hex_foundation()
        .expect("the Michigan hex foundation builds");
    organizer_aid_fixture::try_session_with_pay_fight(
        foundation,
        &rules(),
        organizer_aid_fixture::authored_materials(false, false, 0),
        organizer(),
        pay_fight,
    )
    .expect("the fixture opens a session")
}

fn prepare(session: &Session, choice: Option<OrganizerChoice>) -> Candidate {
    let accepted = choice.map(|choice| organizer_aid_fixture::commitment(session, choice));
    organizer_aid_fixture::prepare(session, accepted.as_ref())
}

#[test]
fn the_organizers_call_is_weighed_at_its_members_workplace() {
    let session = session(Some(PayFightRegister::opening()));
    let candidate = prepare(
        &session,
        Some(OrganizerChoice::CallStrike { asked_steps: 2 }),
    );
    let register = candidate.material().register();
    assert_eq!(
        register
            .organizer_state()
            .and_then(|state| state.strike_call),
        Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 1,
        }),
        "the organization writes what it asks as its own record"
    );
    assert_eq!(
        register
            .organizer_journal()
            .and_then(|journal| journal.periods.last())
            .and_then(|entries| entries.receipts.first())
            .map(|receipt| (receipt.outcome, receipt.hours_spent > 0)),
        Some((OrganizerOutcome::StrikeCalled, true)),
        "the call is a receipt and costs organizer hours"
    );
    let section = register
        .pay_fight()
        .expect("the world keeps the pay fight's section");
    let asks = section.book().asks();
    assert_eq!(
        asks.keys().copied().collect::<Vec<_>>(),
        vec![(
            organizer_aid_fixture::site(1),
            organizer_aid_fixture::hours()
        )],
        "the call is put at the workplace and unit captured for the members, nowhere else"
    );
    assert_eq!(
        asks[&(
            organizer_aid_fixture::site(1),
            organizer_aid_fixture::hours()
        )]
            .since,
        2
    );
}

#[test]
fn equal_calls_close_to_equal_worlds_and_the_book_survives_a_checkpoint() {
    let mut first = session(Some(PayFightRegister::opening()));
    let second = session(Some(PayFightRegister::opening()));
    let choice = Some(OrganizerChoice::CallStrike { asked_steps: 1 });
    let one = prepare(&first, choice);
    let other = prepare(&second, choice);
    assert_eq!(one.identity(), other.identity(), "equal acts, equal close");
    let mut restored = session(Some(PayFightRegister::opening()));
    restored
        .restore_full_checkpoint(
            one.graph_report().result_stable_graph(),
            one.graph_report().material_state_rows(),
            one.graph_report().result_registers().canonical_bytes(),
            MaterialWorldRegister::decode_external(
                first.catalog(),
                one.material().register().canonical_bytes().to_vec(),
            )
            .expect("the stored world reads back"),
        )
        .expect("the checkpoint restores");
    assert_eq!(
        restored.material().pay_fight(),
        one.material().register().pay_fight(),
        "the book reads back from the checkpoint"
    );
    let mut sink = CollectingSink::default();
    organizer_aid_fixture::commit(&mut first, &mut sink, one);
    assert_eq!(
        restored.current_world_hash().expect("restored hash"),
        first.current_world_hash().expect("committed hash"),
        "the restored world is the committed world"
    );
    let next = prepare(&first, None);
    let recovered = prepare(&restored, None);
    assert_eq!(
        next.identity(),
        recovered.identity(),
        "replay after restart"
    );
    assert_eq!(
        next.material().register().pay_fight(),
        recovered.material().register().pay_fight()
    );
}

#[test]
fn a_world_restores_only_with_the_same_switch() {
    let on = session(Some(PayFightRegister::opening()));
    let mut off = session(None);
    let candidate = prepare(&on, None);
    assert!(
        off.restore_full_checkpoint(
            candidate.graph_report().result_stable_graph(),
            candidate.graph_report().material_state_rows(),
            candidate
                .graph_report()
                .result_registers()
                .canonical_bytes(),
            MaterialWorldRegister::decode_external(
                on.catalog(),
                candidate.material().register().canonical_bytes().to_vec(),
            )
            .expect("the stored world reads back"),
        )
        .is_err(),
        "a world that does not weigh the pay fight never adopts one that does"
    );
}

#[test]
fn without_the_switch_a_call_is_only_the_organizations_record() {
    let off = session(None);
    let candidate = prepare(&off, Some(OrganizerChoice::CallStrike { asked_steps: 1 }));
    let register = candidate.material().register();
    assert!(register.pay_fight().is_none());
    assert!(register
        .organizer_state()
        .and_then(|state| state.strike_call)
        .is_some());
}

#[test]
fn without_a_call_the_switch_changes_only_its_own_section() {
    let on = prepare(&session(Some(PayFightRegister::opening())), None);
    let off = prepare(&session(None), None);
    assert_eq!(
        on.material().register().state(),
        off.material().register().state(),
        "no call, no stoppage: the circuit closes the same"
    );
    assert_eq!(
        on.material().register().pay_fight(),
        Some(&PayFightRegister::opening()),
        "and the book stays empty"
    );
}
