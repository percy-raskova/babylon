//! Agitation's readiness (PER-56; the Director's ruling: "readiness that later acts use").
//!
//! Readiness is a fading stock a hex and a target class. Agitating at a hex raises it there and, by a
//! smaller amount, at that hex's immediate H3 neighbours, and nowhere else (acceptance test T4). Every
//! period it fades. Organize and strike read it and spend it.

use super::{OrganizerChoice, OrganizerConfig, OrganizerError, OrganizerRefusal, OrganizerState};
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

/// The H3 resolution of the game's hex: the resolution an event's site is written at.
const SITE_RESOLUTION: u8 = 7;

/// The Designed terms of agitation (PER-56; the Director's ruling). Present only in a campaign whose
/// organizer may agitate.
///
/// The two cells are where the organization is: the hex of its workplace and the hex of its
/// neighbourhood. An act of agitation happens at one of them or at one of their immediate H3 neighbours.
/// It addresses the class the campaign's collection mandate names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerAgitationTerms {
    /// The H3 cell index of the hex the workplace stands in. Organize and strike read readiness here.
    pub workplace_cell: u64,
    /// The H3 cell index of the hex the organization's neighbourhood stands in.
    pub neighbourhood_cell: u64,
    /// The organizer-hours one act of agitation costs.
    pub agitation_hours: u64,
}

impl OrganizerAgitationTerms {
    /// Whether an act of agitation may happen at `site`: one of the two designed cells or an immediate
    /// H3 neighbour of one.
    #[must_use]
    pub fn is_legal_site(&self, site: u64) -> bool {
        let Ok(site) = H3CellId::try_from(site) else {
            return false;
        };
        [self.workplace_cell, self.neighbourhood_cell]
            .into_iter()
            .filter_map(|cell| H3CellId::try_from(cell).ok())
            .any(|cell| cell == site || cell.is_immediate_neighbour(site))
    }
}

/// What the organizer sees of agitation, present exactly where the campaign has agitation terms: the two
/// hexes, the hours one act costs, and the readiness the campaign's class holds at each hex.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerAgitationNotice {
    /// The H3 cell index of the workplace's hex.
    pub workplace_cell: u64,
    /// The H3 cell index of the neighbourhood's hex.
    pub neighbourhood_cell: u64,
    /// The organizer-hours one act of agitation costs.
    pub agitation_hours: u64,
    /// The units of readiness standing at the workplace's hex.
    pub workplace_readiness: u32,
    /// The units the next period's fade will leave at the workplace's hex: the most steps of pay a call
    /// put now may ask.
    pub workplace_readiness_after_fade: u32,
    /// The units of readiness standing at the neighbourhood's hex.
    pub neighbourhood_readiness: u32,
}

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

/// The class a campaign's agitation addresses: the class its collection mandate names. Absent where the
/// campaign has no agitation terms.
pub(super) fn target(config: &OrganizerConfig) -> Option<[u8; 32]> {
    config.agitation?;
    config
        .collection
        .as_ref()
        .map(|mandate| mandate.social_class_target)
}

/// The workplace hex and the class a later act reads readiness for. Absent where the campaign has no
/// agitation terms.
pub(super) fn workplace_stock(
    config: &OrganizerConfig,
) -> Result<Option<(H3CellId, [u8; 32])>, OrganizerError> {
    let (Some(terms), Some(target)) = (&config.agitation, target(config)) else {
        return Ok(None);
    };
    let cell =
        H3CellId::try_from(terms.workplace_cell).map_err(|_| OrganizerError::InvalidConfig)?;
    Ok(Some((cell, target)))
}

/// Check the Designed terms: two hexes of the game's resolution, hours an act costs, and a class to
/// address.
pub(super) fn validate_terms(config: &OrganizerConfig) -> Result<(), OrganizerError> {
    let Some(terms) = &config.agitation else {
        return Ok(());
    };
    let hex =
        |cell: u64| H3CellId::try_from(cell).is_ok_and(|cell| cell.resolution() == SITE_RESOLUTION);
    if !hex(terms.workplace_cell)
        || !hex(terms.neighbourhood_cell)
        || terms.agitation_hours == 0
        || target(config).is_none()
    {
        return Err(OrganizerError::InvalidConfig);
    }
    Ok(())
}

/// The opening book of a config with agitation terms: no readiness anywhere.
pub(super) fn opening_book(config: &OrganizerConfig) -> Option<AgitationBook> {
    config.agitation.map(|_| AgitationBook::default())
}

/// Check the book's own rows.
pub(super) fn validate_book_shape(state: &OrganizerState) -> Result<(), OrganizerError> {
    let Some(book) = &state.agitation else {
        return Ok(());
    };
    if book.rows.len() > super::contract::MAX_ORGANIZER_ROWS {
        return Err(OrganizerError::SizeLimit);
    }
    if !book.is_canonical() || (state.period == 0 && !book.rows.is_empty()) {
        return Err(OrganizerError::InvalidState);
    }
    Ok(())
}

