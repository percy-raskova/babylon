//! What a step of a tour is made of: timed writes, and a check of the page.

use bevy::input::keyboard::KeyCode;

use super::reader::{Reader, Target};

/// How long a key stays down before its release, in seconds.
pub const KEY_DOWN_SECONDS: f32 = 0.15;
/// Seconds between two Tab presses of one step.
pub const TAB_GAP_SECONDS: f32 = 0.4;

/// What the tour writes into the app at one moment of a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    /// Move the pointer to the centre of a target.
    MoveTo(Target),
    /// Move the pointer to a place over no key and no row.
    MoveOff,
    /// Press the left mouse button.
    MouseDown,
    /// Release the left mouse button.
    MouseUp,
    /// Press a keyboard key.
    KeyDown(KeyCode),
    /// Release a keyboard key.
    KeyUp(KeyCode),
    /// Drop keyboard focus, so a Tab starts from nothing.
    ClearFocus,
}

/// What a step saw when it ended, and whether that is the state it must reach.
pub struct Verdict {
    /// What the step read, as printed after `tour: seen <name>`.
    pub seen: String,
    /// Whether the step reached its state.
    pub ok: bool,
}

/// Reads the page at the end of a step: the page, and the lines the tour
/// logged since the step began (`activated <label>` and `dismissed`).
pub type Check = Box<dyn Fn(&Reader, &[String]) -> Verdict + Send + Sync>;

/// One step of the tour.
pub struct Step {
    /// The step's name, as printed.
    pub name: String,
    /// Timed writes: seconds after the step began, and the write.
    pub ops: Vec<(f32, Op)>,
    /// What the step must see when it ends.
    pub check: Check,
}

/// A key press written at `at` seconds, released a moment later.
pub fn tap(at: f32, key: KeyCode) -> Vec<(f32, Op)> {
    vec![
        (at, Op::KeyDown(key)),
        (at + KEY_DOWN_SECONDS, Op::KeyUp(key)),
    ]
}
