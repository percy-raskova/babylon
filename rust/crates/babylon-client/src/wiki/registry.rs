//! The wiki card inventory: one line per shipped card, in page order.
//!
//! Adding a card is one new file under `cards/`, its module declaration in
//! `cards.rs`, and one line here. No other wiki file changes for a new card.

use super::card::CardSpec;

/// Every shipped card, in the order pages render them.
pub const WIKI_CARDS: &[CardSpec] = &[
    super::cards::business_identity::SPEC,
    super::cards::business_balance_sheet::SPEC,
    super::cards::business_income::SPEC,
    super::cards::business_cash_flow::SPEC,
    super::cards::business_accounts::SPEC,
    super::cards::business_bills::SPEC,
    super::cards::business_sites::SPEC,
    super::cards::business_stock::SPEC,
    super::cards::business_cover::SPEC,
    super::cards::business_staff::SPEC,
    super::cards::business_hours::SPEC,
    super::cards::business_money_use::SPEC,
    super::cards::business_money_flows::SPEC,
    super::cards::business_procurement::SPEC,
    super::cards::business_work_change::SPEC,
    super::cards::organization_report::SPEC,
    super::cards::country_work_change::SPEC,
    super::cards::country_bills::SPEC,
    super::cards::county_work_change::SPEC,
    super::cards::county_commutes::SPEC,
    super::cards::county_utilities::SPEC,
    super::cards::county_land::SPEC,
    super::cards::county_industries::SPEC,
    super::cards::agency_record::SPEC,
    super::cards::agency_acts::SPEC,
    super::cards::stoppage_call::SPEC,
    super::cards::stoppage_record::SPEC,
    super::cards::class_standing::SPEC,
    super::cards::class_ties::SPEC,
];
