//! The tour of the `menus` page: the menu list, by keyboard and by pointer.

use bevy::input::keyboard::KeyCode;
use bevy::prelude::Entity;

use super::reader::{ListView, Reader, Target};
use super::script::{self, Check, Op, Step, Verdict};

/// The label of a row, or `none`.
fn name_of(reader: &Reader, row: Option<Entity>) -> String {
    row.map_or_else(|| "none".to_owned(), |row| reader.label_of(row))
}

/// The row the pointer is over, if any.
fn hovered_row(reader: &Reader, list: &ListView) -> Option<Entity> {
    list.rows
        .iter()
        .copied()
        .find(|row| reader.row_hover(*row).0)
}

/// What the list must show when a step ends.
#[derive(Clone, Copy)]
struct Want {
    /// The row that must be selected.
    selected: Entity,
    /// The row the pointer must be over, if any.
    hovered: Option<Entity>,
    /// The row that must have sent the one `Activate`, if any; with none, no
    /// `Activate` may have been sent.
    activated: Option<Entity>,
    /// Whether the list must have keyboard focus.
    focused: bool,
}

/// The check of a step that reads the list.
fn list_check(want: Want) -> Check {
    Box::new(move |reader, since| {
        let Some(list) = reader.list() else {
            return Verdict {
                seen: "the list is gone".to_owned(),
                ok: false,
            };
        };
        let hovered = hovered_row(reader, &list);
        let focused = reader.focused() == Some(list.root);
        let seen = format!(
            "selected={} hovered={} focused={focused} activations={}",
            name_of(reader, list.selection),
            name_of(reader, hovered),
            since.len()
        );
        let wanted_log: Vec<String> = want
            .activated
            .map(|row| format!("activated {}", reader.label_of(row)))
            .into_iter()
            .collect();
        let ok = list.selection == Some(want.selected)
            && hovered == want.hovered
            && (focused || !want.focused)
            && since == wanted_log;
        Verdict { seen, ok }
    })
}

/// Builds the steps from the list of the page.
pub fn steps(reader: &Reader) -> Vec<Step> {
    let Some(shown) = reader.list() else {
        return Vec::new();
    };
    let available = shown.available;
    let (Some(&first), Some(&second), Some(&last), Some(&other)) = (
        available.first(),
        available.get(1),
        available.last(),
        available.get(2),
    ) else {
        return Vec::new();
    };
    let at_rest = Want {
        selected: first,
        hovered: None,
        activated: None,
        focused: true,
    };
    let row = |name: &str, ops: Vec<(f32, Op)>, want: Want| Step {
        name: name.to_owned(),
        ops,
        check: list_check(want),
    };
    vec![
        row(
            "rest",
            [(0.0, Op::MoveOff), (0.0, Op::ClearFocus)]
                .into_iter()
                .chain(script::tap(0.1, KeyCode::Tab))
                .collect(),
            at_rest,
        ),
        row(
            "list-down",
            script::tap(0.1, KeyCode::ArrowDown),
            Want {
                selected: second,
                ..at_rest
            },
        ),
        row(
            "list-end",
            script::tap(0.1, KeyCode::End),
            Want {
                selected: last,
                ..at_rest
            },
        ),
        row("list-home", script::tap(0.1, KeyCode::Home), at_rest),
        row(
            "list-activate",
            script::tap(0.1, KeyCode::Enter),
            Want {
                activated: Some(first),
                ..at_rest
            },
        ),
        row(
            "row-hover",
            vec![(0.0, Op::MoveTo(Target::Entity(other)))],
            Want {
                hovered: Some(other),
                ..at_rest
            },
        ),
        row(
            "row-press",
            vec![(0.1, Op::MouseDown), (0.4, Op::MouseUp)],
            Want {
                selected: other,
                hovered: Some(other),
                activated: Some(other),
                ..at_rest
            },
        ),
    ]
}
