//! City PD on recorded model odds on the real tick of the national campaign (Amendment AN,
//! PER-398): the host's sheet is written from City PD's own file, the period rolls on the
//! recorded odds, the committed decision keeps the roll, and the same odds roll the same way.

use std::collections::BTreeSet;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_practice_contract::{
    CityPdActMass, CityPdCaseStatus, CityPdDecision, CityPdDecisionReceipt, CityPdRecordedOdds,
    OrganizerChoice, CITY_PD_WAIT_ACT,
};
use babylon_tick::replay_session::ReplayCommitDisposition;

use super::city_pd_bail_tests as bail;
use super::city_pd_witness_tests as fixture;
use super::city_pd_witness_tests::Session;
use super::decision_host::{self, DecisionHost};

/// Commit one period of public contact, City PD deciding on `odds` when given.
fn period(session: &mut Session, odds: Option<&CityPdRecordedOdds>) -> CityPdDecisionReceipt {
    committed(session, odds).0
}

/// As [`period`], with the committed period's content hash.
fn committed(
    session: &mut Session,
    odds: Option<&CityPdRecordedOdds>,
) -> (CityPdDecisionReceipt, Vec<u8>) {
    let config = session.material().organizer_config().expect("organizer");
    let state = session.material().organizer_state().expect("state");
    let mut command = fixture::opening_command(config, OrganizerChoice::Reinforce);
    command.expected_period = state.period;
    let commitment = babylon_practice_contract::admit_organizer(config, state, &command)
        .expect("the order is admitted");
    let prepared = session
        .prepare_advance_with_recorded_odds(
            &fixture::actions(session, Some(&commitment)),
            Some(&commitment),
            None,
            odds,
        )
        .expect("the period prepares");
    let (identity, _) = session
        .commit_prepared_and_publish(&mut CollectingSink::default(), prepared, |_, _| {
            Ok::<_, ()>(ReplayCommitDisposition::Committed)
        })
        .expect("the period commits");
    let decision = session
        .material()
        .city_pd()
        .and_then(|pd| pd.state.last_decision.clone())
        .expect("City PD decides every period");
    (decision, identity.tick_content_hash().as_bytes().to_vec())
}

fn session(name: &str) -> Session {
    let foundation = bail::game_foundation(name);
    let register = foundation.register.clone();
    fixture::controlled_session(foundation, register, None)
}

/// The odds the host would record after the session's last close, with all mass on `act`.
fn certain(session: &Session, act: &str) -> CityPdRecordedOdds {
    let register = session.material();
    let pd = register.city_pd().expect("City PD");
    let sheet = decision_host::city_pd_sheet(register, pd).expect("City PD's sheet");
    let menu = sheet
        .menu()
        .expect("a valid menu")
        .expect("City PD can afford a visit");
    CityPdRecordedOdds {
        actor_id: pd.config.actor_id,
        source_period: register.completed_tick(),
        record_sha256: [7; 32],
        acts: menu
            .acts()
            .iter()
            .map(|a| CityPdActMass {
                act: a.id.clone(),
                mass_nanounits: u64::from(a.id == act) * 1_000_000_000,
            })
            .collect(),
    }
}

fn first_visit(session: &Session) -> String {
    let register = session.material();
    let pd = register.city_pd().expect("City PD");
    let sheet = decision_host::city_pd_sheet(register, pd).expect("City PD's sheet");
    sheet.cases.first().expect("an open case").act_id.clone()
}

#[test]
fn the_sheet_holds_city_pds_own_open_cases_and_the_roll_decides_the_visit() {
    let mut session = session("national-city-pd-odds");
    period(&mut session, None);
    let register = session.material();
    let pd = register.city_pd().expect("City PD");
    let sheet = decision_host::city_pd_sheet(register, pd).expect("City PD's sheet");
    let open: BTreeSet<u64> = pd
        .state
        .cases
        .iter()
        .filter(|c| c.status == CityPdCaseStatus::Open)
        .map(|c| c.subject_id)
        .collect();
    let open = open.len();
    assert_eq!(
        sheet.cases.len(),
        open,
        "one act per workplace with an open case"
    );
    assert!(open > 0, "the game opens with a case on file");

    let wait = certain(&session, CITY_PD_WAIT_ACT);
    let waited = period(&mut session, Some(&wait));
    assert_eq!(waited.decision, CityPdDecision::Waited);
    let roll = waited
        .roll
        .as_ref()
        .expect("a rolled decision keeps its roll");
    assert_eq!(roll.selected, CITY_PD_WAIT_ACT);
    assert_eq!(roll.record_sha256, [7; 32]);

    let visit = first_visit(&session);
    let on_visit = certain(&session, &visit);
    let visited = period(&mut session, Some(&on_visit));
    let CityPdDecision::Selected(intent) = &visited.decision else {
        panic!("all mass on a visit visits: {visited:?}");
    };
    assert_eq!(
        babylon_practice_contract::city_pd_visit_act(intent.subject_id),
        visit
    );
    let after = period(&mut session, None);
    assert_eq!(after.roll, None, "without odds the rotation decides again");
}

#[test]
fn the_same_odds_roll_the_same_way_in_two_sessions() {
    let mut a = session("national-city-pd-odds-a");
    let mut b = session("national-city-pd-odds-a");
    period(&mut a, None);
    period(&mut b, None);
    let mut odds = certain(&a, CITY_PD_WAIT_ACT);
    for act in &mut odds.acts {
        act.mass_nanounits = 500_000_000;
    }
    let left = committed(&mut a, Some(&odds));
    let right = committed(&mut b, Some(&odds));
    assert!(left.0.roll.is_some(), "the period rolled");
    assert_eq!(
        left, right,
        "the same seed, state and odds commit the same period"
    );
}

/// The whole host path on the real model: City PD's sheet from the national campaign, asked of
/// the installed d1-2B, recorded, and rolled. Ignored by default: it needs the model files
/// (`BABYLON_LLAMA_SERVER`, `BABYLON_D1_WEIGHTS`, or the ADR096 default folder) and a settings
/// file that turns the model on (`XDG_CONFIG_HOME/babylon/settings.toml`).
#[test]
#[ignore = "needs the installed decision model and a settings file that enables it"]
fn the_installed_model_answers_city_pds_sheet_and_the_period_rolls_on_it() {
    let mut host = DecisionHost::from_env().expect("the model files are installed");
    let mut session = session("national-city-pd-live-model");
    period(&mut session, None);
    let register = session.material();
    let pd = register.city_pd().expect("City PD");
    let sheet = decision_host::city_pd_sheet(register, pd).expect("City PD's sheet");
    eprintln!(
        "{}",
        serde_json::to_string_pretty(&sheet.state()).expect("json")
    );
    let odds = host
        .city_pd_odds(session.material())
        .expect("the enabled model answers");
    eprintln!("{odds:?}");
    let decision = period(&mut session, Some(&odds));
    eprintln!("{:?} {:?}", decision.decision, decision.roll);
    assert!(
        decision.roll.is_some(),
        "the period rolled on the model's odds"
    );
}
