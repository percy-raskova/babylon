//! The wiki card inventory: one line per shipped card, in page order.
//!
//! Adding a card is writing its file under `cards/` and adding one line
//! here. Nothing else in the wiki changes for a new card.

use super::card::CardSpec;

/// Every shipped card, in the order pages render them.
pub const WIKI_CARDS: &[CardSpec] = &[
    super::cards::business_balance_sheet::SPEC,
    super::cards::business_income::SPEC,
    super::cards::business_cash_flow::SPEC,
];
