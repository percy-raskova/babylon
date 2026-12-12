//! The class layer's recorded-labor ledger between periods (ADR342; PER-412).
//!
//! A world that carries the class hypergraph keeps, in this section of its register, what the class reading
//! needs from every period before the one it reads:
//!
//! - the book: the hours held in each stock of the state, opened once at the campaign's opening at the hours
//!   its catalog recipe takes (`RecipeHours::opening_book`) and then carried by the recorded-labor ledger
//!   from period to period;
//! - the purses: each household's money by kind and the money set aside for its open orders, opened once,
//!   so money paid as wages keeps its kind after the period it was paid in;
//! - the windows: for each household, the last `WINDOW_PERIODS` periods of the hours that came back to it
//!   through wages and of the wages it was paid.
//!
//! The book's positions are the positions of the register's own state (`positions_of`), so its frame
//! carries no node keys: only each position's hours and whether they rest on the opening's estimate, in the
//! positions' order. A restart rebuilds the keys from the state and refuses a count that differs.

use super::MaterialWorldError;
use crate::profit_rate::RecipeHours;
use babylon_material_circuit::{
    FinalDemandPrincipalId, MaterialCatalog, MaterialCircuitState, OutboundOrderId,
};
use babylon_recorded_labor::{
    self as labor, Book, LaborBasis, Mix, Position, Purses, RecordedLaborError,
};
use std::collections::BTreeMap;

/// The domain that leads the section's frame in the register.
pub(super) const CLASS_HOURS_FRAME_DOMAIN: &[u8] =
    b"babylon.material-world-register.class-hours.v1\0";

/// The periods a household's window keeps: thirteen four-week periods, one year.
///
/// Designed (the Director's ruling of 2026-12-12, card 13:02Z): the class reading compares a workforce
/// cell's wages of the period with the hours each dollar of the household's wages brought back over the
/// trailing year, so one period's purchases out of money paid earlier do not decide its class.
pub const WINDOW_PERIODS: usize = 13;

/// Closed refusals of the class-hours section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassHoursError {
    /// The recipes would not solve, or the opening would not value (`RecipeHoursError`; its detail is left
    /// out so the register's error stays small).
    Recipes,
    /// The book is not the state's positions, or the ledger refused.
    Ledger(RecordedLaborError),
    /// The purses do not match the households' money in the state.
    Purses,
    /// A window is empty, longer than `WINDOW_PERIODS`, or opens with a slice of nothing.
    Window,
    /// A figure left the range of the arithmetic.
    Arithmetic,
    /// The ledger could not follow a period (`crate::class_wage_hours::read_carried`).
    Reading,
    /// The register was read from its stored form, which names the ledger's frame by its length and
    /// SHA-256 only: a period older than the last two keeps no ledger, so its register can be read but
    /// not followed or bound again.
    NotKept,
}

/// One household's period in its window: the micro-hours that reached it paid with wages (the
/// ledger's `Claim::Work` hours) and the micro-dollars of wages it was paid, by any employer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WageSlice {
    /// Micro-hours back through wages.
    pub back_work: u128,
    /// Micro-dollars of wages paid.
    pub wages: u128,
}

impl WageSlice {
    /// Whether the period brought the household neither hours back nor wages.
    #[must_use]
    pub const fn is_zero(&self) -> bool {
        self.back_work == 0 && self.wages == 0
    }

    /// The sum of two slices.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub fn plus(self, other: Self) -> Result<Self, ClassHoursError> {
        Ok(Self {
            back_work: self
                .back_work
                .checked_add(other.back_work)
                .ok_or(ClassHoursError::Arithmetic)?,
            wages: self
                .wages
                .checked_add(other.wages)
                .ok_or(ClassHoursError::Arithmetic)?,
        })
    }
}

