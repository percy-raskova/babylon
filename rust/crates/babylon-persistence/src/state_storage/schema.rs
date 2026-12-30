//! Source-model framing for every current material-circuit state branch. Every
//! variable row is parsed and bounded before its raw or closed variant storage
//! encoding is chosen. The circuit's own published constants own the domain and
//! schema version, and `tests.rs` holds the walker to every version the circuit
//! decodes, so a wire bump cannot leave this walker behind.
use super::{StorageError, MAX_BYTES};
use crate::state_storage::{debt, layout, market, tail};
use babylon_material_circuit::{
    MATERIAL_CIRCUIT_BILLS_STATE_SCHEMA_VERSION as BILLS,
    MATERIAL_CIRCUIT_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION as BILLS_TECHNIQUES,
    MATERIAL_CIRCUIT_LIFECYCLE_BILLS_STATE_SCHEMA_VERSION as LIFECYCLE_BILLS,
    MATERIAL_CIRCUIT_LIFECYCLE_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION as LIFECYCLE_BILLS_TECHNIQUES,
    MATERIAL_CIRCUIT_LIFECYCLE_PUBLIC_PROGRAMS_STATE_SCHEMA_VERSION as LIFECYCLE_PROGRAMS,
    MATERIAL_CIRCUIT_LIFECYCLE_PUBLIC_PROGRAMS_TECHNIQUES_STATE_SCHEMA_VERSION as LIFECYCLE_PROGRAMS_TECHNIQUES,
    MATERIAL_CIRCUIT_LIFECYCLE_STATE_SCHEMA_VERSION as LIFECYCLE,
    MATERIAL_CIRCUIT_LIFECYCLE_TECHNIQUES_STATE_SCHEMA_VERSION as LIFECYCLE_TECHNIQUES,
    MATERIAL_CIRCUIT_PUBLIC_PROGRAMS_STATE_SCHEMA_VERSION as PROGRAMS,
    MATERIAL_CIRCUIT_PUBLIC_PROGRAMS_TECHNIQUES_STATE_SCHEMA_VERSION as PROGRAMS_TECHNIQUES,
    MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION as TECHNIQUES,
};

pub(super) const REGISTER_DOMAIN: &[u8] = b"babylon.material-world-register.v7\0";
/// A register with a county review section.
const COUNTY_REGISTER_DOMAIN: &[u8] = b"babylon.material-world-register.v9\0";
/// The domain of the county review frame.
const COUNTY_FRAME_DOMAIN: &[u8] = b"babylon.material-world-register.county-review.v1\0";
/// A register with the pay fight's section (ADR323).
const PAY_FIGHT_REGISTER_DOMAIN: &[u8] = b"babylon.material-world-register.pf\0";
/// The domain of the pay fight's frame: the book and the next period's orders.
const PAY_FIGHT_FRAME_DOMAIN: &[u8] = b"babylon.material-world-register.pay-fight.v1\0";
/// A version 11 register with class memory (PER-412, ADR425).
const CLASS_HOURS_REGISTER_DOMAIN: &[u8] = b"babylon.material-world-register.ch\0";
/// The v2 frame holds household group and workplace memory.
const CLASS_HOURS_FRAME_DOMAIN: &[u8] = b"babylon.material-world-register.class-hours.v2\0";
/// The stored form names the class-hours frame by its length and SHA-256.
const CLASS_HOURS_REFERENCE_DOMAIN: &[u8] =
    babylon_tick::material_world::CLASS_HOURS_REFERENCE_DOMAIN;
const STATE_DOMAIN: &[u8] = babylon_material_circuit::MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES;
const STATE_VERSION: u16 = babylon_material_circuit::MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION;
/// The first version of a state with public debt books (ADR362).
const FIRST_WITH_BOOKS: u16 =
    babylon_material_circuit::MATERIAL_CIRCUIT_FIRST_DEBT_STATE_SCHEMA_VERSION;
/// What a share market adds to the version of a state.
const MARKET_ADDS: u16 =
    babylon_material_circuit::MATERIAL_CIRCUIT_SHARE_MARKET_STATE_SCHEMA_VERSIONS;
