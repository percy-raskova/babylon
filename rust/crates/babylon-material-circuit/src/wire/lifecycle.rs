//! Conditional state payload for whole-person demographic positions.
use super::Cursor;
use crate::{
    FinalDemandPrincipalId, HouseholdLifecycleBook, HouseholdLifecyclePosition,
    HouseholdLifecycleRates, MaterialCircuitError, ResidentAges, Workforce, WorkforceAccount,
    WorkforceShare,
};
use babylon_kernel::economic_location::EconomicLocation;
use std::result::Result as StdResult;
type Result<T> = StdResult<T, MaterialCircuitError>;

fn append_ages(bytes: &mut Vec<u8>, ages: ResidentAges) {
    for n in ages.array() {
        bytes.extend_from_slice(&n.to_be_bytes());
    }
}
fn ages(c: &mut Cursor<'_>) -> Result<ResidentAges> {
    Ok(ResidentAges::from_array([
        c.u64()?,
        c.u64()?,
        c.u64()?,
        c.u64()?,
    ]))
}
fn append_rates(out: &mut Vec<u8>, rates: HouseholdLifecycleRates) {
    out.extend_from_slice(
        &rates
            .births_per_million_working_age_per_period
            .to_be_bytes(),
    );
    for r in rates.deaths_per_million_per_period {
        out.extend_from_slice(&r.to_be_bytes());
    }
}
fn rates(c: &mut Cursor<'_>) -> Result<HouseholdLifecycleRates> {
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: c.u32()?,
        deaths_per_million_per_period: [c.u32()?, c.u32()?, c.u32()?, c.u32()?],
    };
    rates.validate()?;
    Ok(rates)
}
/// The accounts of a region with its own births and deaths (ADR475).
fn append_own_rates(out: &mut Vec<u8>, book: &HouseholdLifecycleBook) -> Result<()> {
    let rows: Vec<_> = book.own_rates.iter().collect();
    super::append_rows(out, &rows, |buf, (id, rates)| {
        buf.extend_from_slice(&id.as_bytes());
        append_rates(buf, **rates);
    })
}
fn own_rates(c: &mut Cursor<'_>) -> Result<Vec<(FinalDemandPrincipalId, HouseholdLifecycleRates)>> {
    let rows = super::decode_rows(c, |c| {
        Ok((FinalDemandPrincipalId::from_bytes(c.array()?), rates(c)?))
    })?;
    super::accounting::ordered_rows(&rows, |row| row.0)?;
    if rows.is_empty() {
        return Err(MaterialCircuitError::WireEnum);
    }
    Ok(rows)
}
/// The places whose workforce follows their people, and the accounts it is counted by (ADR476).
fn append_workforce(out: &mut Vec<u8>, workforce: &Workforce) -> Result<()> {
    let places: Vec<_> = workforce.places.iter().collect();
    super::append_rows(out, &places, |buf, (place, share)| {
        buf.extend_from_slice(&place.canonical_bytes());
        for n in [share.people, share.adults] {
            buf.extend_from_slice(&n.to_be_bytes());
        }
    })?;
    let accounts: Vec<_> = workforce.accounts.iter().collect();
    super::append_rows(out, &accounts, |buf, (id, account)| {
        buf.extend_from_slice(&id.as_bytes());
        buf.extend_from_slice(&account.place.canonical_bytes());
        let [people, adults] = account.before;
        for n in [account.people, account.adults, people, adults] {
            buf.extend_from_slice(&n.to_be_bytes());
        }
    })
}
fn place(c: &mut Cursor<'_>) -> Result<EconomicLocation> {
    EconomicLocation::from_canonical_bytes(c.array()?).map_err(|_| MaterialCircuitError::WireEnum)
}
fn workforce(c: &mut Cursor<'_>) -> Result<Workforce> {
    let places = super::decode_rows(c, |c| {
        let place = place(c)?;
        let (people, adults) = (c.u64()?, c.u64()?);
        Ok((place, WorkforceShare { people, adults }))
    })?;
    super::accounting::ordered_rows(&places, |row| row.0)?;
    let accounts = super::decode_rows(c, |c| {
        let id = FinalDemandPrincipalId::from_bytes(c.array()?);
        let account = WorkforceAccount {
            place: place(c)?,
            people: c.u64()?,
            adults: c.u64()?,
            before: [c.u64()?, c.u64()?],
        };
        Ok((id, account))
    })?;
    super::accounting::ordered_rows(&accounts, |row| row.0)?;
    if accounts.is_empty() {
        return Err(MaterialCircuitError::WireEnum);
    }
    Ok(Workforce {
        places: places.into_iter().collect(),
        accounts: accounts.into_iter().collect(),
    })
}
/// What the book says beside its positions, one bit each: the periods of current need that an envelope of purchases
/// holds (without them it is fixed), the places whose workforce follows their people, and the accounts with births and
/// deaths of their own.
const PERIODS: u8 = 1;
const WORKFORCE: u8 = 2;
const OWN_RATES: u8 = 4;