/// One household's trailing periods, oldest first: at most `WINDOW_PERIODS`, the oldest not zero.
///
/// A period of nothing before the first that brought anything changes no sum and no aging, so the window
/// starts at its first slice that is not zero; a window of only zeros is dropped. Each form has one window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WageWindow {
    slices: Vec<WageSlice>,
}

impl WageWindow {
    /// A window of `slices`, oldest first.
    ///
    /// # Errors
    /// `Window` for no slice, more than `WINDOW_PERIODS`, or an oldest slice of nothing.
    pub fn try_new(slices: Vec<WageSlice>) -> Result<Self, ClassHoursError> {
        if slices.len() > WINDOW_PERIODS || slices.first().is_none_or(WageSlice::is_zero) {
            return Err(ClassHoursError::Window);
        }
        Ok(Self { slices })
    }

    /// The slices, oldest first.
    #[must_use]
    pub fn slices(&self) -> &[WageSlice] {
        &self.slices
    }

    /// The window's hours back through wages and its wages.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub fn totals(&self) -> Result<WageSlice, ClassHoursError> {
        self.slices
            .iter()
            .try_fold(WageSlice::default(), |sum, slice| sum.plus(*slice))
    }
}

/// Every household's window, by principal.
pub type WageWindows = BTreeMap<FinalDemandPrincipalId, WageWindow>;

/// The windows one period later: every household with a window or with a slice of this period gets the
/// period's slice, a household absent from `period` a slice of nothing, so every window ages. A window keeps
/// its last `WINDOW_PERIODS` slices from its first that is not zero, and a window of nothing is dropped.
///
/// # Errors
/// `Window` only where a window would break its own form, which aging a well-formed window cannot.
pub fn age_windows(
    windows: &WageWindows,
    period: &BTreeMap<FinalDemandPrincipalId, WageSlice>,
) -> Result<WageWindows, ClassHoursError> {
    let mut next = WageWindows::new();
    let principals = windows
        .keys()
        .chain(period.keys())
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    for principal in principals {
        let mut slices = windows
            .get(&principal)
            .map(|window| window.slices.clone())
            .unwrap_or_default();
        slices.push(period.get(&principal).copied().unwrap_or_default());
        if slices.len() > WINDOW_PERIODS {
            slices.remove(0);
        }
        let Some(first) = slices.iter().position(|slice| !slice.is_zero()) else {
            continue;
        };
        next.insert(principal, WageWindow::try_new(slices.split_off(first))?);
    }
    Ok(next)
}

/// What the class layer carries between periods: the book, the purses and the windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassHoursRegister {
    book: Book,
    purses: Purses,
    windows: WageWindows,
}

impl ClassHoursRegister {
    /// The section of a campaign's opening: the opening's stock valued at its recipe hours, every household's
    /// money of no recorded kind, and no window.
    ///
    /// # Errors
    /// `Recipes` when the recipes do not solve or the opening does not value; `Purses` when the opening keeps
    /// no money book.
    pub fn open(
        catalog: &MaterialCatalog,
        opening: &MaterialCircuitState,
    ) -> Result<Self, ClassHoursError> {
        let recipes =
            RecipeHours::of_catalog(catalog, opening).map_err(|_| ClassHoursError::Recipes)?;
        let (book, _) = recipes
            .opening_book(catalog, opening)
            .map_err(|_| ClassHoursError::Recipes)?;
        let purses = Purses::open(opening).map_err(|_| ClassHoursError::Purses)?;
        Ok(Self {
            book,
            purses,
            windows: WageWindows::new(),
        })
    }

    /// A section from its parts; the register admits it only against its own state.
    #[must_use]
    pub const fn from_parts(book: Book, purses: Purses, windows: WageWindows) -> Self {
        Self {
            book,
            purses,
            windows,
        }
    }

    /// The hours held in each stock of the state.
    #[must_use]
    pub const fn book(&self) -> &Book {
        &self.book
    }

    /// Each household's money by kind.
    #[must_use]
    pub const fn purses(&self) -> &Purses {
        &self.purses
    }