#[derive(Clone, Debug)]
pub(super) struct Section {
    pub id: u16,
    pub start: usize,
    pub end: usize,
    pub count: Option<usize>,
}
impl Section {
    pub fn raw<'a>(&self, bytes: &'a [u8]) -> &'a [u8] {
        &bytes[self.start..self.end]
    }
}
pub(super) struct Cursor<'a> {
    pub bytes: &'a [u8],
    pub pos: usize,
    pub end: usize,
}
impl<'a> Cursor<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            end: bytes.len(),
        }
    }
    pub fn take(&mut self, size: usize) -> Result<&'a [u8], StorageError> {
        let end = self.pos.checked_add(size).ok_or(StorageError::Bounds)?;
        if end > self.end {
            return Err(StorageError::Framing);
        }
        let value = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(value)
    }
    pub fn number(&mut self, size: usize) -> Result<usize, StorageError> {
        if size > 8 {
            return Err(StorageError::Bounds);
        }
        let mut value = 0_u64;
        for byte in self.take(size)? {
            value = (value << 8) | u64::from(*byte);
        }
        usize::try_from(value).map_err(|_| StorageError::Bounds)
    }
    pub fn tag(&mut self, allowed: &[u8]) -> Result<u8, StorageError> {
        let tag = self.take(1)?[0];
        if !allowed.contains(&tag) {
            return Err(StorageError::Framing);
        }
        Ok(tag)
    }
    pub fn expect(&mut self, value: &[u8]) -> Result<(), StorageError> {
        if self.take(value.len())? != value {
            return Err(StorageError::Version);
        }
        Ok(())
    }
    pub fn done(&self) -> Result<(), StorageError> {
        if self.pos == self.end {
            Ok(())
        } else {
            Err(StorageError::Trailing)
        }
    }
}
struct StateParser<'a> {
    cursor: Cursor<'a>,
    sections: Vec<Section>,
}
impl StateParser<'_> {
    fn record(&mut self, id: u16, start: usize, count: Option<usize>) {
        self.sections.push(Section {
            id,
            start,
            end: self.cursor.pos,
            count,
        });
    }
    fn rows(&mut self, id: u16) -> Result<(), StorageError> {
        let shape = layout::layout(id).ok_or(StorageError::Layout)?;
        let start = self.cursor.pos;
        let count = self.cursor.number(4)?;
        if count > shape.maximum {
            return Err(StorageError::Count);
        }
        self.cursor
            .take(count.checked_mul(shape.width).ok_or(StorageError::Bounds)?)?;
        self.record(id, start, Some(count));
        Ok(())
    }
    fn variable(
        &mut self,
        id: u16,
        row: fn(&mut Cursor<'_>) -> Result<(), StorageError>,
    ) -> Result<(), StorageError> {
        let start = self.cursor.pos;
        let count = self.cursor.number(4)?;
        // The circuit's general bound, by its name: a copied number falls behind when the circuit raises it.
        if count > babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS {
            return Err(StorageError::Count);
        }
        for _ in 0..count {
            row(&mut self.cursor)?;
        }
        self.record(id, start, Some(count));
        Ok(())
    }
    fn branch(&mut self, id: u16) -> Result<bool, StorageError> {
        let start = self.cursor.pos;
        let tag = self.cursor.tag(&[0, 1])?;
        self.record(id, start, None);
        Ok(tag == 1)
    }
    fn recurring(&mut self) -> Result<(), StorageError> {
        let start = self.cursor.pos;
        let present = self.cursor.tag(&[0, 1])?;
        if present == 1 {
            self.cursor.take(16)?;
        }
        self.record(29, start, None);
        if present == 1 {
            for id in [30, 31, 33] {
                self.rows(id)?;
            }
            self.variable(34, offer)?;
            for id in 35..=37 {
                self.rows(id)?;
            }
        }
        Ok(())
    }
    /// The public programs' tail, kept whole. The rules repeat the count of the public budgets.
    fn public_tail(&mut self) -> Result<(), StorageError> {
        let budgets = self
            .sections
            .iter()
            .rev()
            .find(|section| section.id == 48)
            .and_then(|section| section.count)
            .ok_or(StorageError::Framing)?;
        let start = self.cursor.pos;
        tail::walk(&mut self.cursor, budgets)?;
        self.record(tail::SECTION, start, None);
        Ok(())
    }
    fn accounting(
        &mut self,
        lifecycle: bool,
        extended: bool,
        billed: bool,
    ) -> Result<(), StorageError> {
        if !self.branch(23)? {
            if lifecycle || extended || billed {
                return Err(StorageError::Framing);
            }
            return Ok(());
        }
        for id in 24..=28 {
            self.rows(id)?;
        }
        self.recurring()?;
        for id in 39..=50 {
            self.rows(id)?;
        }
        if extended {
            self.public_tail()?;
        }
        if billed {
            self.rows(layout::BILLS_SECTION)?;
        }
        let start = self.cursor.pos;
        let time = self.cursor.tag(if lifecycle { &[2] } else { &[0, 1] })?;
        self.record(51, start, None);
        if time > 0 {
            self.rows(53)?;
            self.rows(54)?;
        }
        if time == 2 {
            let start = self.cursor.pos;
            lifecycle_section(&mut self.cursor)?;
            self.record(74, start, None);
        }
        self.rows(71)?;
        Ok(())
    }
    fn state(&mut self, tick: usize) -> Result<(), StorageError> {
        let start = self.cursor.pos;
        self.cursor.expect(STATE_DOMAIN)?;
        // The domain is NUL-terminated and followed by the published version.
        self.cursor.expect(&[0])?;
        let version = self.cursor.number(2)?;
        let Carried {
            lifecycle,
            extended,
            billed,
            techniques,
            books,
            sizes,
            rooms,
            years,
            market,
        } = versions(version)?;
        // The admitting catalog digest authenticates the definitions this frame
        // was encoded against; the definitions themselves live in the catalog.
        self.cursor.take(32)?;
        if self.cursor.number(8)? != tick.checked_add(1).ok_or(StorageError::Bounds)? {
            return Err(StorageError::Framing);
        }
        self.record(1, start, None);
        self.rows(66)?;
        self.rows(67)?;
        for id in 9..=11 {
            self.rows(id)?;
        }
        self.rows(13)?;
        for id in 14..=17 {
            self.rows(id)?;
        }
        for id in 20..=21 {
            self.rows(id)?;
        }
        let start = self.cursor.pos;
        if self.cursor.tag(&[0, 1])? == 1 {
            self.cursor.take(16)?;
        }
        self.record(22, start, None);
        self.rows(60)?;
        self.rows(61)?;
        self.rows(65)?;
        self.accounting(lifecycle, extended, billed)?;
        if techniques {
            self.rows(layout::TECHNIQUES)?;
            self.rows(layout::FRONTIERS)?;
            self.rows(layout::GROUNDS)?;
        }
        if books {
            let start = self.cursor.pos;
            debt::walk(&mut self.cursor)?;
            self.record(debt::SECTION, start, None);
        }
        if sizes {
            self.rows(layout::SIZES)?;
        }
        if rooms {
            self.rows(layout::ROOMS)?;
        }
        if years {
            self.rows(layout::YEARS)?;
        }
        if market {
            let start = self.cursor.pos;
            market::walk(&mut self.cursor)?;
            self.record(market::SECTION, start, None);
        }
        self.cursor.done()
    }
}
/// What a state of a version carries past its base fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one optional part of the state, and together they name its version"
)]
pub(super) struct Carried {
    /// The lifecycle section.
    pub lifecycle: bool,
    /// The public programs' tail.
    pub extended: bool,
    /// The bills between businesses, after the public programs' tail.
    pub billed: bool,
    /// The rows of the processes' techniques, of the industries' frontiers and of the processes' grounds.
    pub techniques: bool,
    /// The public debt books (ADR362), after the rows.
    pub books: bool,
    /// The machines the businesses mean to have (ADR463), after the books.
    pub sizes: bool,
    /// The rooms of the processes that have begun a site (D261230-a-new-site-takes-time), after the sizes.
    pub rooms: bool,
    /// The last year's plans of the processes a machine is reckoned over a year for
    /// (D261230-a-machine-is-reckoned-over-a-year), the state's last rows.
    pub years: bool,
    /// The share market (D261225-every-company-has-a-share-price), the state's last tail.
    pub market: bool,
}

