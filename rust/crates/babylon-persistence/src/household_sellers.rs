//! A household's need of one product, read over the rows of its sellers (rule C8).
//!
//! A product with several sellers holds one purchase row and one demand receipt for each seller. What an
//! account bought of the product is the sum over its rows; the price it paid is the average by units bought
//! (rounded down to a micro); the seller shown is the row of the largest part (ties to the lower site id).
//! A product with one row reads as that row, byte for byte. Every function here is whole numbers; an
//! overflow is refused, never clamped.
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    FinalDemandPrincipalId, GoodId, HouseholdDemandReceipt, HouseholdPurchaseShare, SiteId, UnitId,
};

/// An account's need of one product.
pub(crate) type NeedKey = (FinalDemandPrincipalId, GoodId, UnitId);

/// Why the rows of one need could not be read as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SellerRowsError {
    /// No row of the key.
    Empty,
    /// Rows of one key that differ in the need, the opening stock, the desired quantity or the period.
    Disagree,
    /// A sum or a product passed the integer range.
    Arithmetic,
    /// A seller of a share posts no price.
    NoPrice,
}

/// What one need was asked for, admitted, bought and given back over every seller, and what it cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NeedTotals {
    pub period: u64,
    /// The seller of the row with the largest requested part (ties to the lower site id).
    pub seller: SiteId,
    /// The rows' own count.
    pub rows: usize,
    pub opening_stock: u64,
    pub required: u64,
    pub desired: u64,
    /// The parts asked of the sellers, summed. Units that moved on from a short seller stand in both rows,
    /// so this can pass the need: admitted and fulfilled units count each unit once.
    pub requested: u64,
    pub admitted: u64,
    pub fulfilled: u64,
    pub expired: u64,
    /// `floor(sum(fulfilled x price) / sum(fulfilled))`; the first row's price when nothing was bought.
    pub price_paid: Currency,
}

/// The rows of one key in a receipt list sorted by key: the run found by binary search.
pub(crate) fn rows_of(rows: &[HouseholdDemandReceipt], key: NeedKey) -> &[HouseholdDemandReceipt] {
    let head = |row: &HouseholdDemandReceipt| (row.principal_id, row.good_id, row.unit_id);
    let start = rows.partition_point(|row| head(row) < key);
    let end = rows.partition_point(|row| head(row) <= key);
    &rows[start..end]
}

/// The need read over its rows. Rows of one key agree on the period, the need, the opening stock and the
/// desired quantity (the engine writes them equal on every row of a key); others are refused.
pub(crate) fn totals<'a>(
    rows: impl IntoIterator<Item = &'a HouseholdDemandReceipt>,
) -> Result<NeedTotals, SellerRowsError> {
    let mut rows = rows.into_iter().peekable();
    let first = *rows.peek().ok_or(SellerRowsError::Empty)?;
    let mut total = NeedTotals {
        period: first.period,
        seller: first.retailer_site_id,
        rows: 0,
        opening_stock: first.opening_stock,
        required: first.required_quantity,
        desired: first.desired_quantity,
        requested: 0,
        admitted: 0,
        fulfilled: 0,
        expired: 0,
        price_paid: first.unit_price,
    };
    let mut value: i128 = 0;
    let mut largest = (first.requested_quantity, first.retailer_site_id);
    for row in rows {
        if (
            row.period,
            row.opening_stock,
            row.required_quantity,
            row.desired_quantity,
        ) != (
            total.period,
            total.opening_stock,
            total.required,
            total.desired,
        ) {
            return Err(SellerRowsError::Disagree);
        }
        total.rows += 1;
        for (sum, part) in [
            (&mut total.requested, row.requested_quantity),
            (&mut total.admitted, row.admitted_quantity),
            (&mut total.fulfilled, row.fulfilled_quantity),
            (&mut total.expired, row.expired_quantity),
        ] {
            *sum = sum.checked_add(part).ok_or(SellerRowsError::Arithmetic)?;
        }
        value = i128::from(row.fulfilled_quantity)
            .checked_mul(row.unit_price.micro_units())
            .and_then(|paid| value.checked_add(paid))
            .ok_or(SellerRowsError::Arithmetic)?;
        if (
            row.requested_quantity,
            std::cmp::Reverse(row.retailer_site_id),
        ) > (largest.0, std::cmp::Reverse(largest.1))
        {
            largest = (row.requested_quantity, row.retailer_site_id);
        }
    }
    total.seller = largest.1;
    if total.fulfilled > 0 {
        // Rounded down: the value is not negative (prices are positive).
        total.price_paid =
            Currency::from_micro_units(value.div_euclid(i128::from(total.fulfilled)));
    }
    Ok(total)
}

