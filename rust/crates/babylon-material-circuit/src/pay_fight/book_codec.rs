//! The canonical bytes of a `PayFightBook`, so a caller can keep it between periods with the rest of a campaign's
//! state and read it back the same. Every map is written in its key order and every list in its own order, so equal
//! books have equal bytes and only the bytes of a book read back.

use super::between_periods::{Dated, ShareLedger, SiteLedger};
use super::{Ask, PayFightBook, PayFightError};
use crate::{FinalDemandPrincipalId, SiteId, UnitId};
use babylon_kernel::currency::Currency;

/// The domain that leads a book's bytes. Version 2 kept PF7's count workplace by workplace: each workplace's own
/// profit in its unstruck periods and what its struck periods cost. Version 3 adds, after the asks, the hours each
/// workplace and unit worked in its last unstruck period, which a call put there asks on (PF7). Version 4 writes
/// there instead the hours each workplace and unit worked in each of the workplace's unstruck periods its ledger
/// keeps, one for each, whose mean a call put there asks on (ADR349 R11). A book with member shares (ADR348) writes
/// their counts after the households'; a book without them writes nothing for them.
pub const PAY_FIGHT_BOOK_DOMAIN: &[u8] = b"babylon.pay-fight-book.v4\0";

impl PayFightBook {
    /// The book's canonical bytes.
    ///
    /// # Errors
    /// `Arithmetic` for a count that does not fit the wire.
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, PayFightError> {
        let mut out = PAY_FIGHT_BOOK_DOMAIN.to_vec();
        put_count(&mut out, self.sites.len())?;
        for (site, ledger) in &self.sites {
            out.extend_from_slice(&site.as_bytes());
            put_count(&mut out, ledger.unstruck.len())?;
            for profit in &ledger.unstruck {
                put_amount(&mut out, *profit);
            }
            put_dated(&mut out, &ledger.counts)?;
        }
        put_count(&mut out, self.asks.len())?;
        for ((site, unit), ask) in &self.asks {
            out.extend_from_slice(&site.as_bytes());
            out.extend_from_slice(&unit.as_bytes());
            put_amount(&mut out, ask.rate_before);
            put_amount(&mut out, ask.asked_rate);
            out.extend_from_slice(&ask.hours_before.to_be_bytes());
            out.extend_from_slice(&ask.since.to_be_bytes());
        }
        put_count(&mut out, self.worked.len())?;
        for ((site, unit), rows) in &self.worked {
            out.extend_from_slice(&site.as_bytes());
            out.extend_from_slice(&unit.as_bytes());
            put_count(&mut out, rows.len())?;
            for hours in rows {
                out.extend_from_slice(&hours.to_be_bytes());
            }
        }
        put_count(&mut out, self.households.len())?;
        for ((household, site, unit), rows) in &self.households {
            out.extend_from_slice(&household.as_bytes());
            out.extend_from_slice(&site.as_bytes());
            out.extend_from_slice(&unit.as_bytes());
            put_dated(&mut out, rows)?;
        }
        if !self.shares.is_empty() {
            put_count(&mut out, self.shares.len())?;
            for ((household, site, unit), ledger) in &self.shares {
                out.extend_from_slice(&household.as_bytes());
                out.extend_from_slice(&site.as_bytes());
                out.extend_from_slice(&unit.as_bytes());
                out.extend_from_slice(&ledger.out_hours.to_be_bytes());
                put_dated(&mut out, &ledger.costs)?;
            }
        }
        Ok(out)
    }