/// The last version of a state with public debt books and without the sizes the businesses mean to have (ADR463).
const LAST_WITH_BOOKS: u16 = LIFECYCLE_BILLS_TECHNIQUES + 12;
/// What a version with the sizes adds to the same version without them.
const WITH_SIZES: u16 = babylon_material_circuit::MATERIAL_CIRCUIT_SIZES_STATE_SCHEMA_VERSIONS;
/// What a version with the sizes and the rooms adds to the same version without them.
const WITH_ROOMS: u16 = babylon_material_circuit::MATERIAL_CIRCUIT_ROOMS_STATE_SCHEMA_VERSIONS;
/// What a version with the sizes, the rooms and the last year's plans adds to the same version without them.
const WITH_YEARS: u16 = babylon_material_circuit::MATERIAL_CIRCUIT_YEARS_STATE_SCHEMA_VERSIONS;

/// The versions without public debt books, in rising order. The circuit numbers their versions with the books in
/// this order, from `MATERIAL_CIRCUIT_FIRST_DEBT_STATE_SCHEMA_VERSION` on (ADR362): 22 becomes 35, and 34
/// becomes 46.
const WITHOUT_BOOKS: [u16; 12] = [
    STATE_VERSION,
    LIFECYCLE,
    PROGRAMS,
    LIFECYCLE_PROGRAMS,
    BILLS,
    LIFECYCLE_BILLS,
    TECHNIQUES,
    LIFECYCLE_TECHNIQUES,
    PROGRAMS_TECHNIQUES,
    LIFECYCLE_PROGRAMS_TECHNIQUES,
    BILLS_TECHNIQUES,
    LIFECYCLE_BILLS_TECHNIQUES,
];

