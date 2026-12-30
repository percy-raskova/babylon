//! What the class layer remembers between periods (ADR342, ADR425).
//!
//! A world that carries the class hypergraph keeps, in this section of its register, what the class rules need from
//! the periods before the one they read:
//!
//! - for each household group, what going along paid each of its people in the last two years, period by period, and
//!   the two parts of those who lost ground: who counts themselves with the people below, and who took the fascist
//!   offer; and the people whom the movement's programs kept in each period of the last year;
//! - for each workplace, the people the movement's members met there for the first time in each period of the last
//!   year, and the people who came over, by household group;
//! - where a county's nations are counted, who works and for how long the others have looked for work, by household
//!   group, nation and prison record.
//!
//! Everything is a count of people or money for one person. Nothing here names a person.

use super::MaterialWorldError;
use crate::nation_work::{WorkBook, Workers};
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use std::collections::BTreeMap;

/// The domain that leads the section's frame in the register.
pub(super) const CLASS_HOURS_FRAME_DOMAIN: &[u8] =
    b"babylon.material-world-register.class-hours.v3\0";

/// The periods of a year: thirteen four-week periods.
pub const YEAR_PERIODS: usize = 13;

/// The periods people compare with: the last two years (ADR425 C5). After that the lower place is what they know.
pub const REMEMBERED_PERIODS: usize = 2 * YEAR_PERIODS;

/// Parts of a person that have come over, so that few meetings add up to a person over time.
pub const PERSON: u64 = 10_000;

/// Closed refusals of the section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassHoursError {
    /// A memory longer than it may be, or a row that remembers nothing.
    Memory,
    /// The class rules could not follow a period.
    Reading,
    /// The register was read from its stored form, which names the section's frame by its length and SHA-256 only: a
    /// period older than the last two keeps no section, so its register can be read but not followed or bound again.
    NotKept,
}

/// What a household group remembers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupMemory {
    /// What going along paid each of its people, in micro-units, oldest first: at most `REMEMBERED_PERIODS`.
    pub paid: Vec<u64>,
    /// Those who lost ground and count themselves with the people below.
    pub looking_down: u64,
    /// Those who lost ground without having been met. They take the fascist offer where it is made to them.
    pub turned: u64,
    /// The people whom the movement's programs gave all they were short of, in each period of the last year, oldest
    /// first: at most `YEAR_PERIODS`, the oldest above zero.
    pub kept: Vec<u64>,
}

impl GroupMemory {
    /// The people a program of the movement has kept in the last year: the most in any one period, since the same people
    /// may come every time.
    #[must_use]
    pub fn kept_in_a_year(&self) -> u64 {
        self.kept.iter().copied().max().unwrap_or(0)
    }
}

/// What a workplace remembers of the movement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkplaceMemory {
    /// The people its members met there for the first time in a year, oldest first: at most `YEAR_PERIODS`, the
    /// oldest above zero.
    pub met: Vec<u64>,
    /// The people of each household group who came over there, in parts of a [`PERSON`], each above zero.
    pub won: BTreeMap<FinalDemandPrincipalId, u64>,
}

impl WorkplaceMemory {
    /// The people met there in the last year.
    #[must_use]
    pub fn met_in_a_year(&self) -> u64 {
        self.met
            .iter()
            .fold(0, |sum, met| u64::saturating_add(sum, *met))
    }

    /// Whether it holds nothing worth keeping.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.met.is_empty() && self.won.is_empty()
    }
}

/// What the class layer remembers between periods. It opens empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClassHoursRegister {
    /// Each household group, where no nation is counted.
    pub groups: BTreeMap<FinalDemandPrincipalId, GroupMemory>,
    pub workplaces: BTreeMap<SiteId, WorkplaceMemory>,
    /// Who works and who looks for work, by nation and prison record, where a county's nations are counted (ADR482).
    pub work: WorkBook,
    /// Each nation's people of a household group where they are counted, in the nations' order (ADR487).
    pub nations: BTreeMap<FinalDemandPrincipalId, Vec<GroupMemory>>,
}

