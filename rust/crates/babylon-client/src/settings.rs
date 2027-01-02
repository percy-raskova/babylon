//! The player's settings: the file kept between launches, and the settings page that changes it.
//!
//! One page serves the title's settings and the in-game settings (PER-414). The file is
//! presentation and preference only: no campaign request, tick input, save or hash reads it.

pub(crate) mod disk;
pub(crate) mod file;
pub(crate) mod lane_status;
mod page;
#[cfg(test)]
mod page_tests;
mod plugin;
mod store;

pub(crate) use page::page_slot;
pub(crate) use plugin::SettingsPlugin;
pub(crate) use store::SettingsStore;