pub(super) fn append(out: &mut Vec<u8>, book: &HouseholdLifecycleBook) -> Result<()> {
    book.validate_rates()?;
    let length_offset = out.len();
    out.extend_from_slice(&[0; 4]);
    let payload = out.len();
    append_rates(out, book.rates);
    let periods = book.purchase_buffer_periods;
    let said = |bit, says| if says { bit } else { 0 };
    out.push(
        said(PERIODS, periods.is_some())
            | said(WORKFORCE, !book.workforce.is_empty())
            | said(OWN_RATES, !book.own_rates.is_empty()),
    );
    if let Some(periods) = periods {
        out.extend_from_slice(&periods.to_be_bytes());
    }
    if !book.workforce.is_empty() {
        append_workforce(out, &book.workforce)?;
    }
    if !book.own_rates.is_empty() {
        append_own_rates(out, book)?;
    }
    super::append_rows(out, &book.positions, |buf, p| {
        buf.extend_from_slice(&p.principal_id.as_bytes());
        append_ages(buf, p.ages);
        append_ages(buf, p.previous);
        buf.extend_from_slice(&p.previous_households.to_be_bytes());
        buf.extend_from_slice(&p.birth_remainder.to_be_bytes());
        for n in p.death_remainders {
            buf.extend_from_slice(&n.to_be_bytes());
        }
        for n in p.initial {
            buf.extend_from_slice(&n.to_be_bytes());
        }
        let count = u16::try_from(p.birthdays.len())
            .expect("validated at most sixty-five years of birthday periods");
        buf.extend_from_slice(&count.to_be_bytes());
        for (birth, n) in &p.birthdays {
            buf.extend_from_slice(&birth.to_be_bytes());
            buf.extend_from_slice(&n.to_be_bytes());
        }
    })?;
    let length = u32::try_from(out.len() - payload).map_err(|_| MaterialCircuitError::WireLimit)?;
    out[length_offset..payload].copy_from_slice(&length.to_be_bytes());
    Ok(())
}
pub(super) fn decode(source: &mut Cursor<'_>) -> Result<HouseholdLifecycleBook> {
    let size = usize::try_from(source.u32()?).map_err(|_| MaterialCircuitError::WireLimit)?;
    let mut payload = Cursor::new(source.take(size)?);
    let c = &mut payload;
    let common = rates(c)?;
    let says = c.u8()?;
    if says & !(PERIODS | WORKFORCE | OWN_RATES) != 0 {
        return Err(MaterialCircuitError::WireEnum);
    }
    let purchase_buffer_periods = (says & PERIODS != 0).then(|| c.u64()).transpose()?;
    let workforce = if says & WORKFORCE == 0 {
        Workforce::default()
    } else {
        workforce(c)?
    };
    let own = if says & OWN_RATES == 0 {
        Vec::new()
    } else {
        own_rates(c)?
    };
    let positions = super::decode_rows(c, |c| {
        let principal_id = FinalDemandPrincipalId::from_bytes(c.array()?);
        let ages_now = ages(c)?;
        let previous = ages(c)?;
        let previous_households = c.u64()?;
        let birth_remainder = c.u32()?;
        let death_remainders = [c.u32()?, c.u32()?, c.u32()?, c.u32()?];
        let initial = [c.u64()?, c.u64()?, c.u64()?];
        let length = usize::from(c.u16()?);
        if length > crate::household_lifecycle::MAX_BIRTHDAY_PERIODS {
            return Err(MaterialCircuitError::WireLimit);
        }
        let birthdays = (0..length)
            .map(|_| Ok((c.u64()?, c.u64()?)))
            .collect::<Result<Vec<_>>>()?;
        Ok(HouseholdLifecyclePosition {
            principal_id,
            ages: ages_now,
            previous,
            previous_households,
            birth_remainder,
            death_remainders,
            initial,
            birthdays,
        })
    })?;
    payload.finish()?;
    super::accounting::ordered_rows(&positions, |r| r.principal_id)?;
    let book = HouseholdLifecycleBook {
        rates: common,
        own_rates: own.into_iter().collect(),
        purchase_buffer_periods,
        positions,
        workforce,
    };
    book.validate_rates()?;
    Ok(book)
}
