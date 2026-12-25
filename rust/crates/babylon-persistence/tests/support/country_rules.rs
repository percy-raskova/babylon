//! The rule sets of the country bench: the price of a short market, and the adjustment rules each
//! set asks for.
use super::country_bench::{BenchError, Parts, RuleSet};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AdjustmentRule, GoodId, LogisticsNodeId, MarketClearingPolicy, UnitId,
};
use babylon_persistence::economic_catalog::{EconomicCatalogError, EconomicOpening};
use babylon_persistence::national_economy::ADJUSTMENT_RULES;
use std::collections::{BTreeMap, BTreeSet};

/// The seven products in the order a buyer's purse reaches them (price plan Task 8, decision 1).
pub const PAYING_ORDER: [&str; 7] = [
    "food",
    "materials",
    "utility",
    "housing",
    "household_services",
    "business_services",
    "resources",
];

/// The policy of a set, or `None` for the baseline. Labels are `CommodityLabel.key`.
///
/// # Errors
/// `BenchError::Opening` when a product of the paying order has no label in the opening.
pub fn market_policy(
    opening: &EconomicOpening,
    set: RuleSet,
) -> Result<Option<MarketClearingPolicy>, BenchError> {
    if let Some(own) = &opening.market_clearing {
        // The scenario names its own order of paying: the baseline and the market alone keep its
        // policy untouched, the other sets add their rules to it.
        let mut policy = own.clone();
        if !matches!(set, RuleSet::None | RuleSet::Market) {
            policy.plans_from_spare_money = true;
            policy.adjustments = rules_of(set);
        }
        policy.service_inputs_from_the_market = mended(set);
        ask_parts(&mut policy, set, opening);
        return Ok(Some(policy));
    }
    if matches!(set, RuleSet::None) {
        return Ok(None);
    }
    let labels: BTreeMap<&str, (GoodId, UnitId)> = opening
        .commodity_labels
        .iter()
        .map(|row| (row.key.as_str(), (row.good_id, row.unit_id)))
        .collect();
    let mut paying_order = Vec::with_capacity(PAYING_ORDER.len());
    for key in PAYING_ORDER {
        let found = labels
            .get(key)
            .ok_or(BenchError::Opening(EconomicCatalogError::Opening(
                "a product of the paying order has no commodity label",
            )))?;
        paying_order.push(*found);
    }
    let mut policy = MarketClearingPolicy {
        paying_order,
        household_wants: Vec::new(),
        plans_from_spare_money: !matches!(set, RuleSet::Market),
        service_inputs_from_the_market: mended(set),
        equipment_from_free_cash: false,
        equipment_from_any_maker: false,
        inputs_follow_labour: false,
        equipment_paid_at_delivery: false,
        equipment_without_opening_ceiling: false,
        equipment_from_realized_surplus: false,
        public_budgets_follow_receipts: false,
        equipment_advance_at_order: false,
        households_budget_each_need: false,
        equipment_fund_before_payout: false,
        restock_moves_to_other_makers: false,
        restock_soonest_maker_first: false,
        restock_reaches_between: Vec::new(),
        public_budgets_spend_idle_cash: false,
        restart_reads_every_supplier: false,
        restart_prices_unoffered_input_free: false,
        owners_put_in_wages: false,
        equipment_on_order_at_opening: false,
        merchants_plan_room: false,
        merchants_plan_held_back: false,
        equipment_ordered_ahead: false,
        mechanize_on_reinvest: false,
        mechanization: Vec::new(),
        mechanization_industries: Vec::new(),
        services_follow_hours_worked: false,
        services_serve_workplaces_first: false,
        bills_between_businesses: false,
        limits_share_the_margin: false,
        restock_by_shares: false,
        employers_move_pay: false,
        makers_close_the_gap_in_parts: false,
        owners_restart_in_part: false,
        public_grants_cover_shortfalls: false,
        payouts_without_period_cap: false,
        equipment_fund_counts_savings: false,
        households_budget_each_want: false,
        households_limit_each_unit: false,
        hands_go_where_they_pay: false,
        public_debt: None,
        household_shares: Vec::new(),
        seller_reaches: Vec::new(),
        adjustments: rules_of(set),
    };
    ask_parts(&mut policy, set, opening);
    Ok(Some(policy))
}

/// Whether a set buys service inputs from the market (PER-370).
const fn mended(set: RuleSet) -> bool {
    matches!(
        set,
        RuleSet::CountryMarketInputs | RuleSet::CountryMended(_)
    )
}