impl ClassHoursRegister {
    fn check(&self) -> Result<(), ClassHoursError> {
        let groups = self
            .groups
            .values()
            .chain(self.nations.values().flatten())
            .all(|row| {
                !row.paid.is_empty()
                    && row.paid.len() <= REMEMBERED_PERIODS
                    && row.kept.len() <= YEAR_PERIODS
                    && row.kept.first() != Some(&0)
            });
        let workplaces = self.workplaces.values().all(|row| {
            !row.is_empty()
                && row.met.len() <= YEAR_PERIODS
                && row.met.first() != Some(&0)
                && row.won.values().all(|won| *won > 0)
        });
        let mut parts = self.work.values().flatten().flatten();
        if groups && workplaces && parts.all(Workers::is_canonical) {
            Ok(())
        } else {
            Err(ClassHoursError::Memory)
        }
    }
}

/// The section's frame: its domain; the groups' count, then each one's principal, its periods' count (one byte), what
/// each paid, its two parts, and the count (one byte) and people of the periods in which programs kept some; the
/// workplaces' count, then each one's site, its periods' count (one byte), the people met in each, the count of its
/// groups and each one's principal and parts of people won. Where nations are counted the groups' work follows: their
/// count, then each one's principal, the count of its nations and, for each nation's people without a record and then
/// with one, those at work, the count of closes (one byte) and those looking at each. What each nation's people of a
/// group remember comes last where it is counted: the groups' count, then each one's principal, the count of its
/// nations and each one's memory as a group's. Counts are u64, and every number is big-endian.
///
/// # Errors
/// `ClassHours(Memory)` for a row no period leaves.
pub(super) fn encode(register: &ClassHoursRegister) -> Result<Vec<u8>, MaterialWorldError> {
    register.check().map_err(MaterialWorldError::ClassHours)?;
    let mut out = CLASS_HOURS_FRAME_DOMAIN.to_vec();
    put_count(&mut out, register.groups.len())?;
    for (principal, row) in &register.groups {
        out.extend_from_slice(&principal.as_bytes());
        put_memory(&mut out, row)?;
    }
    put_count(&mut out, register.workplaces.len())?;
    for (site, row) in &register.workplaces {
        out.extend_from_slice(&site.as_bytes());
        put_periods(&mut out, &row.met)?;
        put_count(&mut out, row.won.len())?;
        for (principal, won) in &row.won {
            out.extend_from_slice(&principal.as_bytes());
            out.extend_from_slice(&won.to_be_bytes());
        }
    }
    if !register.work.is_empty() || !register.nations.is_empty() {
        put_count(&mut out, register.work.len())?;
        for (principal, nations) in &register.work {
            out.extend_from_slice(&principal.as_bytes());
            put_count(&mut out, nations.len())?;
            for part in nations.iter().flatten() {
                out.extend_from_slice(&part.at_work.to_be_bytes());
                put_periods(&mut out, &part.looking)?;
            }
        }
    }
    if !register.nations.is_empty() {
        put_count(&mut out, register.nations.len())?;
        for (principal, nations) in &register.nations {
            out.extend_from_slice(&principal.as_bytes());
            put_count(&mut out, nations.len())?;
            for row in nations {
                put_memory(&mut out, row)?;
            }
        }
    }
    Ok(out)
}

