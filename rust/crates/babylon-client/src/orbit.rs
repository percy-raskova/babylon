//! The camera of every scene that turns: its pose, and the hand that moves it (ADR576).
//!
//! The gestures are the same everywhere, so every scene turns, pans and zooms alike:
//! [`OrbitRig::with_pointer`] and [`OrbitRig::with_keys`]. [`Hand`] reads both.

mod hand;
mod rig;

pub(crate) use hand::{draw_to, install, Hand};
pub(crate) use rig::{wheel_zoom, OrbitRig, PointerDrag, PointerGesture};
