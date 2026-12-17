//! The scripted tour of the gallery.
//!
//! The tour drives the opened page with input written inside the program as Bevy
//! messages: window messages for the pointer, keyboard messages for the keys.
//! Picking, the headless widgets and tab navigation then run as they do for real
//! input, and the operating system's pointer never moves. Each step prints
//! `tour: step <name>` when it starts and `tour: seen <name> ...` with the state
//! it read from the real components when it ends, and the tour checks each step
//! against the state the step must reach. This file holds the stepping; one file
//! for each page holds that page's steps.
//!
//! Before the first step the tour prints `tour: page <w>x<h> in window <w>x<h>`
//! and fails when the page's content is larger than the window: the kit has no
//! scroll area, so a page that overflows is cut off.

#[path = "tour/dialogs.rs"]
mod dialogs;
#[path = "tour/menus.rs"]
mod menus;
#[path = "tour/outbox.rs"]
mod outbox;
#[path = "tour/parts.rs"]
mod parts;
#[path = "tour/reader.rs"]
mod reader;
#[path = "tour/runner.rs"]
mod runner;
#[path = "tour/script.rs"]
mod script;

pub use runner::TourPlugin;
