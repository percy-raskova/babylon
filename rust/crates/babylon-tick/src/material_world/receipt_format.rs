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
    /// Format 24: the families of format 23 and, after them, what the orders of the period did (ADR323): hours
    /// withheld, rates set, payments from a fund, shares of wages, organization payments, food grown on common land
    /// and people off the job (ADR505). Written only by a period
    /// that has orders.
    Orders,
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

const ORDERS_WIDTHS: [usize; OPENING_WIDTHS.len() + 7] = {
    let mut result = [0; OPENING_WIDTHS.len() + 7];
    let mut i = 0;
    while i < OPENING_WIDTHS.len() {
        result[i] = OPENING_WIDTHS[i];
        i += 1;
    }
    result[OPENING_WIDTHS.len()] = super::order_receipt::WITHHELD_BYTES;
    result[OPENING_WIDTHS.len() + 1] = super::order_receipt::RATE_BYTES;
    result[OPENING_WIDTHS.len() + 2] = super::order_receipt::FUND_PAYMENT_BYTES;
    result[OPENING_WIDTHS.len() + 3] = super::order_receipt::WAGE_SHARE_BYTES;
    result[OPENING_WIDTHS.len() + 4] = super::order_receipt::ORGANIZATION_PAYMENT_BYTES;
    result[OPENING_WIDTHS.len() + 5] = super::order_receipt::COMMON_HARVEST_BYTES;
    result[OPENING_WIDTHS.len() + 6] = super::order_receipt::OFF_THE_JOB_BYTES;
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
            Self::Orders => b"babylon.material-tick-receipts.v24\0",
        }
    }
    #[must_use]
    pub const fn version(self) -> u32 {
        match self {
            Self::Site => 20,
            Self::Company => 21,
            Self::HouseholdLifecycle => 22,
            Self::OpeningRecords => 23,
            Self::Orders => 24,
        }
    }
    #[must_use]
    pub const fn widths(self) -> &'static [usize] {
        match self {
            Self::Site => &RECEIPT_ROW_BYTES,
            Self::Company => &COMPANY_WIDTHS,
            Self::HouseholdLifecycle => &HOUSEHOLD_WIDTHS,
            Self::OpeningRecords => &OPENING_WIDTHS,
            Self::Orders => &ORDERS_WIDTHS,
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
            // Format 24 gives up the same room for its seven more families.
            Self::Orders => {
                register::MAX_MATERIAL_TICK_RECEIPT_BYTES
                    - 50 * (ORDERS_WIDTHS.len() - HOUSEHOLD_WIDTHS.len())
            }
        }
    }
    /// The zero-based index of the local fulfillment family.
    const LOCAL_FULFILLMENTS: usize = 7;
    /// The zero-based indices of the first and last family that hold a row a freight lot or its order:
    /// dispatches, losses, arrivals, deliveries and realizations.
    const FREIGHT: (usize, usize) = (1, 5);
    /// The most rows a zero-based family may hold in this format: the register's limit for the families of
    /// format 22, and each new family's own under format 23.
    #[must_use]
    pub const fn row_limit(self, index: usize) -> usize {
        const MARKETS: usize = HOUSEHOLD_WIDTHS.len();
        match (self, index.wrapping_sub(MARKETS)) {
            // One market an offer row at two moments at most; two tier rows a household account.
            (Self::OpeningRecords | Self::Orders, 0 | 2) => {
                2 * babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS
            }
            (Self::OpeningRecords | Self::Orders, 1) => {
                babylon_material_circuit::MAX_HOUSEHOLD_WANTS
            }
            (Self::OpeningRecords | Self::Orders, 3) => {
                babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS
            }
            (Self::OpeningRecords | Self::Orders, 4) => {
                super::adjustment_receipt::MAX_ADJUSTMENTS_PER_PERIOD
            }
            // One withheld row a member on the rolls, as the member receipts are limited.
            (Self::Orders, 5) => babylon_material_circuit::MAX_STAFFING_MEMBERS,
            // One rate row a workplace and unit, as the employment rows are limited.
            // One payment row an organization and household, as the household rows are limited.
            // One share row a household and organization, as the household rows are limited.
            // One organization payment row an organization and payee, as the account rows are limited.
            // One harvest row a household and good, as the household rows are limited.
            // One row of people off the job an organization and member, as the account rows are limited.
            (Self::Orders, 6..=11) => babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS,
            // Local fulfillments (family 7): one hand-over a household need row and one a want row, the
            // override the opening's records planned (ADR376). The national country opens at 61,630 of the old
            // 65,536, so a household that buys a little more overran it.
            (Self::OpeningRecords | Self::Orders, _) if index == Self::LOCAL_FULFILLMENTS => {
                babylon_material_circuit::MAX_HOUSEHOLD_NEEDS
                    + babylon_material_circuit::MAX_HOUSEHOLD_WANTS
            }
            // The freight families: a row a lot, so they are limited as the state's lots are (ADR378). The
            // national country opens at 59,810 dispatches of the old 65,536.
            (Self::OpeningRecords | Self::Orders, _)
                if index >= Self::FREIGHT.0 && index <= Self::FREIGHT.1 =>
            {
                babylon_material_circuit::MAX_FREIGHT_LOTS
            }
            _ => register::receipt_row_limit(index),
        }
    }
    /// Whether the format carries the opening's records (formats 23 and 24).
    #[must_use]
    pub const fn carries_opening_records(self) -> bool {
        matches!(self, Self::OpeningRecords | Self::Orders)
    }
    /// Whether the format carries the household lifecycle families (formats 22, 23 and 24).
    #[must_use]
    pub const fn carries_lifecycle(self) -> bool {
        matches!(
            self,
            Self::HouseholdLifecycle | Self::OpeningRecords | Self::Orders
        )
    }
    /// Whether the format carries what the orders of the period did (format 24).
    #[must_use]
    pub const fn carries_orders(self) -> bool {
        matches!(self, Self::Orders)
    }
    #[must_use]
    pub fn identify(bytes: &[u8]) -> Option<Self> {
        [
            Self::Site,
            Self::Company,
            Self::HouseholdLifecycle,
            Self::OpeningRecords,
            Self::Orders,
        ]
        .into_iter()
        .find(|format| bytes.starts_with(format.domain()))
    }
}