/// The rules of PER-379 and PER-380 a set asks for; every other set asks for none.
fn ask_parts(policy: &mut MarketClearingPolicy, set: RuleSet, opening: &EconomicOpening) {
    let RuleSet::CountryMended(parts) = set else {
        return;
    };
    policy.equipment_from_any_maker = parts.has(Parts::ANY_MAKER);
    policy.equipment_paid_at_delivery = parts.has(Parts::PAID_AT_DELIVERY);
    policy.equipment_from_free_cash = parts.has(Parts::FREE_CASH);
    policy.inputs_follow_labour = parts.has(Parts::FOLLOW_LABOUR);
    policy.equipment_without_opening_ceiling = parts.has(Parts::NO_CEILING);
    policy.equipment_from_realized_surplus = parts.has(Parts::FROM_SURPLUS);
    policy.public_budgets_follow_receipts = parts.has(Parts::BUDGETS_FOLLOW_RECEIPTS);
    policy.equipment_advance_at_order = parts.has(Parts::EQUIPMENT_ADVANCE);
    policy.households_budget_each_need = parts.has(Parts::NEED_BUDGET);
    policy.equipment_fund_before_payout = parts.has(Parts::EQUIPMENT_FUND);
    policy.restock_moves_to_other_makers = parts.has(Parts::RESTOCK_MOVES);
    policy.restock_soonest_maker_first = parts.has(Parts::RESTOCK_MOVES);
    policy.restock_reaches_between = if parts.has(Parts::RESTOCK_MOVES) {
        counties_places(opening)
    } else {
        Vec::new()
    };
    policy.public_budgets_spend_idle_cash = parts.has(Parts::IDLE_PUBLIC_CASH);
    policy.restart_reads_every_supplier = parts.has(Parts::RESTART_SUPPLIERS);
    policy.restart_prices_unoffered_input_free = parts.has(Parts::RESTART_UNOFFERED);
    policy.owners_put_in_wages = parts.has(Parts::OWNER_WAGES);
    policy.equipment_on_order_at_opening = parts.has(Parts::ON_ORDER_AT_OPENING);
    policy.merchants_plan_room = parts.has(Parts::PLAN_ROOM);
    policy.merchants_plan_held_back = parts.has(Parts::PLAN_HELD_BACK);
    policy.equipment_ordered_ahead = parts.has(Parts::EQUIPMENT_AHEAD);
    policy.limits_share_the_margin = parts.has(Parts::SHARED_MARGIN);
    policy.services_follow_hours_worked = parts.has(Parts::HOURS_WORKED);
    policy.services_serve_workplaces_first = parts.has(Parts::WORKPLACES_FIRST);
    policy.employers_move_pay = parts.has(Parts::EMPLOYERS_MOVE_PAY);
    policy.makers_close_the_gap_in_parts = parts.has(Parts::GAP_IN_PARTS);
    policy.owners_restart_in_part = parts.has(Parts::RESTART_IN_PART);
    policy.public_grants_cover_shortfalls = parts.has(Parts::GRANTS_COVER_NEEDS);
    policy.payouts_without_period_cap = parts.has(Parts::NO_PAYOUT_CAP);
    policy.equipment_fund_counts_savings = parts.has(Parts::FUND_COUNTS_SAVINGS);
    policy.households_budget_each_want = parts.has(Parts::WANT_BUDGET);
    policy.households_limit_each_unit = parts.has(Parts::UNIT_LIMIT);
    policy.hands_go_where_they_pay = parts.has(Parts::HANDS_PAY);
}

/// The places of the counties' workplaces, in order.
fn counties_places(opening: &EconomicOpening) -> Vec<LogisticsNodeId> {
    let places: BTreeSet<LogisticsNodeId> = opening
        .sites
        .iter()
        .filter(|site| matches!(site.location, EconomicLocation::County(_)))
        .map(|site| site.logistics_node_id)
        .collect();
    places.into_iter().collect()
}

/// The adjustment rules of a set, in the order of `AdjustmentRule`. The stop rule needs the seekers, so
/// it is in the set that has them.
pub fn rules_of(set: RuleSet) -> Vec<AdjustmentRule> {
    match set {
        RuleSet::None | RuleSet::Market => Vec::new(),
        RuleSet::NoSeekers => vec![
            AdjustmentRule::HiringWithinMeans,
            AdjustmentRule::RestingPrice,
            AdjustmentRule::GoodsStepDown,
        ],
        RuleSet::AllSix | RuleSet::AllSixWithBenefits => vec![
            AdjustmentRule::HiringWithinMeans,
            AdjustmentRule::SeekingInPlace,
            AdjustmentRule::StopWithoutPay,
            AdjustmentRule::RestingPrice,
            AdjustmentRule::OwnerRestart { outlay_periods: 2 },
            AdjustmentRule::GoodsStepDown,
        ],
        // The opening's own list (PER-371): the setting of the adjusted economy asks for the same rules.
        RuleSet::Country | RuleSet::CountryMarketInputs | RuleSet::CountryMended(_) => {
            ADJUSTMENT_RULES.to_vec()
        }
    }
}
