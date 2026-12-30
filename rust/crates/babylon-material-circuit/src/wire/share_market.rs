//! The share market as the state frame's last tail, which adds 300 to its version, and its terms in the catalog.
use super::accounting;
use super::Cursor;
use crate::{
    CompanyId, CorridorId, MaterialCircuitError, ShareLine, ShareLineId, ShareMarket,
    ShareMarketTerms, YearlyPace, MAX_MATERIAL_CIRCUIT_ROWS,
};

/// The index as u64, then the lines, counted as u32: each its kind as one byte, its id, 32 bytes, then its books,
/// its yearly sales, costs and other gains, its price and its remembered price, `i128` each.
pub(super) fn append(
    output: &mut Vec<u8>,
    market: &ShareMarket,
) -> Result<(), MaterialCircuitError> {
    output.extend_from_slice(&market.index.to_be_bytes());
    super::append_bounded_rows(
        output,
        &market.lines,
        MAX_MATERIAL_CIRCUIT_ROWS,
        |bytes, line| {
            let (kind, id) = match line.id {
                ShareLineId::Company(company) => (1, company.as_bytes()),
                ShareLineId::PlantsAbroad(lane) => (2, lane.as_bytes()),
            };
            bytes.push(kind);
            bytes.extend_from_slice(&id);
            for amount in [
                line.books,
                line.pace.sales,
                line.pace.costs,
                line.pace.other,
                line.price,
                line.remembered,
            ] {
                bytes.extend_from_slice(&amount.micro_units().to_be_bytes());
            }
        },
    )
}

pub(super) fn decode(cursor: &mut Cursor<'_>) -> Result<ShareMarket, MaterialCircuitError> {
    Ok(ShareMarket {
        index: cursor.u64()?,
        lines: super::decode_bounded_rows(cursor, MAX_MATERIAL_CIRCUIT_ROWS, |bytes| {
            let kind = bytes.u8()?;
            let id = bytes.array()?;
            Ok(ShareLine {
                id: match kind {
                    1 => ShareLineId::Company(CompanyId::from_bytes(id)),
                    2 => ShareLineId::PlantsAbroad(CorridorId::from_bytes(id)),
                    _ => return Err(MaterialCircuitError::WireEnum),
                },
                books: accounting::decode_currency(bytes)?,
                pace: YearlyPace {
                    sales: accounting::decode_currency(bytes)?,
                    costs: accounting::decode_currency(bytes)?,
                    other: accounting::decode_currency(bytes)?,
                },
                price: accounting::decode_currency(bytes)?,
                remembered: accounting::decode_currency(bytes)?,
            })
        })?,
    })
}

/// The loan rate, the opening's years of profit, the trust in a rise, the most over what profit bears and the least
/// of the books as u32 each, the opening period as u64 and the index's members as u32; then the regions abroad,
/// counted as u32: each its lane, 32 bytes, and its plants, counted as u32, each its site, 32 bytes, and its shares
/// and the plant's in all as u64.
pub(super) fn append_terms(
    output: &mut Vec<u8>,
    terms: &ShareMarketTerms,
) -> Result<(), MaterialCircuitError> {
    for value in [
        terms.loan_rate_ppm,
        terms.opening_years,
        terms.trust_in_rise_ppm,
        terms.most_over_profit_ppm,
        terms.least_of_books_ppm,
    ] {
        output.extend_from_slice(&value.to_be_bytes());
    }
    output.extend_from_slice(&terms.opens_at.to_be_bytes());
    output.extend_from_slice(&terms.index_members.to_be_bytes());
    super::try_append_bounded_rows(
        output,
        &terms.plants_abroad,
        MAX_MATERIAL_CIRCUIT_ROWS,
        |bytes, region| {
            bytes.extend_from_slice(&region.lane.as_bytes());
            super::append_bounded_rows(
                bytes,
                &region.plants,
                MAX_MATERIAL_CIRCUIT_ROWS,
                |bytes, plant| {
                    bytes.extend_from_slice(&plant.site.as_bytes());
                    bytes.extend_from_slice(&plant.shares.to_be_bytes());
                    bytes.extend_from_slice(&plant.of.to_be_bytes());
                },
            )
        },
    )
}