#[cfg(test)]
mod tests {
    use super::MaterialReceiptFormat;

    #[test]
    fn formats_23_and_24_hold_a_local_hand_over_for_every_need_and_want_row() {
        let wide = babylon_material_circuit::MAX_HOUSEHOLD_NEEDS
            + babylon_material_circuit::MAX_HOUSEHOLD_WANTS;
        assert_eq!(wide, 393_216);
        for format in [
            MaterialReceiptFormat::OpeningRecords,
            MaterialReceiptFormat::Orders,
        ] {
            assert_eq!(format.row_limit(7), wide);
            assert_eq!(
                format.row_limit(8),
                crate::material_world::receipt_row_limit(8),
                "local transfers keep theirs"
            );
        }
        for format in [
            MaterialReceiptFormat::Site,
            MaterialReceiptFormat::Company,
            MaterialReceiptFormat::HouseholdLifecycle,
        ] {
            assert_eq!(format.row_limit(7), 65_536, "formats 20 to 22 keep theirs");
        }
    }

    #[test]
    fn formats_23_and_24_hold_a_freight_row_for_every_lot() {
        for format in [
            MaterialReceiptFormat::OpeningRecords,
            MaterialReceiptFormat::Orders,
        ] {
            assert_eq!(format.row_limit(0), 65_536, "production keeps its own");
            for family in 1..=5 {
                assert_eq!(
                    format.row_limit(family),
                    babylon_material_circuit::MAX_FREIGHT_LOTS
                );
            }
        }
        for format in [
            MaterialReceiptFormat::Site,
            MaterialReceiptFormat::Company,
            MaterialReceiptFormat::HouseholdLifecycle,
        ] {
            for family in 1..=5 {
                assert_eq!(format.row_limit(family), 65_536);
            }
        }
    }
}
