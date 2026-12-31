//! City PD on recorded model odds on the real tick of the national campaign (Amendment AN,
//! PER-398): the host's sheet is written from City PD's own file, the period rolls on the
//! recorded odds, the committed decision keeps the roll, and the same odds roll the same way.

use std::collections::BTreeSet;
use std::fs::{self, Permissions};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_decision::{DecisionDevice, DecisionSettings, LaneConfig, LaneRunning, LaneStatus};
use babylon_practice_contract::{
    CityPdActMass, CityPdCaseStatus, CityPdDecision, CityPdDecisionReceipt, CityPdRecordedOdds,
    OrganizerChoice, CITY_PD_WAIT_ACT,
};
use babylon_tick::replay_session::ReplayCommitDisposition;
use babylon_tick::shared::Shared;

use super::city_pd_bail_tests as bail;
use super::city_pd_witness_tests as fixture;
use super::city_pd_witness_tests::Session;
use super::decision_host::{self, AskedAhead, DecisionHost, MayAsk};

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

/// A folder with a stand-in for `llama-server`: a program that says it sees no GPU and stays up,
/// while a listener here answers its port.
struct StandIn {
    folder: PathBuf,
    config: LaneConfig,
    /// Each question as it was put.
    asked: Receiver<String>,
}

impl StandIn {
    /// A server whose answer to every question is `reply`, or that never answers.
    fn answering(name: &str, reply: Option<String>) -> Self {
        let folder = std::env::temp_dir().join(format!("babylon-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("the test's folder");
        let server_binary = folder.join("llama-server");
        fs::write(
            &server_binary,
            "#!/bin/sh\n[ \"$1\" = --list-devices ] && exit 0\nexec sleep 60\n",
        )
        .expect("the stand-in program");
        fs::set_permissions(&server_binary, Permissions::from_mode(0o755))
            .expect("a program that runs");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a free port");
        let port = listener.local_addr().expect("the port").port();
        let (question, asked) = mpsc::channel();
        thread::spawn(move || {
            let mut silent = Vec::new();
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let request = read_request(&mut stream);
                if request.starts_with("GET /health") {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
                    continue;
                }
                let _ = question.send(request);
                match &reply {
                    Some(body) => {
                        let head =
                            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                        let _ = stream.write_all((head + body).as_bytes());
                    }
                    // An open line without an answer.
                    None => silent.push(stream),
                }
            }
        });
        Self {
            config: LaneConfig {
                server_binary,
                weights: folder.join("weights.gguf"),
                port,
                cpu_threads: 1,
                status_file: Some(folder.join("status.json")),
            },
            folder,
            asked,
        }
    }

    fn status(&self) -> LaneStatus {
        let path = self.config.status_file.as_ref().expect("a status file");
        LaneStatus::read_from(path).expect("the lane reported")
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn read_request(stream: &mut TcpStream) -> String {
    let mut request = Vec::new();
    let mut buffer = [0_u8; 4096];
    loop {
        let read = stream.read(&mut buffer).unwrap_or(0);
        request.extend_from_slice(&buffer[..read]);
        let text = String::from_utf8_lossy(&request).into_owned();
        let whole = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
            head.lines()
                .find_map(|line| line.strip_prefix("Content-Length: "))
                .and_then(|length| length.parse::<usize>().ok())
                .is_none_or(|length| body.len() >= length)
        });
        if read == 0 || whole {
            return text;
        }
    }
}

#[test]
fn a_model_that_is_too_slow_is_asked_once_and_the_settings_row_says_so() {
    let slow = StandIn::answering("slow-model", None);
    let mut host = DecisionHost::over(slow.config.clone(), Duration::from_millis(200));
    let mut session = session("national-city-pd-slow-model");
    period(&mut session, None);
    for _ in 0..2 {
        let odds = host.city_pd_odds_under(DecisionSettings::default(), session.material());
        assert_eq!(odds, None, "City PD keeps its rotation");
        assert_eq!(slow.status().running, LaneRunning::TooSlow);
        assert!(
            !host.loaded(),
            "a slow model holds no memory after its turn"
        );
    }
    assert_eq!(slow.asked.try_iter().count(), 1, "one turn waited, no more");
    let changed = DecisionSettings {
        device: DecisionDevice::Cpu,
        ..DecisionSettings::default()
    };
    assert_eq!(host.city_pd_odds_under(changed, session.material()), None);
    assert_eq!(
        slow.asked.try_iter().count(),
        1,
        "a change of the settings asks again"
    );
}

#[test]
fn the_models_answer_is_recorded_and_the_same_period_never_asks_again() {
    let name = "national-city-pd-answered";
    let (mut played, mut replayed) = (session(name), session(name));
    period(&mut played, None);
    period(&mut replayed, None);
    let visit = first_visit(&played);
    let answer = StandIn::answering(
        "answering-model",
        Some(format!(
            r#"{{"answers":{{"act":{{"type":"choice","choice":"{visit}","probabilities":{{"{visit}":0.75,"{CITY_PD_WAIT_ACT}":0.25}}}}}}}}"#
        )),
    );
    let mut host = DecisionHost::over(answer.config.clone(), Duration::from_secs(10));
    let odds = host
        .city_pd_odds_under(DecisionSettings::default(), played.material())
        .expect("the server answers");
    assert_eq!(answer.status().running, LaneRunning::Cpu, "no GPU here");
    assert!(
        !host.loaded(),
        "the model leaves the memory when it has answered"
    );
    let first = committed(&mut played, Some(&odds));
    drop(host);
    let again = committed(&mut replayed, Some(&odds));
    assert_eq!(first, again, "the record alone gives the same period");
    let roll = first.0.roll.expect("the period rolled on the answer");
    assert_eq!(
        roll.acts, odds.acts,
        "the save keeps the masses it rolled on"
    );
    assert_eq!(answer.asked.try_iter().count(), 1, "one question in all");
}

/// The player reads the full view of a closed period before the next one starts. City PD's question is put in that time,
/// and only once there is room for the model.
#[test]
fn a_question_put_ahead_gets_the_answer_that_the_next_start_would_get() {
    let mut session = session("national-city-pd-asked-ahead");
    period(&mut session, None);
    let visit = first_visit(&session);
    let reply = format!(
        r#"{{"answers":{{"act":{{"type":"choice","choice":"{visit}","probabilities":{{"{visit}":0.75,"{CITY_PD_WAIT_ACT}":0.25}}}}}}}}"#
    );
    let answer = StandIn::answering("asked-ahead-model", Some(reply));
    let host = || DecisionHost::over(answer.config.clone(), Duration::from_secs(10));
    let expected = host()
        .city_pd_odds(session.material())
        .expect("the server answers");
    assert_eq!(answer.asked.try_iter().count(), 1);

    let closed = Shared::of(session.material().clone());
    let ahead = AskedAhead::after(host(), closed.clone());
    assert!(
        answer
            .asked
            .recv_timeout(Duration::from_millis(100))
            .is_err(),
        "nothing is asked before the view stands"
    );
    ahead
        .may_ask()
        .send(MayAsk::Now)
        .expect("the thread listens");
    let (host_after, odds) = ahead.answer(session.material());
    assert_eq!(odds, Some(expected));
    assert_eq!(answer.asked.try_iter().count(), 1, "one question, put once");

    let host_after = host_after.expect("the host comes back for the next period");
    drop(AskedAhead::after(host_after, closed));
    assert_eq!(
        answer.asked.try_iter().count(),
        0,
        "a game that ends asks nothing more"
    );
}

/// The player may have placed the next order by the time City PD's question is put. City PD knows what its own file
/// said when the period closed, so the question and its answer are the ones that it would have had without the order.
#[test]
fn city_pds_question_says_nothing_of_an_order_that_the_player_has_placed() {
    let mut session = session("national-city-pd-order-placed");
    period(&mut session, None);
    let visit = first_visit(&session);
    let reply = format!(
        r#"{{"answers":{{"act":{{"type":"choice","choice":"{visit}","probabilities":{{"{visit}":0.75,"{CITY_PD_WAIT_ACT}":0.25}}}}}}}}"#
    );
    let answer = StandIn::answering("order-placed-model", Some(reply));
    let asked_after = |order: Option<OrganizerChoice>| {
        let host = DecisionHost::over(answer.config.clone(), Duration::from_secs(10));
        let ahead = AskedAhead::after(host, Shared::of(session.material().clone()));
        let placed = order.map(|choice| {
            let config = session.material().organizer_config().expect("organizer");
            let state = session.material().organizer_state().expect("state");
            let mut command = fixture::opening_command(config, choice);
            command.expected_period = state.period;
            babylon_practice_contract::admit_organizer(config, state, &command)
                .expect("the order is admitted")
        });
        ahead
            .may_ask()
            .send(MayAsk::Now)
            .expect("the thread listens");
        let (_, odds) = ahead.answer(session.material());
        let question: Vec<String> = answer.asked.try_iter().collect();
        assert_eq!(question.len(), 1, "one question, put once");
        (
            question,
            odds.expect("the server answers"),
            placed.is_some(),
        )
    };
    let (question, odds, _) = asked_after(None);
    for choice in [
        OrganizerChoice::Reinforce,
        OrganizerChoice::Hold,
        OrganizerChoice::PauseStanding,
    ] {
        let (with_an_order, odds_with_it, placed) = asked_after(Some(choice));
        assert!(placed);
        assert_eq!(with_an_order, question, "City PD asks what it asked before");
        assert_eq!(odds_with_it, odds, "and gets the same odds");
    }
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
