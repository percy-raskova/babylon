//! The tour of the `dialogs` page: the menu dialog and the critical statement.

use bevy::input::keyboard::KeyCode;

use babylon_interface::gallery::{DialogKind, StatementKey, STATEMENT_SAFE_LABEL};

use super::reader::{Reader, Target};
use super::script::{self, Check, Op, Step, Verdict};

/// The seconds between a pointer move and the press that follows it.
const PRESS_AFTER_SECONDS: f32 = 0.3;
/// The seconds between a pointer move and the release.
const RELEASE_AFTER_SECONDS: f32 = 0.45;

/// A step that reads the menu dialog's list: the `index`-th available row must
/// be selected, the list must have keyboard focus, and the log must have gained
/// no line.
fn menu_check(index: usize) -> Check {
    Box::new(move |reader, since| {
        let Some(list) = reader.list() else {
            return Verdict {
                seen: "no menu list is on the page".to_owned(),
                ok: false,
            };
        };
        let label = list
            .selection
            .map_or_else(|| "none".to_owned(), |row| reader.label_of(row));
        let on_list = reader.focused() == Some(list.root);
        let wanted = list.available.get(index).copied();
        let status = reader.status().unwrap_or_default();
        Verdict {
            seen: format!(
                "selected={label} focus-on-list={on_list} status={status:?} log={}",
                since.len()
            ),
            ok: wanted.is_some() && list.selection == wanted && on_list && since.is_empty(),
        }
    })
}

/// A step that reads whether keyboard focus is still inside the dialog, and
/// that the log gained no line.
fn stays_inside_check() -> Check {
    Box::new(|reader, since| {
        let focused = reader.focused();
        let inside = focused.is_some_and(|entity| reader.inside_dialog(entity));
        Verdict {
            seen: format!("focus-in-dialog={inside} log={}", since.len()),
            ok: inside && since.is_empty(),
        }
    })
}

/// A step that presses a plain part of the dialog or its backdrop: the press
/// must have been delivered to `wanted` (see `Reader::pressed`), keyboard focus
/// must stay inside the dialog and the log must gain no line.
fn press_check(wanted: &'static str) -> Check {
    Box::new(move |reader, since| {
        let focused = reader.focused();
        let inside = focused.is_some_and(|entity| reader.inside_dialog(entity));
        let pressed = reader.pressed();
        Verdict {
            seen: format!(
                "focus-in-dialog={inside} log={} pressed={pressed}",
                since.len()
            ),
            ok: inside && since.is_empty() && pressed == wanted,
        }
    })
}

/// A step that reads which dialog the page shows, and the log.
fn dialog_check(kind: DialogKind, log: &'static [&'static str]) -> Check {
    Box::new(move |reader, since| {
        let shown = reader.dialog().map(|(_, dialog)| dialog.kind);
        let wanted: Vec<String> = log.iter().map(|line| (*line).to_owned()).collect();
        Verdict {
            seen: format!("dialog={shown:?} log={since:?}"),
            ok: shown == Some(kind) && since == wanted,
        }
    })
}

/// A step that reads the statement dialog's wanted key: focused, with its ring.
fn wanted_key_check() -> Check {
    Box::new(|reader, since| {
        let seen = reader
            .statement_key(StatementKey::Wanted)
            .and_then(|key| reader.key_seen(key));
        match seen {
            Some(seen) => Verdict {
                seen: format!(
                    "focused={} ring={} log={}",
                    seen.focused,
                    seen.ring,
                    since.len()
                ),
                ok: seen.focused && seen.ring && since.is_empty(),
            },
            None => Verdict {
                seen: "the statement dialog has no wanted key".to_owned(),
                ok: false,
            },
        }
    })
}

/// A step that reads the answer to Escape on the statement: one activation of
/// the safe key, and the menu dialog back.
fn safe_answer_check() -> Check {
    Box::new(|reader, since| {
        let shown = reader.dialog().map(|(_, dialog)| dialog.kind);
        Verdict {
            seen: format!("dialog={shown:?} log={since:?}"),
            // A key shows its label in capitals, so the activation is logged in capitals.
            ok: shown == Some(DialogKind::Menu)
                && since.len() == 1
                && since[0].eq_ignore_ascii_case(&format!("activated {STATEMENT_SAFE_LABEL}")),
        }
    })
}

/// A pointer press and release on `target`, a plain part of the dialog or its
/// backdrop.
fn press_ops(target: Option<Target>) -> Vec<(f32, Op)> {
    vec![
        (0.0, target.map_or(Op::MoveOff, Op::MoveTo)),
        (PRESS_AFTER_SECONDS, Op::MouseDown),
        (RELEASE_AFTER_SECONDS, Op::MouseUp),
    ]
}

/// Builds the steps of the dialogs tour.
pub fn steps(reader: &Reader) -> Vec<Step> {
    let Some(list) = reader.list() else {
        return Vec::new();
    };
    if list.available.len() < 2 || reader.dialog().is_none() {
        return Vec::new();
    }
    vec![
        Step {
            name: "open".to_owned(),
            ops: vec![(0.0, Op::MoveOff)],
            check: menu_check(0),
        },
        Step {
            name: "walk".to_owned(),
            ops: script::tap(0.1, KeyCode::ArrowDown),
            check: menu_check(1),
        },
        Step {
            name: "tab-stays".to_owned(),
            ops: script::tap(0.1, KeyCode::Tab),
            check: stays_inside_check(),
        },
        Step {
            name: "press-plate".to_owned(),
            ops: press_ops(Some(Target::PlateTitle)),
            check: press_check("title"),
        },
        Step {
            name: "press-backdrop".to_owned(),
            ops: press_ops(None),
            check: press_check("backdrop"),
        },
        Step {
            name: "dismiss".to_owned(),
            ops: script::tap(0.1, KeyCode::Escape),
            check: dialog_check(DialogKind::Statement, &["dismissed"]),
        },
        Step {
            name: "statement".to_owned(),
            ops: Vec::new(),
            check: wanted_key_check(),
        },
        Step {
            name: "escape-safe".to_owned(),
            ops: script::tap(0.1, KeyCode::Escape),
            check: safe_answer_check(),
        },
    ]
}