/// Check that the state keeps a book exactly when the config has terms, and that every stock is of the
/// class this campaign addresses.
pub(super) fn validate_book_pair(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<(), OrganizerError> {
    match (target(config), &state.agitation) {
        (None, None) => Ok(()),
        (Some(target), Some(book)) if book.rows.iter().all(|row| row.target == target) => Ok(()),
        _ => Err(OrganizerError::InvalidState),
    }
}

/// What the organizer sees of agitation. Absent where the campaign has no agitation terms.
pub(super) fn notice(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<Option<OrganizerAgitationNotice>, OrganizerError> {
    let (Some(terms), Some((workplace, target)), Some(book)) = (
        &config.agitation,
        workplace_stock(config)?,
        &state.agitation,
    ) else {
        return Ok(None);
    };
    let neighbourhood =
        H3CellId::try_from(terms.neighbourhood_cell).map_err(|_| OrganizerError::InvalidConfig)?;
    let mut faded = book.clone();
    faded.fade();
    Ok(Some(OrganizerAgitationNotice {
        workplace_cell: terms.workplace_cell,
        neighbourhood_cell: terms.neighbourhood_cell,
        agitation_hours: terms.agitation_hours,
        workplace_readiness: book.units(workplace, target),
        workplace_readiness_after_fade: faded.units(workplace, target),
        neighbourhood_readiness: book.units(neighbourhood, target),
    }))
}

/// The refusal of an act of agitation: none where the campaign has no terms, and only at a legal site.
pub(super) fn refusal(
    config: &OrganizerConfig,
    choice: OrganizerChoice,
) -> Option<OrganizerRefusal> {
    let OrganizerChoice::Agitate { site } = choice else {
        return None;
    };
    match &config.agitation {
        None => Some(OrganizerRefusal::AgitationUnavailable),
        Some(terms) if !terms.is_legal_site(site) => Some(OrganizerRefusal::InvalidCommand),
        Some(_) => None,
    }
}

/// One period passes for the campaign's book, if it keeps one.
pub(super) fn fade(state: &mut OrganizerState) {
    if let Some(book) = &mut state.agitation {
        book.fade();
    }
}

/// The act of agitation `site` resolved: raise the campaign's readiness there and around it.
pub(super) fn hold(
    config: &OrganizerConfig,
    state: &mut OrganizerState,
    site: u64,
) -> Result<(), OrganizerError> {
    let (Some(target), Some(book)) = (target(config), &mut state.agitation) else {
        return Err(OrganizerError::InvalidCommitment);
    };
    let site = H3CellId::try_from(site).map_err(|_| OrganizerError::InvalidCommitment)?;
    book.agitate(site, target);
    Ok(())
}

/// Use one unit of the readiness the campaign's class holds at the workplace's hex. Returns whether a
/// unit stood there; a campaign without a book has none.
pub(super) fn spend_workplace_unit(
    config: &OrganizerConfig,
    state: &mut OrganizerState,
) -> Result<bool, OrganizerError> {
    let (Some((cell, target)), Some(book)) = (workplace_stock(config)?, &mut state.agitation)
    else {
        return Ok(false);
    };
    Ok(book.spend(cell, target, 1))
}

/// Strike reads readiness (PER-56; the Director's ruling): where the campaign has agitation terms, a
/// call needs a unit of readiness at the workplace's hex for each step of pay it asks.
///
/// A call resolves in the next period, after that period's fade, so the stock is read as that fade
/// will leave it: a call that is admitted always finds the units it spends. A campaign without
/// terms is not gated.
pub(super) fn call_refusal(
    config: &OrganizerConfig,
    state: &OrganizerState,
    asked_steps: u16,
) -> Option<OrganizerRefusal> {
    let (Ok(Some((cell, target))), Some(book)) = (workplace_stock(config), &state.agitation) else {
        return None;
    };
    let mut standing = book.clone();
    standing.fade();
    (standing.units(cell, target) < u32::from(asked_steps))
        .then_some(OrganizerRefusal::ReadinessShort)
}

/// The call resolved: it uses a unit of the workplace's readiness for each step it asks. A campaign
/// without terms spends nothing.
pub(super) fn spend_for_call(
    config: &OrganizerConfig,
    state: &mut OrganizerState,
    asked_steps: u16,
) -> Result<(), OrganizerError> {
    let (Some((cell, target)), Some(book)) = (workplace_stock(config)?, &mut state.agitation)
    else {
        return Ok(());
    };
    if book.spend(cell, target, u32::from(asked_steps)) {
        Ok(())
    } else {
        // Admission read the stock as this period's fade left it, so a shortage is a changed input.
        Err(OrganizerError::InvalidCommitment)
    }
}