// A version put out of its order above, or one that reaches the first version with books, does not build.
const _: () = {
    let mut at = 1;
    while at < WITHOUT_BOOKS.len() {
        assert!(WITHOUT_BOOKS[at - 1] < WITHOUT_BOOKS[at]);
        at += 1;
    }
    assert!(WITHOUT_BOOKS[WITHOUT_BOOKS.len() - 1] < FIRST_WITH_BOOKS);
};

/// What a state of this version carries: the lifecycle section, the public programs' tail, the bills, the rows of
/// the processes' techniques, the public debt books, the sizes the businesses mean to have, the rooms
/// of their sites, their last year's plans and the share market. A version the circuit
/// does not write is refused.
pub(super) fn versions(version: usize) -> Result<Carried, StorageError> {
    let version = u16::try_from(version).map_err(|_| StorageError::Version)?;
    let (version, market) = version
        .checked_sub(MARKET_ADDS)
        .map_or((version, false), |without| (without, true));
    // A version past the last with books is one of the versions before it, with the sizes (ADR463).
    // One past the last of those has the rooms as well, and one past the last with the rooms the plans.
    let (version, sizes, rooms, years) = if version > LAST_WITH_BOOKS + WITH_ROOMS {
        (version - WITH_YEARS, true, true, true)
    } else if version > LAST_WITH_BOOKS + WITH_SIZES {
        (version - WITH_ROOMS, true, true, false)
    } else if version > LAST_WITH_BOOKS {
        (version - WITH_SIZES, true, false, false)
    } else {
        (version, false, false, false)
    };
    // A version from the first with books on is the version without them at the same place in the order.
    let (without_books, books) = match version.checked_sub(FIRST_WITH_BOOKS) {
        Some(at) => (
            *WITHOUT_BOOKS
                .get(usize::from(at))
                .ok_or(StorageError::Version)?,
            true,
        ),
        None => (version, false),
    };
    let (lifecycle, extended, billed, techniques) = match without_books {
        STATE_VERSION => (false, false, false, false),
        LIFECYCLE => (true, false, false, false),
        PROGRAMS => (false, true, false, false),
        LIFECYCLE_PROGRAMS => (true, true, false, false),
        BILLS => (false, true, true, false),
        LIFECYCLE_BILLS => (true, true, true, false),
        TECHNIQUES => (false, false, false, true),
        LIFECYCLE_TECHNIQUES => (true, false, false, true),
        PROGRAMS_TECHNIQUES => (false, true, false, true),
        LIFECYCLE_PROGRAMS_TECHNIQUES => (true, true, false, true),
        BILLS_TECHNIQUES => (false, true, true, true),
        LIFECYCLE_BILLS_TECHNIQUES => (true, true, true, true),
        _ => return Err(StorageError::Version),
    };
    Ok(Carried {
        lifecycle,
        extended,
        billed,
        techniques,
        books,
        sizes,
        rooms,
        years,
        market,
    })
}
/// The complete v24 lifecycle extension owns its declared byte length. A truncated row
/// cannot borrow the following state section's count or identity bytes.
fn lifecycle_section(outer: &mut Cursor<'_>) -> Result<(), StorageError> {
    let size = outer.number(4)?;
    let mut body = Cursor::new(outer.take(size)?);
    body.take(5 * 4)?; // Birth and four death rates

    // One bit each: the purchase periods, the places whose workforce follows their people, and the accounts with
    // births and deaths of their own.
    let says = body.tag(&[0, 1, 2, 3, 4, 5, 6, 7])?;
    if says & 1 != 0 {
        body.take(8)?;
    }
    let some = |body: &mut Cursor<'_>| {
        let count = body.number(4)?;
        if count == 0 || count > babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS {
            return Err(StorageError::Count);
        }
        Ok(count)
    };
    if says & 2 != 0 {
        // Place, its opening workforce and adults.
        let places = some(&mut body)?;
        body.take(places * (6 + 2 * 8))?;
        // Principal, place, workforce and adults, and both before the last close.
        let accounts = some(&mut body)?;
        body.take(accounts * (32 + 6 + 4 * 8))?;
    }
    if says & 4 != 0 {
        // Principal, birth and four death rates.
        let accounts = some(&mut body)?;
        body.take(accounts * (32 + 5 * 4))?;
    }
    let count = some(&mut body)?;
    for _ in 0..count {
        // Principal, current and prior ages, prior households, five rate carries,
        // and the three original age-band populations.
        body.take(32 + 2 * 32 + 8 + 5 * 4 + 3 * 8)?;
        let cohorts = body.number(2)?;
        if cohorts > 65 * 13 {
            return Err(StorageError::Count);
        }
        body.take(cohorts * 16)?; // Each deadline has a u64 date and u64 living count.
    }
    body.done()
}