/// Read the section's frame back; only the frame `encode` writes reads.
///
/// # Errors
/// `Wire` for truncated, trailing or noncanonical bytes; as `encode`.
pub(super) fn decode(bytes: &[u8]) -> Result<ClassHoursRegister, MaterialWorldError> {
    let mut reader = Reader {
        rest: bytes
            .strip_prefix(CLASS_HOURS_FRAME_DOMAIN)
            .ok_or(MaterialWorldError::Wire)?,
    };
    let mut register = ClassHoursRegister::default();
    for _ in 0..reader.count(50)? {
        let principal = FinalDemandPrincipalId::from_bytes(reader.take()?);
        register.groups.insert(principal, reader.memory()?);
    }
    for _ in 0..reader.count(41)? {
        let site = SiteId::from_bytes(reader.take()?);
        let met = reader.periods()?;
        let mut won = BTreeMap::new();
        for _ in 0..reader.count(40)? {
            let principal = FinalDemandPrincipalId::from_bytes(reader.take()?);
            won.insert(principal, reader.number()?);
        }
        register
            .workplaces
            .insert(site, WorkplaceMemory { met, won });
    }
    if !reader.rest.is_empty() {
        for _ in 0..reader.count(40)? {
            let principal = FinalDemandPrincipalId::from_bytes(reader.take()?);
            let mut nations = Vec::new();
            for _ in 0..reader.count(18)? {
                nations.push([reader.workers()?, reader.workers()?]);
            }
            register.work.insert(principal, nations);
        }
    }
    if !reader.rest.is_empty() {
        for _ in 0..reader.count(40)? {
            let principal = FinalDemandPrincipalId::from_bytes(reader.take()?);
            let nations = (0..reader.count(18)?)
                .map(|_| reader.memory())
                .collect::<Result<_, _>>()?;
            register.nations.insert(principal, nations);
        }
    }
    if !reader.rest.is_empty() || encode(&register)? != bytes {
        return Err(MaterialWorldError::Wire);
    }
    Ok(register)
}

fn put_count(out: &mut Vec<u8>, count: usize) -> Result<(), MaterialWorldError> {
    let count = u64::try_from(count).map_err(|_| MaterialWorldError::Arithmetic)?;
    out.extend_from_slice(&count.to_be_bytes());
    Ok(())
}

fn put_memory(out: &mut Vec<u8>, row: &GroupMemory) -> Result<(), MaterialWorldError> {
    put_periods(out, &row.paid)?;
    out.extend_from_slice(&row.looking_down.to_be_bytes());
    out.extend_from_slice(&row.turned.to_be_bytes());
    put_periods(out, &row.kept)
}

fn put_periods(out: &mut Vec<u8>, periods: &[u64]) -> Result<(), MaterialWorldError> {
    out.push(u8::try_from(periods.len()).map_err(|_| MaterialWorldError::Wire)?);
    for number in periods {
        out.extend_from_slice(&number.to_be_bytes());
    }
    Ok(())
}

/// The unread rest of the section's frame.
struct Reader<'a> {
    rest: &'a [u8],
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], MaterialWorldError> {
        let (head, rest) = self
            .rest
            .split_first_chunk::<N>()
            .ok_or(MaterialWorldError::Wire)?;
        self.rest = rest;
        Ok(*head)
    }

    fn number(&mut self) -> Result<u64, MaterialWorldError> {
        Ok(u64::from_be_bytes(self.take()?))
    }

    fn periods(&mut self) -> Result<Vec<u64>, MaterialWorldError> {
        let [count] = self.take::<1>()?;
        (0..count).map(|_| self.number()).collect()
    }

    fn memory(&mut self) -> Result<GroupMemory, MaterialWorldError> {
        Ok(GroupMemory {
            paid: self.periods()?,
            looking_down: self.number()?,
            turned: self.number()?,
            kept: self.periods()?,
        })
    }

    fn workers(&mut self) -> Result<Workers, MaterialWorldError> {
        Ok(Workers {
            at_work: self.number()?,
            looking: self.periods()?,
        })
    }

    /// A count of rows of at least `row_bytes` each, refused where the rest cannot hold them.
    fn count(&mut self, row_bytes: usize) -> Result<usize, MaterialWorldError> {
        let count = usize::try_from(self.number()?).map_err(|_| MaterialWorldError::Wire)?;
        if count
            .checked_mul(row_bytes)
            .is_none_or(|bytes| bytes > self.rest.len())
        {
            return Err(MaterialWorldError::Wire);
        }
        Ok(count)
    }
}
