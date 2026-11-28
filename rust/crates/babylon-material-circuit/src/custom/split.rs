//! A row's weight and the split of an ask by weights.

use crate::MaterialCircuitError;

/// A row's weight today: `floor(weight x min(reach, opening_reach) / opening_reach)`, rounded down. Never above
/// the share; 0 when the seller is shut.
///
/// # Errors
/// `MarketClearingInvariant` for an opening reach of 0; `Arithmetic` if the result does not fit.
#[cfg_attr(not(test), expect(dead_code, reason = "called from Task 5"))]
pub(crate) fn row_weight(
    weight: u64,
    opening_reach: u64,
    reach: u64,
) -> Result<u64, MaterialCircuitError> {
    let product = u128::from(weight)
        .checked_mul(u128::from(reach.min(opening_reach)))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let cut = product
        .checked_div(u128::from(opening_reach))
        .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
    u64::try_from(cut).map_err(|_| MaterialCircuitError::Arithmetic)
}

/// `total` dealt over `weights` (in seller id order): the floors of `total x w / W`, each rounded down, the units
/// left over one each to the largest remainders, the lower index on a tie. All 0 when `W` is 0.
///
/// # Errors
/// `Arithmetic` on overflow.
#[cfg_attr(not(test), expect(dead_code, reason = "called from Task 5"))]
pub(crate) fn largest_remainder(
    total: u128,
    weights: &[u128],
) -> Result<Vec<u128>, MaterialCircuitError> {
    let sum = weights.iter().try_fold(0_u128, |sum, &weight| {
        sum.checked_add(weight)
            .ok_or(MaterialCircuitError::Arithmetic)
    })?;
    if sum == 0 {
        return Ok(vec![0; weights.len()]);
    }
    let mut shares = Vec::with_capacity(weights.len());
    let mut remainders = Vec::with_capacity(weights.len());
    let mut floors = 0_u128;
    for (index, &weight) in weights.iter().enumerate() {
        let product = total
            .checked_mul(weight)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let floor = product.checked_div(sum).unwrap_or(0);
        let remainder = product.checked_rem(sum).unwrap_or(0);
        floors = floors
            .checked_add(floor)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        shares.push(floor);
        remainders.push((std::cmp::Reverse(remainder), index));
    }
    remainders.sort_unstable();
    let left = usize::try_from(
        total
            .checked_sub(floors)
            .ok_or(MaterialCircuitError::Arithmetic)?,
    )
    .map_err(|_| MaterialCircuitError::Arithmetic)?;
    for &(_, index) in remainders.iter().take(left) {
        shares[index] = shares[index]
            .checked_add(1)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(shares)
}