fn offer(c: &mut Cursor<'_>) -> Result<(), StorageError> {
    c.take(112)?;
    let tag = c.tag(&[1, 2, 3])?;
    c.take(match tag {
        1 => 0,
        2 => 56,
        3 => 48,
        _ => return Err(StorageError::Framing),
    })?;
    Ok(())
}
/// The frames after the City PD's: the company frame in version 8; in version 9 the company frame when
/// its domain leads the next frame, then the county review frame; in version 10 the company and the
/// county review frames each when its domain leads the next frame, then the pay fight's frame; in
/// version 11 the company, the county review and the pay fight's frames each when its domain leads the
/// next frame, then the class-hours frame or its stored reference. For version 11, return the start
/// of that frame or reference, including its eight-byte length prefix.
fn trailing_frames(
    register: &mut Cursor<'_>,
    version: usize,
) -> Result<Option<usize>, StorageError> {
    if version == 7 {
        return Ok(None);
    }
    let size = register.number(8)?;
    let mut frame = register.take(size)?;
    let company = frame.starts_with(babylon_material_circuit::COMPANY_PORTFOLIO_DOMAIN);
    if version == 8 {
        return if company {
            Ok(None)
        } else {
            Err(StorageError::Framing)
        };
    }
    if company {
        let size = register.number(8)?;
        frame = register.take(size)?;
    }
    let county = frame.starts_with(COUNTY_FRAME_DOMAIN);
    if version == 9 {
        return if county {
            Ok(None)
        } else {
            Err(StorageError::Framing)
        };
    }
    if county {
        let size = register.number(8)?;
        frame = register.take(size)?;
    }
    let pay_fight = frame.starts_with(PAY_FIGHT_FRAME_DOMAIN);
    if version == 10 {
        return if pay_fight {
            Ok(None)
        } else {
            Err(StorageError::Framing)
        };
    }
    let mut start = register.pos - frame.len() - 8;
    if pay_fight {
        start = register.pos;
        let size = register.number(8)?;
        frame = register.take(size)?;
    }
    if frame.starts_with(CLASS_HOURS_FRAME_DOMAIN)
        || frame.starts_with(CLASS_HOURS_REFERENCE_DOMAIN)
    {
        Ok(Some(start))
    } else {
        Err(StorageError::Framing)
    }
}
/// City PD's tag selects the plain register, the State tree or the tree with
/// detention. Tags 4 through 6 append funded and normal hours to the same
/// bodies. The tick decoder validates the contents against the campaign.
fn city_pd_frame(frame: &[u8]) -> Result<(), StorageError> {
    match frame {
        [0] | [1..=3, ..] => Ok(()),
        [4..=6, body @ ..] if body.len() > 2 * size_of::<u64>() => Ok(()),
        _ => Err(StorageError::Framing),
    }
}

