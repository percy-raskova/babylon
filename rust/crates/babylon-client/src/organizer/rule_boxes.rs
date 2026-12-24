//! A board's rules, each in a box over its heading, so that the board itself stays figures and cards.

use crate::observer_theme as theme;
use crate::tooltip::{Composed, Span};
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::{TooltipAnchor, TooltipKey};
use bevy::prelude::*;

/// The rules of one board: a heading, and the lines of the box over it.
pub(super) type Rules = [(&'static str, &'static [&'static str])];

/// Lays the headings in a row, each the anchor of its box under `prefix`.
pub(super) fn headings(board: &mut ChildSpawnerCommands, prefix: &str, rules: &Rules) {
    board.spawn(lay_out::rank(18.0)).with_children(|row| {
        for (at, (heading, _)) in rules.iter().enumerate() {
            row.spawn((
                super::ui::text(*heading, 14.0, theme::YELLOW),
                TooltipAnchor(TooltipKey::new(format!("{prefix}{at}"))),
            ));
        }
    });
}

/// What the box of `key` tells, where `prefix` owns the key.
pub(super) fn told(key: &TooltipKey, prefix: &str, rules: &Rules) -> Option<Composed> {
    let at = key.as_str().strip_prefix(prefix)?.parse::<usize>().ok()?;
    let (heading, lines) = rules.get(at)?;
    Some(Composed {
        heading: (*heading).into(),
        lines: lines
            .iter()
            .map(|&line| vec![Span::Words(line.into())])
            .collect(),
    })
}
