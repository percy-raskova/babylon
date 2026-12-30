//! The head of the empire: the plate that shows imperial rent beside the body of Wayne County.
//!
//! The Director chose the picture on 24 December 2026, "In the beast's grip": the United States is its one great eye,
//! the rest of the first world its small ones, and the third world's eyes are caught between its jaws. Each eye holds
//! an hour's pay against the hour worked for it. The upper jaw holds hours given, in unpaid work at home and in work paid
//! less than its hours, and the lower jaw hours taken.
//!
//! The great eye is Φ itself, burning (ADR413), and so is the third world's between the teeth: its light is caught
//! inside its ring. So this plate is dark.

mod places;
mod plate;
mod reading;

use reading::{Head, Sight, Tooth, ToothKind};

#[cfg(test)]
#[path = "head_tests.rs"]
mod tests;