/// The seller of the largest share of an account's product, and the price the shares make together:
/// `floor(sum(weight x price) / sum(weight))` over the sellers' posted prices. `price_of` answers a
/// seller's posted price, `None` when it posts none. Ties go to the lower site id.
pub(crate) fn largest_share(
    shares: &[HouseholdPurchaseShare],
    price_of: impl Fn(SiteId) -> Option<Currency>,
) -> Result<Option<(SiteId, Currency)>, SellerRowsError> {
    let mut largest: Option<(u64, SiteId)> = None;
    let (mut value, mut weight): (i128, i128) = (0, 0);
    for share in shares {
        let price = price_of(share.seller_site_id).ok_or(SellerRowsError::NoPrice)?;
        value = i128::from(share.weight)
            .checked_mul(price.micro_units())
            .and_then(|part| value.checked_add(part))
            .ok_or(SellerRowsError::Arithmetic)?;
        weight = weight
            .checked_add(i128::from(share.weight))
            .ok_or(SellerRowsError::Arithmetic)?;
        let better = largest.is_none_or(|(held, site)| {
            (share.weight, std::cmp::Reverse(share.seller_site_id))
                > (held, std::cmp::Reverse(site))
        });
        if better {
            largest = Some((share.weight, share.seller_site_id));
        }
    }
    let Some((_, seller)) = largest else {
        return Ok(None);
    };
    // Rounded down: the value is not negative. All weights zero: the largest share's own price.
    let price = match value.checked_div(weight) {
        Some(average) => average,
        None => price_of(seller)
            .ok_or(SellerRowsError::NoPrice)?
            .micro_units(),
    };
    Ok(Some((seller, Currency::from_micro_units(price))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_material_circuit::OrderId;

    fn site(id: u8) -> SiteId {
        SiteId::from_bytes([id; 32])
    }
    fn principal(id: u8) -> FinalDemandPrincipalId {
        FinalDemandPrincipalId::from_bytes([id; 32])
    }
    fn key(id: u8) -> NeedKey {
        (
            principal(id),
            GoodId::from_bytes([7; 32]),
            UnitId::from_bytes([8; 32]),
        )
    }
    fn micros(value: i128) -> Currency {
        Currency::from_micro_units(value)
    }
    /// A receipt row of care for a need of 10 units.
    fn row(
        owner: u8,
        seller: u8,
        requested: u64,
        fulfilled: u64,
        price: i128,
    ) -> HouseholdDemandReceipt {
        let (principal_id, good_id, unit_id) = key(owner);
        HouseholdDemandReceipt {
            period: 3,
            principal_id,
            retailer_site_id: site(seller),
            good_id,
            unit_id,
            order_id: OrderId::from_bytes([seller; 32]),
            opening_stock: 0,
            required_quantity: 10,
            desired_quantity: 10,
            requested_quantity: requested,
            admitted_quantity: fulfilled,
            fulfilled_quantity: fulfilled,
            expired_quantity: 0,
            unit_price: micros(price),
        }
    }

    #[test]
    fn two_rows_of_care_sum_and_average_by_units() {
        let rows = [row(1, 1, 6, 6, 10_000_000), row(1, 2, 4, 4, 12_500_000)];
        let total = totals(&rows).expect("two agreeing rows");
        assert_eq!(
            (
                total.requested,
                total.admitted,
                total.fulfilled,
                total.expired
            ),
            (10, 10, 10, 0)
        );
        // floor((6 x 10 + 4 x 12.50) / 10) = $11 a unit.
        assert_eq!(total.price_paid, micros(11_000_000));
        assert_eq!(total.seller, site(1));
        assert_eq!((total.rows, total.required, total.desired), (2, 10, 10));
    }

    #[test]
    fn the_price_rounds_down_to_a_micro() {
        let rows = [row(1, 1, 1, 1, 1), row(1, 2, 1, 1, 2)];
        // (1 + 2) / 2 = 1.5 micros, floor 1.
        assert_eq!(totals(&rows).expect("rows").price_paid, micros(1));
    }

    #[test]
    fn the_seller_is_the_largest_part_and_a_tie_goes_to_the_lower_site() {
        let rows = [row(1, 5, 4, 4, 1), row(1, 2, 6, 6, 1)];
        assert_eq!(totals(&rows).expect("rows").seller, site(2));
        let tied = [row(1, 9, 5, 5, 1), row(1, 4, 5, 5, 1)];
        assert_eq!(totals(&tied).expect("rows").seller, site(4));
    }

    #[test]
    fn nothing_bought_shows_the_first_rows_posted_price() {
        let rows = [row(1, 1, 6, 0, 10_000_000), row(1, 2, 4, 0, 12_500_000)];
        assert_eq!(totals(&rows).expect("rows").price_paid, micros(10_000_000));
    }

    #[test]
    fn one_row_reads_as_that_row() {
        let one = row(1, 3, 10, 7, 4_000_000);
        let total = totals(std::slice::from_ref(&one)).expect("one row");
        assert_eq!(
            (
                total.seller,
                total.rows,
                total.requested,
                total.admitted,
                total.fulfilled,
                total.price_paid
            ),
            (site(3), 1, 10, 7, 7, micros(4_000_000))
        );
    }

    #[test]
    fn rows_that_disagree_on_the_need_are_refused_and_none_is_empty() {
        let mut odd = row(1, 2, 4, 4, 1);
        odd.required_quantity = 11;
        assert_eq!(
            totals(&[row(1, 1, 6, 6, 1), odd]),
            Err(SellerRowsError::Disagree)
        );
        assert_eq!(totals(&[]), Err(SellerRowsError::Empty));
    }

    #[test]
    fn sums_that_pass_the_range_are_refused() {
        let mut big = row(1, 1, u64::MAX, 0, 1);
        big.desired_quantity = 10;
        assert_eq!(
            totals(&[big, row(1, 2, 1, 0, 1)]),
            Err(SellerRowsError::Arithmetic)
        );
    }

    #[test]
    fn rows_of_finds_the_run_of_a_key() {
        let rows = [
            row(1, 1, 1, 1, 1),
            row(2, 1, 6, 6, 1),
            row(2, 2, 4, 4, 1),
            row(3, 1, 1, 1, 1),
        ];
        // The fixture's principals are ordered by their bytes: 1 < 2 < 3.
        assert_eq!(rows_of(&rows, key(2)).len(), 2);
        assert_eq!(rows_of(&rows, key(3)).len(), 1);
        assert_eq!(rows_of(&rows, key(9)).len(), 0);
    }

    #[test]
    fn the_largest_share_prices_the_shares_together() {
        let (principal_id, good_id, unit_id) = key(1);
        let share = |seller: u8, weight: u64| HouseholdPurchaseShare {
            principal_id,
            seller_site_id: site(seller),
            good_id,
            unit_id,
            weight,
        };
        let posted = |seller: SiteId| {
            if seller == site(1) {
                Some(micros(10_000_000))
            } else if seller == site(2) {
                Some(micros(12_500_000))
            } else {
                None
            }
        };
        // Shares 6 and 4: the first seller, and $11 together.
        let both = [share(1, 6), share(2, 4)];
        assert_eq!(
            largest_share(&both, posted),
            Ok(Some((site(1), micros(11_000_000))))
        );
        // A tie goes to the lower site id.
        let tied = [share(2, 5), share(1, 5)];
        assert_eq!(
            largest_share(&tied, posted).map(|row| row.map(|r| r.0)),
            Ok(Some(site(1)))
        );
        assert_eq!(largest_share(&[], posted), Ok(None));
        // A seller with no posted price is refused.
        assert_eq!(
            largest_share(&[share(3, 1)], posted),
            Err(SellerRowsError::NoPrice)
        );
    }
}