pub(super) fn sections(bytes: &[u8]) -> Result<Vec<Section>, StorageError> {
    if bytes.len() > MAX_BYTES {
        return Err(StorageError::Bounds);
    }
    let mut register = Cursor::new(bytes);
    let domain = register.take(REGISTER_DOMAIN.len())?;
    let version = register.number(4)?;
    if !((domain == REGISTER_DOMAIN && version == 7)
        || (domain == b"babylon.material-world-register.v8\0" && version == 8)
        || (domain == COUNTY_REGISTER_DOMAIN && version == 9)
        || (domain == PAY_FIGHT_REGISTER_DOMAIN && version == 10)
        || (domain == CLASS_HOURS_REGISTER_DOMAIN && version == 11))
    {
        return Err(StorageError::Version);
    }
    let tick = register.number(8)?;
    let state_length = register.number(8)?;
    let start = register.pos;
    register.take(state_length)?;
    let end = register.pos;
    let mut parser = StateParser {
        cursor: Cursor {
            bytes,
            pos: start,
            end,
        },
        sections: vec![Section {
            id: 0,
            start: 0,
            end: start,
            count: None,
        }],
    };
    parser.state(tick)?;
    let start = register.pos;
    let organizer_size = register.number(8)?;
    let organizer_end = register
        .pos
        .checked_add(organizer_size)
        .ok_or(StorageError::Bounds)?;
    if organizer_end > register.end {
        return Err(StorageError::Framing);
    }
    let mut organizer = Cursor {
        bytes,
        pos: register.pos,
        end: organizer_end,
    };
    if organizer.tag(&[0, 1])? == 1 {
        // Config, compact state, organizer journal and independent public venue.
        for _ in 0..4 {
            let size = organizer.number(8)?;
            organizer.take(size)?;
        }
    }
    organizer.done()?;
    register.pos = organizer_end;
    parser.sections.push(Section {
        id: 69,
        start,
        end: register.pos,
        count: None,
    });
    let start = register.pos;
    let size = register.number(8)?;
    let frame = register.take(size)?;
    city_pd_frame(frame)?;
    let class_hours = trailing_frames(&mut register, version)?;
    register.done()?;
    parser.sections.push(Section {
        id: 73,
        start,
        end: class_hours.unwrap_or(register.pos),
        count: None,
    });
    // Section 80 stores the class-hours frame by reference (PER-412).
    if let Some(class_hours) = class_hours {
        parser.sections.push(Section {
            id: layout::CLASS_HOURS_SECTION,
            start: class_hours,
            end: register.pos,
            count: None,
        });
    }
    Ok(parser.sections)
}

#[cfg(test)]
mod lifecycle_tests {
    use super::{Cursor, StateParser, StorageError, STATE_DOMAIN};

    /// A section with one household and one dated cohort, and the offset of its count of cohorts. `beside` is what the
    /// book says beside its positions: its byte, then the rows that byte names.
    fn section(beside: &[u8]) -> (Vec<u8>, usize) {
        let mut body = vec![0; 5 * 4];
        body.extend_from_slice(beside);
        body.extend_from_slice(&1_u32.to_be_bytes());
        body.extend_from_slice(&[0; 32 + 2 * 32 + 8 + 5 * 4 + 3 * 8]);
        let group_offset = body.len();
        body.extend_from_slice(&1_u16.to_be_bytes());
        body.extend_from_slice(&846_u64.to_be_bytes());
        body.extend_from_slice(&67_u64.to_be_bytes());
        (body, group_offset)
    }

    /// The section with its declared length, and the first bytes of the next one.
    fn frame(declared: usize, body: &[u8]) -> Vec<u8> {
        let declared = u32::try_from(declared).expect("one small household");
        [declared.to_be_bytes().as_slice(), body, &[0xaa; 8]].concat()
    }

    fn walks_whole(body: &[u8]) {
        let valid = frame(body.len(), body);
        let mut cursor = Cursor::new(&valid);
        super::lifecycle_section(&mut cursor).expect("one full household, one dated cohort");
        assert_eq!(cursor.take(8).expect("next section"), &[0xaa; 8]);
        for declared in [body.len() - 1, body.len() + 1] {
            assert!(super::lifecycle_section(&mut Cursor::new(&frame(declared, body))).is_err());
        }
    }

    #[test]
    fn lifecycle_storage_requires_the_whole_dated_cohort_frame() {
        let (mut body, group_offset) = section(&[&[1_u8][..], &2_u64.to_be_bytes()].concat());
        walks_whole(&body);
        body[group_offset..group_offset + 2].copy_from_slice(&846_u16.to_be_bytes());
        assert!(matches!(
            super::lifecycle_section(&mut Cursor::new(&frame(body.len(), &body))),
            Err(StorageError::Count)
        ));
    }