    /// Read a book from its canonical bytes.
    ///
    /// # Errors
    /// `Wire` for bytes that are not the canonical bytes of a book: another domain, a short or long frame, or keys
    /// out of order or repeated.
    pub fn from_canonical_bytes(bytes: &[u8]) -> Result<Self, PayFightError> {
        let mut reader = Reader {
            rest: bytes
                .strip_prefix(PAY_FIGHT_BOOK_DOMAIN)
                .ok_or(PayFightError::Wire)?,
        };
        let mut book = Self::default();
        for _ in 0..reader.count(48)? {
            let site = SiteId::from_bytes(reader.id()?);
            let mut ledger = SiteLedger::default();
            for _ in 0..reader.count(16)? {
                ledger.unstruck.push(reader.amount()?);
            }
            ledger.counts = reader.dated()?;
            book.sites.insert(site, ledger);
        }
        for _ in 0..reader.count(112)? {
            let key = (
                SiteId::from_bytes(reader.id()?),
                UnitId::from_bytes(reader.id()?),
            );
            let ask = Ask {
                rate_before: reader.amount()?,
                asked_rate: reader.amount()?,
                hours_before: reader.u64()?,
                since: reader.u64()?,
            };
            book.asks.insert(key, ask);
        }
        for _ in 0..reader.count(72)? {
            let key = (
                SiteId::from_bytes(reader.id()?),
                UnitId::from_bytes(reader.id()?),
            );
            let mut rows = Vec::new();
            for _ in 0..reader.count(8)? {
                rows.push(reader.u64()?);
            }
            // One row for each unstruck period the workplace's ledger keeps, and some hour worked in them.
            let periods = book.sites.get(&key.0).map(|ledger| ledger.unstruck.len());
            if periods != Some(rows.len()) || rows.iter().all(|hours| *hours == 0) {
                return Err(PayFightError::Wire);
            }
            book.worked.insert(key, rows);
        }
        for _ in 0..reader.count(104)? {
            let key = (
                FinalDemandPrincipalId::from_bytes(reader.id()?),
                SiteId::from_bytes(reader.id()?),
                UnitId::from_bytes(reader.id()?),
            );
            book.households.insert(key, reader.dated()?);
        }
        if !reader.rest.is_empty() {
            for _ in 0..reader.count(112)? {
                let key = (
                    FinalDemandPrincipalId::from_bytes(reader.id()?),
                    SiteId::from_bytes(reader.id()?),
                    UnitId::from_bytes(reader.id()?),
                );
                let out_hours = reader.u64()?;
                let costs = reader.dated()?;
                book.shares.insert(key, ShareLedger { out_hours, costs });
            }
        }
        if !reader.rest.is_empty() || book.canonical_bytes()? != bytes {
            return Err(PayFightError::Wire);
        }
        Ok(book)
    }
}

fn put_count(out: &mut Vec<u8>, count: usize) -> Result<(), PayFightError> {
    let count = u64::try_from(count).map_err(|_| PayFightError::Arithmetic)?;
    out.extend_from_slice(&count.to_be_bytes());
    Ok(())
}

fn put_amount(out: &mut Vec<u8>, amount: Currency) {
    out.extend_from_slice(&amount.micro_units().to_be_bytes());
}

fn put_dated(out: &mut Vec<u8>, rows: &[Dated]) -> Result<(), PayFightError> {
    put_count(out, rows.len())?;
    for row in rows {
        out.extend_from_slice(&row.period.to_be_bytes());
        put_amount(out, row.amount);
    }
    Ok(())
}

/// The unread rest of a book's bytes.
struct Reader<'a> {
    rest: &'a [u8],
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], PayFightError> {
        let (head, rest) = self.rest.split_at_checked(N).ok_or(PayFightError::Wire)?;
        self.rest = rest;
        head.try_into().map_err(|_| PayFightError::Wire)
    }

    fn u64(&mut self) -> Result<u64, PayFightError> {
        Ok(u64::from_be_bytes(self.take()?))
    }

    fn id(&mut self) -> Result<[u8; 32], PayFightError> {
        self.take()
    }

    fn amount(&mut self) -> Result<Currency, PayFightError> {
        Ok(Currency::from_micro_units(i128::from_be_bytes(
            self.take()?,
        )))
    }

    /// A count of rows of at least `row_bytes` each, refused where the rest cannot hold them.
    fn count(&mut self, row_bytes: usize) -> Result<usize, PayFightError> {
        let count = usize::try_from(self.u64()?).map_err(|_| PayFightError::Wire)?;
        if count
            .checked_mul(row_bytes)
            .is_none_or(|bytes| bytes > self.rest.len())
        {
            return Err(PayFightError::Wire);
        }
        Ok(count)
    }

    fn dated(&mut self) -> Result<Vec<Dated>, PayFightError> {
        let mut rows = Vec::new();
        for _ in 0..self.count(24)? {
            rows.push(Dated {
                period: self.u64()?,
                amount: self.amount()?,
            });
        }
        Ok(rows)
    }
}
