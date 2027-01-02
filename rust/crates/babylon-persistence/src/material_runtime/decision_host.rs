//! The decision-model host (Amendment AN; PER-398): when the period closes and the player ends
//! the turn, City PD's sheet is written from its own file, the local model is asked once, and
//! its odds go to the next advance as a recorded input. The tick rolls on them and the
//! committed City PD decision keeps the masses, the draw and the record's digest, so a replay
//! reads the committed history and never asks again. Without the model (setting off, files
//! missing, server down, an answer that takes too long) nothing is recorded and City PD keeps its
//! rotation. A model that was too slow once is not asked again in this session, so a slow computer
//! waits for it one turn and no more. The model holds 2 GB while it is loaded, so its server runs only from
//! the question to the answer, and not at all in a period with nothing to weigh.

use std::collections::BTreeMap;
use std::env;
use std::fmt::Write;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Result as IoResult, Write as IoWrite};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use babylon_decision::{
    CityPdCaseView, CityPdSheet, DecisionError, DecisionSettings, Lane, LaneConfig, LaneRunning,
    LaneStatus, ModelPin, RecordedOdds, SystemOneServer, CITY_PD_AIM, CITY_PD_FORM_VERSION,
    CITY_PD_INSTRUCTIONS,
};
use babylon_material_circuit::{AccountId, CircuitAccounting, OrganizationAccountId};
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CityPdActMass, CityPdCase, CityPdCaseStatus, CityPdDecision, CityPdRecordedOdds,
};
use babylon_tick::material_world::{CityPdRegister, MaterialWorldRegister};
use babylon_tick::shared::Shared;
use serde_json::{json, Error as JsonError, Value};
use sha2::{Digest, Sha256};

/// The llama.cpp build the pins were measured on (b13171, Vulkan backend).
const RUNTIME_PIN: &str = "llama.cpp b13171 88405c1a vulkan";
/// The loopback port of the model lane.
const LANE_PORT: u16 = 8095;
/// How long one answer may take before City PD keeps its rotation.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(60);
/// Wayne County's geoid, named in City PD's sheet.
const WAYNE_GEOID: [u8; 5] = *b"26163";

