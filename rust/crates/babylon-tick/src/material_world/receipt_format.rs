//! Canonical material receipt framing selected by the captured company policies.
use super::financial_receipt;
use super::register;
use super::register::{RECEIPT_DOMAIN, RECEIPT_FAMILY_COUNT, RECEIPT_ROW_BYTES};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MaterialReceiptFormat {
    Site,
    Company,
    HouseholdLifecycle,
    /// Format 23: the families of format 22 and, after them, the market's receipt, the households' want and
    /// tier rows, the public program receipts and what the adjustment rules did.
    OpeningRecords,
}
const COMPANY_WIDTHS: [usize; RECEIPT_FAMILY_COUNT + 2] = {
    let mut result = [0; RECEIPT_FAMILY_COUNT + 2];
    let mut i = 0;
    while i < RECEIPT_FAMILY_COUNT {
        result[i] = RECEIPT_ROW_BYTES[i];
        i += 1;
    }
    result[RECEIPT_FAMILY_COUNT] = financial_receipt::COMPANY_BYTES;
    result[RECEIPT_FAMILY_COUNT + 1] = super::basis_receipt::WIDTH;
    result
};
const HOUSEHOLD_WIDTHS: [usize; COMPANY_WIDTHS.len() + 2] = {
    let mut result = [0; COMPANY_WIDTHS.len() + 2];
    let mut i = 0;
    while i < COMPANY_WIDTHS.len() {
        result[i] = COMPANY_WIDTHS[i];
        i += 1;
    }
    result[COMPANY_WIDTHS.len()] = super::lifecycle_receipt::WIDTH;
    result[COMPANY_WIDTHS.len() + 1] = super::lifecycle_receipt::ATTRITION_WIDTH;
    result
};
const OPENING_WIDTHS: [usize; HOUSEHOLD_WIDTHS.len() + 5] = {
    let mut result = [0; HOUSEHOLD_WIDTHS.len() + 5];
    let mut i = 0;
    while i < HOUSEHOLD_WIDTHS.len() {
        result[i] = HOUSEHOLD_WIDTHS[i];
        i += 1;
    }
    result[HOUSEHOLD_WIDTHS.len()] = super::opening_receipt::MARKET_BYTES;
    result[HOUSEHOLD_WIDTHS.len() + 1] = super::opening_receipt::WANT_BYTES;
    result[HOUSEHOLD_WIDTHS.len() + 2] = super::opening_receipt::TIER_BYTES;
    result[HOUSEHOLD_WIDTHS.len() + 3] = super::opening_receipt::PROGRAM_BYTES;
    result[HOUSEHOLD_WIDTHS.len() + 4] = super::adjustment_receipt::ADJUSTMENT_BYTES;
    result
};

impl MaterialReceiptFormat {
    #[must_use]
    pub const fn domain(self) -> &'static [u8] {
        match self {
            Self::Site => RECEIPT_DOMAIN,
            Self::Company => b"babylon.material-tick-receipts.v21\0",
            Self::HouseholdLifecycle => b"babylon.material-tick-receipts.v22\0",
            Self::OpeningRecords => b"babylon.material-tick-receipts.v23\0",
        }
    }
    #[must_use]
    pub const fn version(self) -> u32 {
        match self {
            Self::Site => 20,
            Self::Company => 21,
            Self::HouseholdLifecycle => 22,
            Self::OpeningRecords => 23,
        }
    }
    #[must_use]
    pub const fn widths(self) -> &'static [usize] {
        match self {
            Self::Site => &RECEIPT_ROW_BYTES,
            Self::Company => &COMPANY_WIDTHS,
            Self::HouseholdLifecycle => &HOUSEHOLD_WIDTHS,
            Self::OpeningRecords => &OPENING_WIDTHS,
        }
    }
    #[must_use]
    pub const fn maximum_bytes(self) -> usize {
        match self {
            Self::Site => register::maximum_material_receipt_bytes(),
            Self::Company | Self::HouseholdLifecycle => register::MAX_MATERIAL_TICK_RECEIPT_BYTES,
            // Stored, a family's header is 50 bytes longer than its canonical one. Format 23 gives up that
            // room for its five new families, so its largest register, stored raw, is no larger than
            // format 22's and fits the same column.
            Self::OpeningRecords => {
                register::MAX_MATERIAL_TICK_RECEIPT_BYTES
                    - 50 * (OPENING_WIDTHS.len() - HOUSEHOLD_WIDTHS.len())
            }
        }
    }
    /// The most rows a zero-based family may hold in this format: the register's limit for the families of
    /// format 22, and each new family's own under format 23.
    #[must_use]
    pub const fn row_limit(self, index: usize) -> usize {
        const MARKETS: usize = HOUSEHOLD_WIDTHS.len();
        match (self, index.wrapping_sub(MARKETS)) {
            // One market an offer row at two moments at most; two tier rows a household account.
            (Self::OpeningRecords, 0 | 2) => {
                2 * babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS
            }
            (Self::OpeningRecords, 1) => babylon_material_circuit::MAX_HOUSEHOLD_WANTS,
            (Self::OpeningRecords, 3) => babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS,
            (Self::OpeningRecords, 4) => super::adjustment_receipt::MAX_ADJUSTMENTS_PER_PERIOD,
            _ => register::receipt_row_limit(index),
        }
    }
    /// Whether the format carries the opening's records (format 23).
    #[must_use]
    pub const fn carries_opening_records(self) -> bool {
        matches!(self, Self::OpeningRecords)
    }
    /// Whether the format carries the household lifecycle families (formats 22 and 23).
    #[must_use]
    pub const fn carries_lifecycle(self) -> bool {
        matches!(self, Self::HouseholdLifecycle | Self::OpeningRecords)
    }
    #[must_use]
    pub fn identify(bytes: &[u8]) -> Option<Self> {
        [
            Self::Site,
            Self::Company,
            Self::HouseholdLifecycle,
            Self::OpeningRecords,
        ]
        .into_iter()
        .find(|format| bytes.starts_with(format.domain()))
    }
}
