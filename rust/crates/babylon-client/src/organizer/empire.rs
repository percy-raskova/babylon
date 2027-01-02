//! The head of the empire: the page of imperial rent, and its sign Φ over the home map (ADR413, ADR414).
//!
//! The Director chose the picture on 24 December 2026, "In the beast's grip": the United States is its one great eye,
//! the rest of the first world its small ones, and the third world is caught between its jaws. The great eye is Φ
//! itself, burning, and so is the third world's between the teeth, its light caught inside its ring. So the plate is
//! dark.
//!
//! Every figure is the class rules' own (ADR425), from two pages the client holds: the page of the world abroad, and
//! the public totals of the county's classes. Nothing is estimated: where a figure is missing the part is not drawn, or
//! its box says that it isn't counted.

mod page;
mod places;
mod plate;
mod reading;
mod sign;

pub(super) use page::{control_visible, has_entry, reading, TITLE};
pub(super) use plate::{install, install_tips, spawn};
pub(super) use sign::spawn as spawn_sign;

use reading::{Head, Sight, Tooth, ToothKind};

#[cfg(test)]
#[path = "empire_tests.rs"]
mod tests;
