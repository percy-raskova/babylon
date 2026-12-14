//! Odds for one actor's closed menu of acts, read from a pinned local decision
//! model (Amendment AN; design `2026-11-27-dice-for-actors-design.md`, A1 to A9).
//!
//! The model is asked between periods, never inside the tick (A6). What this
//! crate hands on is a [`RecordedOdds`]: exact integer masses in Amendment AJ's
//! nanounits, the model's pin and the digests of the sheet and the question.
//! The tick and every replay read that record; nothing here is called again
//! for a period already recorded.
//!
//! The model runs in the official `llama-server` (`/v1/systemone`) on
//! loopback, as ADR096's inference lane rules: Liquid publishes no Rust SDK,
//! and the decision readout lives in llama.cpp's server, not its library.

mod answer;
mod city_pd;
mod client;
mod lane;
mod menu;
mod settings;

pub use answer::{record_odds, DecisionError, ModelPin, RecordedOdds};
pub use city_pd::{
    CityPdCaseView, CityPdSheet, CITY_PD_AIM, CITY_PD_FORM_VERSION, CITY_PD_INSTRUCTIONS,
};
pub use client::{ask_choice, SystemOneServer};
pub use lane::{Lane, LaneConfig};
pub use menu::{Act, ActMenu, WAIT_ACT};
pub use settings::{
    log_path, settings_path, status_path, DecisionDevice, DecisionSettings, LaneRunning, LaneStatus,
};