/// Where the model files are: env over the ADR096 default under the user's data home.
fn model_paths() -> (PathBuf, PathBuf) {
    let data = env::var_os("XDG_DATA_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_default()
        .join("babylon/models");
    let server = env::var_os("BABYLON_LLAMA_SERVER")
        .map_or_else(|| data.join("llama-server"), PathBuf::from);
    let weights = env::var_os("BABYLON_D1_WEIGHTS")
        .map_or_else(|| data.join("d1-2B-Q8_0.gguf"), PathBuf::from);
    (server, weights)
}

fn sha256_file(path: &Path) -> IoResult<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let mut hex = String::with_capacity(64);
    for byte in hasher.finalize() {
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
}

/// The model lane and what it serves.
#[derive(Debug)]
pub struct DecisionHost {
    lane: Lane,
    weights_sha256: String,
    /// The settings under which the model was too slow, if it was.
    too_slow: Option<DecisionSettings>,
    answer_timeout: Duration,
}

impl DecisionHost {
    /// A host over the installed model files, or the reason there is none.
    ///
    /// # Errors
    /// The missing file or the unreadable weights.
    pub fn from_env() -> Result<Self, String> {
        let (server_binary, weights) = model_paths();
        if !server_binary.is_file() {
            return Err(format!("no llama-server at {}", server_binary.display()));
        }
        let weights_sha256 =
            sha256_file(&weights).map_err(|e| format!("weights at {}: {e}", weights.display()))?;
        let cpu_threads = std::thread::available_parallelism()
            .map_or(4, |n| u32::try_from(n.get() / 2).unwrap_or(4).max(1));
        Ok(Self {
            lane: Lane::new(LaneConfig {
                server_binary,
                weights,
                port: LANE_PORT,
                cpu_threads,
                status_file: babylon_decision::status_path(),
            }),
            weights_sha256,
            too_slow: None,
            answer_timeout: ANSWER_TIMEOUT,
        })
    }

    /// Both the session and the menu honor the launcher's choice, even if files remain.
    #[must_use]
    pub fn allowed_at_launch() -> bool {
        env::var("BABYLON_NO_MODELS").as_deref() != Ok("1")
            && env::var("BABYLON_DECISION_MODEL").as_deref() != Ok("0")
    }

    /// The host for a play session: `None`, with the reason in the lane status the settings row
    /// reads, when the model files are not installed.
    #[must_use]
    pub fn open() -> Option<Self> {
        // An unattended session or a player who skipped City PD must never
        // discover or hash an installed model, even from another campaign.
        if !Self::allowed_at_launch() {
            return None;
        }
        match Self::from_env() {
            Ok(host) => Some(host),
            Err(why) => {
                let settings = DecisionSettings::load();
                let status = LaneStatus::now(
                    settings.device,
                    LaneRunning::NotInstalled,
                    format!("the decision model is not installed: {why}"),
                );
                if let Some(path) = babylon_decision::status_path() {
                    // The status is a report for the menu; failing to write it never stops play.
                    let _ = status.write_to(&path);
                }
                None
            }
        }
    }

    /// A host over a stand-in server, for a test that measures no model.
    #[cfg(test)]
    pub(super) fn over(config: LaneConfig, answer_timeout: Duration) -> Self {
        Self {
            lane: Lane::new(config),
            weights_sha256: "stand-in".to_owned(),
            too_slow: None,
            answer_timeout,
        }
    }

    /// Whether the model's server runs now, and holds the model's memory.
    #[cfg(test)]
    pub(super) fn loaded(&self) -> bool {
        self.lane.running() != LaneRunning::Off
    }

    /// City PD's odds for the period after `register`'s close, when the player's settings turn
    /// the model on and it answers; `None` keeps the rotation.
    pub fn city_pd_odds(&mut self, register: &MaterialWorldRegister) -> Option<CityPdRecordedOdds> {
        self.city_pd_odds_under(DecisionSettings::load(), register)
    }

    /// As [`Self::city_pd_odds`], under `settings`.
    pub(super) fn city_pd_odds_under(
        &mut self,
        settings: DecisionSettings,
        register: &MaterialWorldRegister,
    ) -> Option<CityPdRecordedOdds> {
        if self.too_slow.as_ref() == Some(&settings) {
            return None;
        }
        self.too_slow = None;
        if !settings.enabled {
            self.lane.ensure(&settings);
            return None;
        }
        let period = register.completed_tick();
        let skipped = |reason: &str| {
            log(
                &json!({"actor": "city_pd", "source_period": period, "asked": false, "reason": reason}),
            );
        };
        let Some(pd) = register.city_pd() else {
            skipped("this campaign has no City PD");
            return None;
        };
        let Some(sheet) = city_pd_sheet(register, pd) else {
            skipped("City PD's file could not be read");
            return None;
        };
        let menu = match sheet.menu() {
            Ok(Some(menu)) => menu,
            Ok(None) => {
                skipped("no open case, or no money for a visit: nothing to weigh");
                return None;
            }
            Err(error) => {
                skipped(&error.to_string());
                return None;
            }
        };
        let status = self.lane.ensure(&settings);
        if status.running == LaneRunning::Off {
            return None;
        }
        let server = SystemOneServer {
            port: self.lane.port(),
            timeout: self.answer_timeout,
            pin: ModelPin {
                weights_sha256: self.weights_sha256.clone(),
                runtime: RUNTIME_PIN.to_owned(),
                form: CITY_PD_FORM_VERSION.to_owned(),
            },
        };
        let state = sheet.state();
        let asked = Instant::now();
        let answer = babylon_decision::ask_choice(&server, &state, &menu, CITY_PD_INSTRUCTIONS);
        let waited = asked.elapsed();
        self.lane.stop();
        match answer {
            Ok(record) => {
                log(&json!({
                    "actor": "city_pd",
                    "asked": true,
                    "source_period": period,
                    "running": status.running,
                    "millis": waited.as_millis(),
                    "sheet": state,
                    "odds": record.masses,
                }));
                recorded(pd, period, &record).ok()
            }
            Err(_) if waited >= self.answer_timeout => {
                self.lane.report(&LaneStatus::now(
                    settings.device,
                    LaneRunning::TooSlow,
                    format!("no answer in {} s", self.answer_timeout.as_secs()),
                ));
                self.too_slow = Some(settings);
                None
            }
            Err(error) => {
                self.lane.report(&failed(&status, &error));
                None
            }
        }
    }
}

/// What the thread that asks ahead waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MayAsk {
    /// The full view of the closed period stands, so there is room for the model's memory.
    Now,
    /// The game ends, and nobody waits for an answer.
    Never,
}

/// City PD's question for the next period, put while the player reads the one that closed. It asks only what the
/// closed period's register says, which the player's orders don't change, so the answer is the one that the next
/// period's start would get.
pub(super) struct AskedAhead {
    /// `None` once the answer is taken.
    asking: Option<JoinHandle<(DecisionHost, Option<CityPdRecordedOdds>)>>,
    may_ask: Sender<MayAsk>,
    settings: DecisionSettings,
    source_period: u64,
}

impl AskedAhead {
    /// Have `host` ask after `register`'s close, once [`Self::may_ask`] is told.
    pub(super) fn after(host: DecisionHost, register: Shared<MaterialWorldRegister>) -> Self {
        let settings = DecisionSettings::load();
        let source_period = register.completed_tick();
        let (may_ask, told) = mpsc::channel();
        let asked_under = settings.clone();
        let asking = thread::spawn(move || {
            let mut host = host;
            let odds = (told.recv() == Ok(MayAsk::Now))
                .then(|| host.city_pd_odds_under(asked_under, &register))
                .flatten();
            (host, odds)
        });
        Self {
            asking: Some(asking),
            may_ask,
            settings,
            source_period,
        }
    }

