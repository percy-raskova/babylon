//! A board's cards: a sheet of printed paper with a name and a few lines, each behind its mark, and under it the acts
//! or the answers it offers. Every board that lays its places, its people or its dates as cards lays them with this.

use super::board;
use super::ui::{self, OrganizerAction};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::glance::named::{self, Names};
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::theme::{CardStock, ColorToken, Glyph, PrintedStock, SheetLight};
use bevy::prelude::*;

/// The width at which four cards stand in a row.
pub(super) const FOUR_IN_A_ROW: f32 = 229.0;

/// The least height of a card.
const HEIGHT: f32 = 120.0;

/// The ink a card's name is printed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ink {
    Black,
    /// For what is ours, and for what we could win.
    Red,
}

/// One card, as a board shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Sheet {
    pub(super) stock: CardStock,
    pub(super) light: SheetLight,
    pub(super) ink: Ink,
    pub(super) name: String,
    /// What a press on the name picks, where it stands for a thing in the game.
    pub(super) names: Option<Names>,
    pub(super) lines: Vec<(Glyph, String)>,
    /// The buttons under the card, each with its words.
    pub(super) acts: Vec<(String, OrganizerAction)>,
}

impl Sheet {
    /// A lit card with nothing on it but its name, in black.
    pub(super) fn named(stock: CardStock, name: impl Into<String>) -> Self {
        Self {
            stock,
            light: SheetLight::Lit,
            ink: Ink::Black,
            name: name.into(),
            names: None,
            lines: Vec::new(),
            acts: Vec::new(),
        }
    }

    /// Every word on the card but its buttons'.
    #[cfg(test)]
    pub(super) fn words(&self) -> String {
        let lines: Vec<_> = self.lines.iter().map(|(_, line)| line.as_str()).collect();
        format!("{}: {}", self.name, lines.join(" "))
    }
}

/// Lays `sheets` in rows, each `width` wide.
pub(super) fn lay(board: &mut ChildSpawnerCommands, width: f32, sheets: &[Sheet]) {
    board.spawn(ui::row()).with_children(|row| {
        for sheet in sheets {
            row.spawn(lay_out::wide(lay_out::file(6.0), width))
                .with_children(|place| {
                    lay_one(place, sheet);
                    if !sheet.acts.is_empty() {
                        place.spawn(ui::row()).with_children(|acts| {
                            for (label, action) in &sheet.acts {
                                ui::button(acts, label, *action);
                            }
                        });
                    }
                });
        }
    });
}

fn lay_one(place: &mut ChildSpawnerCommands, sheet: &Sheet) {
    place
        .spawn((
            lay_out::printed(lay_out::upright(lay_out::file(6.0), HEIGHT), sheet.stock),
            PrintedStock {
                stock: sheet.stock,
                light: sheet.light,
            },
            Name::new(sheet.name.clone()),
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|paper| {
            let ink = match sheet.ink {
                Ink::Black => theme::PRINT,
                Ink::Red => theme::play(ColorToken::PrintRed),
            };
            let mut name = paper.spawn(ui::text(&sheet.name, 17.0, ink));
            name.insert(ObserverFontRole::Display);
            if let Some(names) = &sheet.names {
                name.insert(named::on_paper(names.clone()));
            }
            for (glyph, line) in &sheet.lines {
                paper.spawn(lay_out::rank(6.0)).with_children(|row| {
                    row.spawn(board::glyph(*glyph, 20.0));
                    row.spawn(lay_out::filling(lay_out::file(0.0)))
                        .with_child(ui::text(line, 13.0, theme::PRINT));
                });
            }
        });
}
