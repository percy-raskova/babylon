//! Public debt books (ADR362) as the state frame's last tail, in versions 35 to 46.
use super::accounting;
use super::Cursor;
use crate::{
    DebtBook, DebtClaim, DebtMemory, DebtOrder, DebtPeriod, MaterialCircuitError, PublicAccountId,
    SiteId, DEBT_YEAR_PERIODS, MAX_MATERIAL_CIRCUIT_ROWS,
};

/// The periods whose receipts a book keeps at most.
const YEAR: usize = DEBT_YEAR_PERIODS as usize;

/// Per book, in account order: the account, 32 bytes; the rate as u32; the skips as u16; the order as u8; the
/// receipts of its last year, counted as u32, `i128` each; the force's asked and paid as `i128` each; the last opening's sale, service due, service paid and
/// repayment as `i128` each and its lenders as u32; the memory as a u8 flag and, where set, its three
/// counts as u64, its skips as u32 and its arrears as `i128`; then its claims, counted as u32, each the holder, 32 bytes, then principal, arrears and
/// due, `i128` each.
pub(super) fn append(output: &mut Vec<u8>, books: &[DebtBook]) -> Result<(), MaterialCircuitError> {
    super::try_append_bounded_rows(output, books, MAX_MATERIAL_CIRCUIT_ROWS, |b, book| {
        b.extend_from_slice(&book.account.as_bytes());
        b.extend_from_slice(&book.rate_bps.to_be_bytes());
        b.extend_from_slice(&book.skips.to_be_bytes());
        b.push(book.protects as u8);
        super::append_bounded_rows(b, &book.year, YEAR, |b, received| {
            b.extend_from_slice(&received.micro_units().to_be_bytes());
        })?;
        b.extend_from_slice(&book.force_asked.micro_units().to_be_bytes());
        b.extend_from_slice(&book.force_paid.micro_units().to_be_bytes());
        let last = &book.last;
        for part in [last.sold, last.service_due, last.service_paid, last.repaid] {
            b.extend_from_slice(&part.micro_units().to_be_bytes());
        }
        b.extend_from_slice(&last.lenders.to_be_bytes());
        b.push(u8::from(book.memory.is_some()));
        if let Some(memory) = &book.memory {
            for count in memory.threat {
                b.extend_from_slice(&count.to_be_bytes());
            }
            b.extend_from_slice(&memory.skips.to_be_bytes());
            b.extend_from_slice(&memory.arrears.micro_units().to_be_bytes());
        }
        super::append_bounded_rows(b, &book.claims, MAX_MATERIAL_CIRCUIT_ROWS, |b, claim| {
            b.extend_from_slice(&claim.holder.as_bytes());
            for part in [claim.principal, claim.arrears, claim.due] {
                b.extend_from_slice(&part.micro_units().to_be_bytes());
            }
        })
    })
}

pub(super) fn decode(cursor: &mut Cursor<'_>) -> Result<Vec<DebtBook>, MaterialCircuitError> {
    let books = super::decode_bounded_rows(cursor, MAX_MATERIAL_CIRCUIT_ROWS, |b| {
        Ok(DebtBook {
            account: PublicAccountId::from_bytes(b.array()?),
            rate_bps: b.u32()?,
            skips: b.u16()?,
            protects: DebtOrder::of_tag(b.u8()?).ok_or(MaterialCircuitError::WireEnum)?,
            year: super::decode_bounded_rows(b, YEAR, accounting::decode_currency)?,
            force_asked: accounting::decode_currency(b)?,
            force_paid: accounting::decode_currency(b)?,
            last: {
                let sold = accounting::decode_currency(b)?;
                let service_due = accounting::decode_currency(b)?;
                let service_paid = accounting::decode_currency(b)?;
                let repaid = accounting::decode_currency(b)?;
                DebtPeriod {
                    sold,
                    lenders: b.u32()?,
                    service_due,
                    service_paid,
                    repaid,
                }
            },
            memory: match b.u8()? {
                0 => None,
                1 => Some(DebtMemory {
                    threat: [b.u64()?, b.u64()?, b.u64()?],
                    skips: b.u32()?,
                    arrears: accounting::decode_currency(b)?,
                }),
                _ => return Err(MaterialCircuitError::WireEnum),
            },
            claims: super::decode_bounded_rows(b, MAX_MATERIAL_CIRCUIT_ROWS, |b| {
                Ok(DebtClaim {
                    holder: SiteId::from_bytes(b.array()?),
                    principal: accounting::decode_currency(b)?,
                    arrears: accounting::decode_currency(b)?,
                    due: accounting::decode_currency(b)?,
                })
            })?,
        })
    })?;
    if books.is_empty() {
        return Err(MaterialCircuitError::WireNoncanonical);
    }
    Ok(books)
}
