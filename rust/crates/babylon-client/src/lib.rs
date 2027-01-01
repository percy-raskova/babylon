//! Durable campaign observer, geographic presentation, and headless Archive commands.

// Bevy system parameters are passed by value by the SystemParam API.
#![allow(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are passed by value by the SystemParam API"
)]

pub mod app;
pub mod atlas;
pub mod circulation;
pub mod cli;
mod company_investment;
mod county_palette;
pub mod decision_surface;
mod dispatch;
pub mod dossier;
mod economy_status;
pub(crate) mod errand;
mod game_dice;
pub mod glance;
mod household_names;
mod human_numbers;
pub mod kit_surface;
#[cfg(feature = "local-narration")]
mod local_narrator;
pub mod logging;
pub mod map;
pub mod map_economy_lens;
pub(crate) mod map_soil;
pub mod market;
pub mod navigation;
pub mod observer;
pub(crate) mod observer_controls;
pub(crate) mod observer_focus;
pub mod observer_io;
pub(crate) mod observer_layout;
pub(crate) mod observer_opening;
pub(crate) mod observer_progress;
pub(crate) mod observer_title;
pub mod observer_ui;
pub(crate) mod observer_warning;
pub(crate) mod orbit;
pub mod organizer;
pub mod palette;
pub(crate) mod pause_menu;
pub(crate) mod perspective_theme;
pub mod selection;
pub mod session_log;
pub(crate) mod settings;
mod site_financial_statements;
pub mod small_world;
pub mod tessellate;
#[cfg(test)]
mod test_support;
pub(crate) mod title_home;
pub(crate) mod tooltip;
pub mod trade_family;
pub(crate) mod turn_money;
mod turn_on_screen;
pub mod ui;
pub(crate) mod visit_history;
pub mod visual_assets;
pub mod wiki;

pub mod campaign_browser;
pub(crate) mod class_graph;
pub mod class_layout;
pub mod classes;
pub mod observer_audio;
pub mod observer_history;
pub mod observer_map3d;
pub mod observer_performance;
pub mod observer_theme;
pub mod production;
pub(crate) mod production_brief;
pub(crate) mod production_freight;
mod production_layout;

mod material_relations;
mod workforce;

#[cfg(test)]
mod maintenance_fixture;
