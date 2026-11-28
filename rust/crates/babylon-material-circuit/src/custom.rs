//! Shared custom: a seller's reach, a row's weight and the split of an account's ask over its rows (C4).
//!
//! An account that buys one product from several sellers holds one row for each (`HouseholdPurchaseShare`).
//! A row's weight is its opening share cut by what its seller can make now against what it could make at the
//! opening, from people and machines only, never from the plan. The ask is dealt over the rows by those weights,
//! whole units, floors plus largest remainder, the lower seller id on a tie.

pub(crate) mod reach;
pub(crate) mod shared;
pub(crate) mod split;

#[expect(unused_imports, reason = "called from Task 5")]
pub(crate) use shared::{CustomKey, SharedCustom};