    /// ADR476 and ADR475: two places and three accounts whose workforce follows their people, and two accounts with
    /// births and deaths of their own, with the purchase periods and without them. A byte that names no row is refused.
    #[test]
    fn lifecycle_storage_walks_the_places_and_the_rates_beside_the_positions() {
        let periods = 2_u64.to_be_bytes();
        let rows = |count: u32, width: usize| {
            let count_bytes = count.to_be_bytes().to_vec();
            let all = usize::try_from(count).expect("a few rows") * width;
            [count_bytes, vec![7; all]].concat()
        };
        let workforce = [rows(2, 22), rows(3, 70)].concat();
        walks_whole(&section(&[&[2_u8][..], &workforce].concat()).0);
        walks_whole(&section(&[&[3_u8][..], &periods, &workforce].concat()).0);
        let own_rates = rows(2, 52);
        walks_whole(&section(&[&[4_u8][..], &own_rates].concat()).0);
        walks_whole(&section(&[&[7_u8][..], &periods, &workforce, &own_rates].concat()).0);
        let nobody = section(&[&[2_u8][..], &rows(2, 22), &rows(0, 70)].concat()).0;
        assert!(matches!(
            super::lifecycle_section(&mut Cursor::new(&frame(nobody.len(), &nobody))),
            Err(StorageError::Count)
        ));
    }

    #[test]
    fn a_tax_section_of_262144_rows_is_admitted_and_one_more_refused() {
        for (count, admitted) in [(262_144_u32, true), (262_145, false)] {
            let mut bytes = count.to_be_bytes().to_vec();
            bytes.resize(4 + 262_145 * 84, 0);
            let mut parser = StateParser {
                cursor: Cursor::new(&bytes),
                sections: Vec::new(),
            };
            let walked = parser.rows(47);
            assert_eq!(walked.is_ok(), admitted, "{count} tax rows");
            if !admitted {
                assert!(matches!(walked, Err(StorageError::Count)));
            }
        }
    }

    #[test]
    fn provisional_mixed_age_state_is_not_a_dated_cohort_save() {
        let state = [STATE_DOMAIN, &[0], &23_u16.to_be_bytes()].concat();
        let mut parser = StateParser {
            cursor: Cursor::new(&state),
            sections: Vec::new(),
        };
        assert!(matches!(parser.state(0), Err(StorageError::Version)));
    }
}

#[cfg(test)]
mod trailing_frame_tests {
    use super::{
        trailing_frames, Cursor, StorageError, CLASS_HOURS_FRAME_DOMAIN,
        CLASS_HOURS_REFERENCE_DOMAIN, COUNTY_FRAME_DOMAIN, PAY_FIGHT_FRAME_DOMAIN,
    };

    #[test]
    fn city_pd_office_hours_follow_each_present_frame() {
        assert!(super::city_pd_frame(&[0]).is_ok());
        assert!(super::city_pd_frame(&[0, 0]).is_err());
        assert!(super::city_pd_frame(&[]).is_err());
        for tag in 1..=3 {
            let mut body = vec![tag, 1];
            assert!(super::city_pd_frame(&body).is_ok());
            body[0] += 3;
            body.extend_from_slice(&24_u64.to_be_bytes());
            body.extend_from_slice(&40_u64.to_be_bytes());
            assert!(super::city_pd_frame(&body).is_ok());
            assert!(super::city_pd_frame(&body[..body.len() - 1]).is_err());
        }
        for tag in 7..=u8::MAX {
            assert!(super::city_pd_frame(&[tag; 18]).is_err());
        }
    }

    fn framed(body: &[u8]) -> Vec<u8> {
        let mut bytes = u64::try_from(body.len())
            .expect("a short frame")
            .to_be_bytes()
            .to_vec();
        bytes.extend_from_slice(body);
        bytes
    }

    fn company() -> Vec<u8> {
        framed(
            &[
                babylon_material_circuit::COMPANY_PORTFOLIO_DOMAIN,
                b"decisions",
            ]
            .concat(),
        )
    }

    fn county() -> Vec<u8> {
        framed(&[COUNTY_FRAME_DOMAIN, b"config and state"].concat())
    }