    /// Who tells the thread that it may ask.
    pub(super) fn may_ask(&self) -> Sender<MayAsk> {
        self.may_ask.clone()
    }

    /// The host, and City PD's odds for the period after `register`'s close. Settings that the player has changed
    /// since, or another period than the one asked after, are asked now. A thread that panicked takes its host with
    /// it, and City PD keeps its rotation.
    pub(super) fn answer(
        mut self,
        register: &MaterialWorldRegister,
    ) -> (Option<DecisionHost>, Option<CityPdRecordedOdds>) {
        let Some(Ok((mut host, odds))) = self.asking.take().map(JoinHandle::join) else {
            return (None, None);
        };
        let settings = DecisionSettings::load();
        if settings == self.settings && register.completed_tick() == self.source_period {
            return (Some(host), odds);
        }
        let odds = host.city_pd_odds_under(settings, register);
        (Some(host), odds)
    }
}

impl Drop for AskedAhead {
    /// The game that ends asks nothing more, and leaves no model behind.
    fn drop(&mut self) {
        if let Some(asking) = self.asking.take() {
            // A thread that has asked already needs no word.
            let _ = self.may_ask.send(MayAsk::Never);
            let _ = asking.join();
        }
    }
}

/// Append one line to the decision log; the log is for reading, so a failed write never stops
/// play.
fn log(line: &Value) {
    let Some(path) = babylon_decision::log_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

/// The lane status that tells the settings row of a failed ask.
fn failed(status: &LaneStatus, error: &DecisionError) -> LaneStatus {
    LaneStatus::now(
        status.requested,
        status.running,
        format!("the last question failed, City PD kept its rotation: {error}"),
    )
}

fn recorded(
    pd: &CityPdRegister,
    period: u64,
    record: &RecordedOdds,
) -> Result<CityPdRecordedOdds, JsonError> {
    let bytes = serde_json::to_vec(record)?;
    Ok(CityPdRecordedOdds {
        actor_id: pd.config.actor_id,
        source_period: period,
        record_sha256: Sha256::digest(&bytes).into(),
        acts: record
            .masses
            .iter()
            .map(|(act, mass)| CityPdActMass {
                act: act.clone(),
                mass_nanounits: *mass,
            })
            .collect(),
    })
}

/// City PD's sheet at `register`'s close (A2): its books and its own file, nothing else.
#[must_use]
pub fn city_pd_sheet(register: &MaterialWorldRegister, pd: &CityPdRegister) -> Option<CityPdSheet> {
    let period = register.completed_tick();
    let CircuitAccounting::Monetary(money) = &register.state().accounting else {
        return None;
    };
    let cash = money
        .book
        .cash(AccountId::Organization(OrganizationAccountId::from_bytes(
            pd.config.agency_account_id,
        )))
        .ok()?;
    let last_visits = pd.last_visits();
    let pending = match pd.state.last_decision.as_ref().map(|d| &d.decision) {
        Some(CityPdDecision::Selected(intent)) => Some(intent.subject_id),
        _ => None,
    };
    let mut by_subject: BTreeMap<u64, Vec<&CityPdCase>> = BTreeMap::new();
    for case in &pd.state.cases {
        by_subject.entry(case.subject_id).or_default().push(case);
    }
    let label = |subject: u64| match register.organizer_config() {
        Some(organizer) if organizer.workplace_id == subject => organizer.workplace_label.clone(),
        _ => "a workplace where organizing was seen in public".to_owned(),
    };
    let mut cases = Vec::new();
    // One row per workplace with an open case, in the engine's own order (by workplace), so the
    // menu's order is the record's and never the host's.
    for (subject, file) in &by_subject {
        if !file.iter().any(|c| c.status == CityPdCaseStatus::Open) {
            continue;
        }
        let last_contact = file.iter().map(|c| c.observed_period).max()?;
        let recent = file
            .iter()
            .filter(|c| c.observed_period.saturating_add(1) >= period)
            .count();
        let last_visit = file
            .iter()
            .filter_map(|c| last_visits.get(&c.case_id))
            .max();
        cases.push(CityPdCaseView {
            act_id: practice_contract::city_pd_visit_act(*subject),
            workplace: label(*subject),
            contacts_seen: u32::try_from(file.len()).ok()?,
            contacts_last_two_periods: u32::try_from(recent).ok()?,
            periods_since_last_contact: period.saturating_sub(last_contact),
            periods_since_last_visit: last_visit.map(|visit| period.saturating_sub(*visit)),
            visit_pending: pending == Some(*subject),
        });
    }
    let city = if pd.config.county == WAYNE_GEOID {
        "Detroit, Wayne County, Michigan".to_owned()
    } else {
        format!("county {}", String::from_utf8_lossy(&pd.config.county))
    };
    Some(CityPdSheet {
        city,
        aim: CITY_PD_AIM.to_owned(),
        period,
        money_micros: cash.micro_units(),
        visit_cost_micros: pd.config.visit_cost_micros,
        cases,
    })
}