    /// Each household's trailing periods.
    #[must_use]
    pub const fn windows(&self) -> &WageWindows {
        &self.windows
    }
}

/// The section's frame: its domain; the book's count, then each position's micro-hours (u128) and whether
/// they rest on the opening's estimate (one byte, 0 or 1), in the order of the state's positions; the purses'
/// count, then each household's principal and its four kinds (i128 each, in the order of `Claim::ALL`); the
/// reserves' count, then each order (its tag and id), the household that set it aside and its four kinds; the
/// windows' count, then each household's principal, its slices' count (one byte) and each slice's micro-hours
/// back and micro-dollars of wages (u128 each), oldest first. Every number is big-endian.
///
/// # Errors
/// `ClassHours(Ledger)` when the book is not the state's positions; `ClassHours(Purses)` when the purses are
/// not the households' money in the state; `ClassHours(Window)`; `Arithmetic`.
pub(super) fn encode(
    register: &ClassHoursRegister,
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<Vec<u8>, MaterialWorldError> {
    let refused = MaterialWorldError::ClassHours;
    let positions =
        labor::positions_of(catalog, state).map_err(|e| refused(ClassHoursError::Ledger(e)))?;
    if positions.len() != register.book.len()
        || !positions
            .iter()
            .zip(&register.book)
            .all(|((node, quantity), (held, row))| node == held && *quantity == row.quantity)
    {
        return Err(refused(ClassHoursError::Ledger(
            RecordedLaborError::OpeningPositionMismatch,
        )));
    }
    register
        .purses
        .check(state)
        .map_err(|_| refused(ClassHoursError::Purses))?;
    let mut out = CLASS_HOURS_FRAME_DOMAIN.to_vec();
    put_count(&mut out, register.book.len())?;
    for row in register.book.values() {
        out.extend_from_slice(&row.basis.recorded_micro_hours.to_be_bytes());
        out.push(u8::from(row.basis.unknown_opening));
    }
    put_count(&mut out, register.purses.cash().len())?;
    for (principal, mix) in register.purses.cash() {
        out.extend_from_slice(&principal.as_bytes());
        put_mix(&mut out, *mix);
    }
    put_count(&mut out, register.purses.reserves().len())?;
    for (order, (principal, mix)) in register.purses.reserves() {
        let (tag, id) = super::basis_receipt::order_parts(*order);
        out.push(tag);
        out.extend_from_slice(&id.as_bytes());
        out.extend_from_slice(&principal.as_bytes());
        put_mix(&mut out, *mix);
    }
    put_count(&mut out, register.windows.len())?;
    for (principal, window) in &register.windows {
        WageWindow::try_new(window.slices.clone()).map_err(refused)?;
        out.extend_from_slice(&principal.as_bytes());
        out.push(u8::try_from(window.slices.len()).map_err(|_| MaterialWorldError::Wire)?);
        for slice in &window.slices {
            out.extend_from_slice(&slice.back_work.to_be_bytes());
            out.extend_from_slice(&slice.wages.to_be_bytes());
        }
    }
    Ok(out)
}

/// Read the section's frame back against the register's own state; only the frame `encode` writes reads.
///
/// # Errors
/// `Wire` for truncated, trailing or noncanonical bytes, a count of positions other than the state's, a flag
/// other than 0 or 1, or a kind below zero; as `encode`.
pub(super) fn decode(
    bytes: &[u8],
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<ClassHoursRegister, MaterialWorldError> {
    let mut reader = Reader {
        rest: bytes
            .strip_prefix(CLASS_HOURS_FRAME_DOMAIN)
            .ok_or(MaterialWorldError::Wire)?,
    };
    let positions = labor::positions_of(catalog, state)
        .map_err(|e| MaterialWorldError::ClassHours(ClassHoursError::Ledger(e)))?;
    if reader.count(17)? != positions.len() {
        return Err(MaterialWorldError::Wire);
    }
    let mut book = Book::new();
    for (node, quantity) in positions {
        let recorded_micro_hours = u128::from_be_bytes(reader.take()?);
        let unknown_opening = match reader.byte()? {
            0 => false,
            1 => true,
            _ => return Err(MaterialWorldError::Wire),
        };
        book.insert(
            node,
            Position {
                quantity,
                basis: LaborBasis {
                    recorded_micro_hours,
                    unknown_opening,
                },
            },
        );
    }
    let mut cash = BTreeMap::new();
    for _ in 0..reader.count(96)? {
        let principal = FinalDemandPrincipalId::from_bytes(reader.take()?);
        cash.insert(principal, reader.mix()?);
    }
    let mut reserves = BTreeMap::new();
    for _ in 0..reader.count(129)? {
        let tag = reader.byte()?;
        let order: OutboundOrderId = super::basis_receipt::order(tag, reader.take()?)?;
        let principal = FinalDemandPrincipalId::from_bytes(reader.take()?);
        reserves.insert(order, (principal, reader.mix()?));
    }
    let mut windows = WageWindows::new();
    for _ in 0..reader.count(33)? {
        let principal = FinalDemandPrincipalId::from_bytes(reader.take()?);
        let count = usize::from(reader.byte()?);
        let mut slices = Vec::with_capacity(count.min(WINDOW_PERIODS));
        for _ in 0..count {
            slices.push(WageSlice {
                back_work: u128::from_be_bytes(reader.take()?),
                wages: u128::from_be_bytes(reader.take()?),
            });
        }
        let window = WageWindow::try_new(slices).map_err(|_| MaterialWorldError::Wire)?;
        windows.insert(principal, window);
    }
    if !reader.rest.is_empty() {
        return Err(MaterialWorldError::Wire);
    }
    let register =
        ClassHoursRegister::from_parts(book, Purses::from_parts(cash, reserves), windows);
    if encode(&register, catalog, state)? != bytes {
        return Err(MaterialWorldError::Wire);
    }
    Ok(register)
}

fn put_count(out: &mut Vec<u8>, count: usize) -> Result<(), MaterialWorldError> {
    let count = u64::try_from(count).map_err(|_| MaterialWorldError::Arithmetic)?;
    out.extend_from_slice(&count.to_be_bytes());
    Ok(())
}

fn put_mix(out: &mut Vec<u8>, mix: Mix) {
    for amount in mix.amounts() {
        out.extend_from_slice(&amount.to_be_bytes());
    }
}

/// The unread rest of the section's frame.
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn slice(&mut self, length: usize) -> Result<&'a [u8], MaterialWorldError> {
        let (head, rest) = self
            .rest
            .split_at_checked(length)
            .ok_or(MaterialWorldError::Wire)?;
        self.rest = rest;
        Ok(head)
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], MaterialWorldError> {
        self.slice(N)?
            .try_into()
            .map_err(|_| MaterialWorldError::Wire)
    }

    fn byte(&mut self) -> Result<u8, MaterialWorldError> {
        Ok(self.take::<1>()?[0])
    }

    fn mix(&mut self) -> Result<Mix, MaterialWorldError> {
        let mut amounts = [0_i128; 4];
        for amount in &mut amounts {
            *amount = i128::from_be_bytes(self.take()?);
        }
        Mix::from_amounts(amounts).map_err(|_| MaterialWorldError::Wire)
    }

    /// A count of rows of at least `row_bytes` each, refused where the rest cannot hold them.
    fn count(&mut self, row_bytes: usize) -> Result<usize, MaterialWorldError> {
        let count = usize::try_from(u64::from_be_bytes(self.take()?))
            .map_err(|_| MaterialWorldError::Wire)?;
        if count
            .checked_mul(row_bytes)
            .is_none_or(|bytes| bytes > self.rest.len())
        {
            return Err(MaterialWorldError::Wire);
        }
        Ok(count)
    }
}
