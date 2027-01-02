//! The adjusted economy (PER-371): what the one setting `[economy_adjustment] enabled = true` asks of the
//! market policy.
//!
//! The country bench reads the same rules and the same count of makers, so the opening and the bench cannot
//! drift apart.
use babylon_material_circuit::{AdjustmentRule, MarketClearingPolicy};

/// The seven adjustment rules of ADR314 and the one on a service's price
/// (D261231-a-service-steps-down-when-its-crew-had-time), in the order of `AdjustmentRule`.
pub const ADJUSTMENT_RULES: [AdjustmentRule; 8] = [
    AdjustmentRule::HiringWithinMeans,
    AdjustmentRule::SeekingInPlace,
    AdjustmentRule::StopWithoutPay,
    AdjustmentRule::RestingPrice,
    AdjustmentRule::OwnerRestart { outlay_periods: 2 },
    AdjustmentRule::GoodsStepDown,
    AdjustmentRule::CompaniesPassOn,
    AdjustmentRule::ServiceStepDownWithSpareCrew,
];

/// The makers of machines a home process gets a way to where the scenario names no number of its own: any
/// maker fills an order (`equipment_from_any_maker`), so a buyer needs makers to choose among (PER-379). It is the
/// most a scenario may name: with three, orders waited at short makers while others' machines stood unsold.
pub const ADJUSTED_EQUIPMENT_MAKERS: u8 = 8;

/// The makers of a stored good a buyer in a county gets a way to, those it was dealt among them: the nearest to it
/// (ADR392 B13). It is the count that ADR466 gives the makers of machines.
pub const ADJUSTED_GOODS_MAKERS: u8 = 8;

/// Turn the adjusted economy on in a market policy: the eight rules, plans from spare money, and the mends
/// of PER-370, PER-378 and PER-379, public accounts that spend their idle cash (PER-380), the restart rules of PER-370,
/// owners who put in the wages of a workplace without cash (PER-370), machines on order at the opening (PER-370),
/// merchants who plan with room and with the hours their offer holds back (PER-370), machines ordered ahead of
/// their end (PER-370), a maker's limits that share one batch's margin (PER-370), services that follow the hours
/// worked, so a struck workplace does not pay for services no one is at work to use (PER-395), and workplaces'
/// standing orders for services served before anyone bids, so no workplace is outbid for its inputs (PER-395), and
/// employers who move pay by a step: a cut where the workplace loses money and seekers would take its jobs, a
/// raise where it cannot fill them and loses none (ADR323 PF4 and ADR474, PER-385), makers who close the gap to their buffer in parts
/// (ADR379), owners who restart a stopped workplace at the size they can pay (ADR380), operating grants that cover
/// a provider's shortfall alone, the rest of a public account's budget offered to its household support, and
/// owners paid without a period cap (ADR381), and workplaces that save for a machine only what they still lack
/// (ADR382), and a budget for each want beside the one for each need, so a market a little short does not take all
/// of its buyers' spare money (ADR389), and a limit on what one unit costs an account, so a shop's last units do
/// not take the budgets of all its households (ADR407).
/// What a maker did not send of a restocking order is asked of the soonest other maker first (ADR392 B13).
/// It leaves `equipment_from_realized_surplus` and
/// `public_budgets_follow_receipts` as they are, with every term the scenario wrote (the paying order, the
/// shares, the reaches and the wants).
pub fn adjust_market_clearing(policy: &mut MarketClearingPolicy) {
    policy.adjustments = ADJUSTMENT_RULES.to_vec();
    policy.plans_from_spare_money = true;
    policy.service_inputs_from_the_market = true;
    policy.equipment_from_any_maker = true;
    policy.equipment_paid_at_delivery = true;
    policy.equipment_from_free_cash = true;
    policy.inputs_follow_labour = true;
    policy.equipment_without_opening_ceiling = true;
    policy.equipment_advance_at_order = true;
    policy.households_budget_each_need = true;
    policy.equipment_fund_before_payout = true;
    policy.restock_moves_to_other_makers = true;
    policy.restock_soonest_maker_first = true;
    policy.public_budgets_spend_idle_cash = true;
    policy.restart_reads_every_supplier = true;
    policy.restart_counts_orders_and_idle_machines = true;
    policy.restart_prices_unoffered_input_free = true;
    policy.owners_put_in_wages = true;
    policy.equipment_on_order_at_opening = true;
    policy.merchants_plan_room = true;
    policy.merchants_plan_held_back = true;
    policy.equipment_ordered_ahead = true;
    policy.services_follow_hours_worked = true;
    policy.hiring_reads_refused_services = true;
    policy.services_serve_workplaces_first = true;
    policy.limits_share_the_margin = true;
    policy.employers_move_pay = true;
    policy.makers_close_the_gap_in_parts = true;
    policy.owners_restart_in_part = true;
    policy.public_grants_cover_shortfalls = true;
    policy.payouts_without_period_cap = true;
    policy.equipment_fund_counts_savings = true;
    policy.households_budget_each_want = true;
    policy.households_limit_each_unit = true;
    policy.hands_go_where_they_pay = true;
    policy.equipment_soonest_maker_first = true;
}