    fn walk(version: usize, bytes: &[u8]) -> Result<(), StorageError> {
        let mut cursor = Cursor::new(bytes);
        trailing_frames(&mut cursor, version)?;
        cursor.done()
    }

    fn ledger_at(version: usize, bytes: &[u8]) -> Option<usize> {
        let mut cursor = Cursor::new(bytes);
        trailing_frames(&mut cursor, version).expect("the frames walk")
    }

    #[test]
    fn version_seven_has_no_trailing_frame_and_version_eight_has_the_company_frame() {
        assert!(walk(7, &[]).is_ok());
        assert!(walk(7, &company()).is_err());
        assert!(walk(8, &company()).is_ok());
        assert!(walk(8, &[]).is_err());
        assert!(walk(8, &county()).is_err());
    }

    #[test]
    fn version_nine_has_the_county_frame_after_an_optional_company_frame() {
        assert!(walk(9, &county()).is_ok());
        assert!(walk(9, &[company(), county()].concat()).is_ok());
        assert!(walk(9, &company()).is_err());
        assert!(walk(9, &[]).is_err());
        assert!(walk(9, &[county(), company()].concat()).is_err());
        assert!(walk(9, &[county(), county()].concat()).is_err());
        assert!(walk(9, &framed(b"not the county's domain")).is_err());
        assert!(walk(9, &[county(), vec![0]].concat()).is_err());
    }

    fn pay_fight() -> Vec<u8> {
        framed(&[PAY_FIGHT_FRAME_DOMAIN, b"book and orders"].concat())
    }

    #[test]
    fn version_ten_has_the_pay_fight_frame_after_the_optional_company_and_county_frames() {
        assert!(walk(10, &pay_fight()).is_ok());
        assert!(walk(10, &[company(), pay_fight()].concat()).is_ok());
        assert!(walk(10, &[county(), pay_fight()].concat()).is_ok());
        assert!(walk(10, &[company(), county(), pay_fight()].concat()).is_ok());
        assert!(walk(10, &[]).is_err());
        assert!(walk(10, &county()).is_err());
        assert!(walk(10, &[company(), county()].concat()).is_err());
        assert!(walk(10, &[pay_fight(), county()].concat()).is_err());
        assert!(walk(10, &[county(), company(), pay_fight()].concat()).is_err());
        assert!(walk(10, &[pay_fight(), pay_fight()].concat()).is_err());
        assert!(walk(10, &[pay_fight(), vec![0]].concat()).is_err());
        assert!(walk(9, &pay_fight()).is_err());
    }

    fn class_hours() -> Vec<u8> {
        framed(&[CLASS_HOURS_FRAME_DOMAIN, b"book, purses and windows"].concat())
    }

    #[test]
    fn version_eleven_has_the_class_hours_frame_after_the_optional_others() {
        assert!(walk(11, &class_hours()).is_ok());
        assert!(walk(11, &[company(), class_hours()].concat()).is_ok());
        assert!(walk(11, &[county(), pay_fight(), class_hours()].concat()).is_ok());
        assert!(walk(
            11,
            &[company(), county(), pay_fight(), class_hours()].concat()
        )
        .is_ok());
        assert!(walk(11, &[]).is_err());
        assert!(walk(11, &pay_fight()).is_err());
        assert!(walk(11, &[class_hours(), pay_fight()].concat()).is_err());
        assert!(walk(11, &[class_hours(), class_hours()].concat()).is_err());
        assert!(walk(11, &[class_hours(), vec![0]].concat()).is_err());
        assert!(walk(10, &class_hours()).is_err());
        assert!(walk(10, &[pay_fight(), class_hours()].concat()).is_err());
    }

    /// The class-hours frame and its stored reference start at the same offset, length first.
    #[test]
    fn the_walk_names_where_the_ledger_or_its_reference_starts() {
        let reference = framed(&[CLASS_HOURS_REFERENCE_DOMAIN, &[0; 40]].concat());
        assert_eq!(ledger_at(11, &class_hours()), Some(0));
        assert_eq!(ledger_at(11, &reference), Some(0));
        let company = company();
        assert_eq!(
            ledger_at(11, &[company.clone(), class_hours()].concat()),
            Some(company.len())
        );
        let led = [company, county(), pay_fight()].concat();
        assert_eq!(
            ledger_at(11, &[led.clone(), reference].concat()),
            Some(led.len())
        );
        assert_eq!(ledger_at(10, &pay_fight()), None);
        assert_eq!(ledger_at(7, &[]), None);
    }
}
