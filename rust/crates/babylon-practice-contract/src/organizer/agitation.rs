//! Agitation's readiness (PER-56; the Director's ruling: "readiness that later acts use").
//!
//! Readiness is a fading stock a hex and a target class. Agitating at a hex raises it there and, by a
//! smaller amount, at that hex's immediate H3 neighbours, and nowhere else (acceptance test T4). Every
//! period it fades. Organize and strike read it and spend it.

use babylon_kernel::H3CellId;
use serde::{Deserialize, Serialize};

/// Designed number: the units of readiness one act of agitation raises at its own hex.
pub const AGITATION_SITE_UNITS: u32 = 4;

/// Designed number: the units of readiness one act of agitation raises at each immediate H3 neighbour of
/// its hex. It is smaller than [`AGITATION_SITE_UNITS`], so agitation is strongest where it happens.
pub const AGITATION_NEIGHBOUR_UNITS: u32 = 1;

/// Designed number: each period a stock loses one part in this many of its units, and never less than one
/// unit, so every stock fades out unless agitation renews it.
pub const AGITATION_FADE_DIVISOR: u32 = 4;

/// Designed number: the most units of readiness one hex holds for one target class. Agitation past it adds
/// nothing.
pub const AGITATION_READINESS_CAP: u32 = 16;

/// The readiness of one target class at one hex.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadinessRow {
    /// The H3 cell index of the hex.
    pub cell: u64,
    /// The identity of the class the agitation addressed.
    pub target: [u8; 32],
    /// The units of readiness standing, from 1 to [`AGITATION_READINESS_CAP`].
    pub units: u32,
}

/// The readiness agitation has raised and later acts have not yet used, in `(cell, target)` order. A row
/// that reaches zero is dropped, so an empty book is the only spelling of no readiness.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgitationBook {
    rows: Vec<ReadinessRow>,
}

impl AgitationBook {
    /// The rows, in `(cell, target)` order.
    #[must_use]
    pub fn rows(&self) -> &[ReadinessRow] {
        &self.rows
    }

    /// The units of readiness `target` holds at `cell`; zero where no row stands.
    #[must_use]
    pub fn units(&self, cell: H3CellId, target: [u8; 32]) -> u32 {
        self.position(cell.as_u64(), target)
            .map_or(0, |index| self.rows[index].units)
    }

    /// Whether the book is in its one spelling: every cell a valid H3 cell, every row within 1 and the
    /// cap, and the rows in strictly increasing `(cell, target)` order.
    #[must_use]
    pub fn is_canonical(&self) -> bool {
        self.rows.iter().all(|row| {
            H3CellId::try_from(row.cell).is_ok()
                && row.units >= 1
                && row.units <= AGITATION_READINESS_CAP
        }) && self
            .rows
            .windows(2)
            .all(|pair| (pair[0].cell, pair[0].target) < (pair[1].cell, pair[1].target))
    }

    /// One period passes: each stock loses one part in [`AGITATION_FADE_DIVISOR`] of its units, at least
    /// one unit, and a stock that reaches zero is dropped.
    pub fn fade(&mut self) {
        for row in &mut self.rows {
            let lost = (row.units / AGITATION_FADE_DIVISOR).max(1);
            row.units = row.units.saturating_sub(lost);
        }
        self.rows.retain(|row| row.units > 0);
    }

    /// One act of agitation at `site` addressed to `target`: [`AGITATION_SITE_UNITS`] at the site and
    /// [`AGITATION_NEIGHBOUR_UNITS`] at each of its immediate H3 neighbours, each stock saturating at
    /// [`AGITATION_READINESS_CAP`]. No other hex changes.
    pub fn agitate(&mut self, site: H3CellId, target: [u8; 32]) {
        self.raise(site.as_u64(), target, AGITATION_SITE_UNITS);
        for neighbour in site.immediate_neighbours().iter() {
            self.raise(neighbour.as_u64(), target, AGITATION_NEIGHBOUR_UNITS);
        }
    }

    /// Use `units` of the readiness `target` holds at `cell`. Returns whether the stock held that much;
    /// a stock that does not is left as it was.
    #[must_use]
    pub fn spend(&mut self, cell: H3CellId, target: [u8; 32], units: u32) -> bool {
        let Some(index) = self.position(cell.as_u64(), target) else {
            return units == 0;
        };
        let Some(left) = self.rows[index].units.checked_sub(units) else {
            return false;
        };
        if left == 0 {
            self.rows.remove(index);
        } else {
            self.rows[index].units = left;
        }
        true
    }

    fn position(&self, cell: u64, target: [u8; 32]) -> Option<usize> {
        self.rows
            .binary_search_by_key(&(cell, target), |row| (row.cell, row.target))
            .ok()
    }

    fn raise(&mut self, cell: u64, target: [u8; 32], units: u32) {
        match self
            .rows
            .binary_search_by_key(&(cell, target), |row| (row.cell, row.target))
        {
            Ok(index) => {
                let row = &mut self.rows[index];
                row.units = row.units.saturating_add(units).min(AGITATION_READINESS_CAP);
            }
            Err(index) => self.rows.insert(
                index,
                ReadinessRow {
                    cell,
                    target,
                    units: units.min(AGITATION_READINESS_CAP),
                },
            ),
        }
    }
}
