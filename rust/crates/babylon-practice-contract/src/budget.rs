//! Pure checked `ActionBudget` storage.

use crate::PracticeContractError;

/// Convert one canonical binary64 `ActionBudget` storage value to `u32`.
///
/// # Errors
///
/// Returns the exact governed storage refusal for non-finite, negative,
/// fractional, out-of-range, or non-canonical storage.
pub fn read_action_budget(storage: f64) -> Result<u32, PracticeContractError> {
    if !storage.is_finite() {
        return Err(PracticeContractError::PracticeBudgetNonfinite);
    }
    if storage < 0.0 {
        return Err(PracticeContractError::PracticeBudgetNegative);
    }
    if storage.fract() != 0.0 {
        return Err(PracticeContractError::PracticeBudgetFractional);
    }
    if storage > f64::from(u32::MAX) {
        return Err(PracticeContractError::PracticeBudgetRange);
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the bounded fixture index is range-checked before narrowing; the value is non-negative before the unsigned cast"
    )]
    let value = storage as u32;
    if storage.to_bits() != f64::from(value).to_bits() {
        return Err(PracticeContractError::PracticeBudgetRoundtrip);
    }
    Ok(value)
}

/// Convert one `u32` `ActionBudget` to its exact canonical binary64 storage.
#[must_use]
pub fn write_action_budget(value: u32) -> f64 {
    f64::from(value)
}
