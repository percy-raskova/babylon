//! The canonical bytes of a `PayFightBook`, so a caller can keep it between periods with the rest of a campaign's
//! state and read it back the same. Every map is written in its key order and every list in its own order, so equal
//! books have equal bytes and only the bytes of a book read back.

use super::between_periods::{Dated, EmployerLedger};
use super::{Ask, Employer, PayFightBook, PayFightError};
use crate::{CompanyId, FinalDemandPrincipalId, SiteId, UnitId};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

/// The domain that leads a book's bytes.
pub const PAY_FIGHT_BOOK_DOMAIN: &[u8] = b"babylon.pay-fight-book.v1\0";

const COMPANY_TAG: u8 = 1;
const OWNERS_TAG: u8 = 2;

impl PayFightBook {
    /// The book's canonical bytes.
    ///
    /// # Errors
    /// `Arithmetic` for a count that does not fit the wire.
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, PayFightError> {
        let mut out = PAY_FIGHT_BOOK_DOMAIN.to_vec();
        put_count(&mut out, self.employers.len())?;
        for (employer, ledger) in &self.employers {
            let (tag, id) = match employer {
                Employer::Company(company) => (COMPANY_TAG, company.as_bytes()),
                Employer::Owners(site) => (OWNERS_TAG, site.as_bytes()),
            };
            out.push(tag);
            out.extend_from_slice(&id);
            put_count(&mut out, ledger.unstruck.len())?;
            for period in &ledger.unstruck {
                put_count(&mut out, period.len())?;
                for (site, amount) in period {
                    out.extend_from_slice(&site.as_bytes());
                    put_amount(&mut out, *amount);
                }
            }
            put_count(&mut out, ledger.counts.len())?;
            for (site, rows) in &ledger.counts {
                out.extend_from_slice(&site.as_bytes());
                put_dated(&mut out, rows)?;
            }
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
        put_count(&mut out, self.households.len())?;
        for ((household, site, unit), rows) in &self.households {
            out.extend_from_slice(&household.as_bytes());
            out.extend_from_slice(&site.as_bytes());
            out.extend_from_slice(&unit.as_bytes());
            put_dated(&mut out, rows)?;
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
        for _ in 0..reader.count(33)? {
            let tag = reader.byte()?;
            let id = reader.id()?;
            let employer = match tag {
                COMPANY_TAG => Employer::Company(CompanyId::from_bytes(id)),
                OWNERS_TAG => Employer::Owners(SiteId::from_bytes(id)),
                _ => return Err(PayFightError::Wire),
            };
            let mut ledger = EmployerLedger::default();
            for _ in 0..reader.count(8)? {
                let mut period = BTreeMap::new();
                for _ in 0..reader.count(48)? {
                    period.insert(SiteId::from_bytes(reader.id()?), reader.amount()?);
                }
                ledger.unstruck.push(period);
            }
            for _ in 0..reader.count(40)? {
                let site = SiteId::from_bytes(reader.id()?);
                ledger.counts.insert(site, reader.dated()?);
            }
            book.employers.insert(employer, ledger);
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
        for _ in 0..reader.count(104)? {
            let key = (
                FinalDemandPrincipalId::from_bytes(reader.id()?),
                SiteId::from_bytes(reader.id()?),
                UnitId::from_bytes(reader.id()?),
            );
            book.households.insert(key, reader.dated()?);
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

    fn byte(&mut self) -> Result<u8, PayFightError> {
        Ok(self.take::<1>()?[0])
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
