//! Compact shared recipes and household needs; no site gets its own template copy.
use super::technique::PeripheryHours;
use super::{markets, technique, Builder, NationalOpeningError, Result};
use crate::economic_catalog::{
    CommodityAmount, CommodityLabel, HouseholdNeedCoefficient, HouseholdTemplate,
    HouseholdTemplateId, LaborRequirement, RecipeTemplate, RecipeTemplateId,
};
use crate::national_economy::grain::{FinancialDomainId, ReservePosition};
use crate::national_economy::{GameHandling, GameWant, NationalGamePolicy};
use babylon_kernel::economic_identity::{EconomicFunction, TradeSet};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::HouseholdNeedBasis;
use babylon_material_circuit::{
    AccountId, CommodityDefinition, CommodityKind, FinalDemandPrincipalId, HouseholdKind,
    HouseholdWant, MarketClearingPolicy, ShareMarketTerms, UnitId, WantTier, MAX_HOUSEHOLD_WANTS,
    WANT_SCALE_ONE_BPS,
};
use std::collections::BTreeMap;

type Templates = (
    Vec<CommodityDefinition>,
    Vec<CommodityLabel>,
    Vec<RecipeTemplate>,
    Vec<HouseholdTemplate>,
);

/// The recipe id of a trade is its position in the scenario's trade list, plus one.
pub(super) fn recipe_id(trades: TradeSet, function: EconomicFunction) -> Result<RecipeTemplateId> {
    let index = trades
        .functions()
        .iter()
        .position(|f| *f == function)
        .ok_or(NationalOpeningError::Policy)?;
    Ok(RecipeTemplateId(
        u16::try_from(index + 1).map_err(|_| NationalOpeningError::Arithmetic)?,
    ))
}

pub(super) fn compile(
    policy: &NationalGamePolicy,
    unit: UnitId,
    periphery_hours: &PeripheryHours,
) -> Result<Templates> {
    let commodities = policy
        .commodities
        .values()
        .map(|g| CommodityDefinition {
            good_id: g.good_id,
            unit_id: g.unit_id,
            kind: g.kind,
        })
        .collect();
    let labels = policy
        .commodities
        .iter()
        .map(|(key, g)| CommodityLabel {
            good_id: g.good_id,
            unit_id: g.unit_id,
            key: key.clone(),
            label: g.label.clone(),
            unit_label: g.unit_label.clone(),
        })
        .collect();
    let recipes = policy
        .recipes
        .iter()
        .map(|(function, recipe)| {
            Ok(RecipeTemplate {
                id: recipe_id(policy.trades, *function)?,
                output: commodity(policy, &recipe.output, recipe.output_units_per_batch)?,
                inputs: recipe
                    .inputs
                    .iter()
                    .map(|(key, n)| commodity(policy, key, *n))
                    .collect::<Result<Vec<_>>>()?,
                stops: recipe
                    .inputs
                    .keys()
                    .filter_map(|key| {
                        let stop = policy.missing_goods.get(&(*function, key.clone()))?;
                        let good = policy.commodities.get(key)?;
                        Some(((good.good_id, good.unit_id), *stop))
                    })
                    .collect(),
                labor: Some(LaborRequirement {
                    unit_id: unit,
                    hours_per_batch: recipe.labor_hours_per_batch,
                }),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut recipes = recipes;
    let periphery = technique::periphery_templates(policy, periphery_hours, &recipes)?;
    recipes.extend(periphery);
    let needs = policy
        .household_needs
        .iter()
        .map(|n| {
            let good = policy
                .commodities
                .get(&n.key)
                .ok_or(NationalOpeningError::Policy)?;
            Ok(HouseholdNeedCoefficient {
                good_id: good.good_id,
                unit_id: good.unit_id,
                basis: n.basis,
                units_per_basis: n.units_per_basis,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let person_needs = needs
        .iter()
        .filter(|n| n.basis == HouseholdNeedBasis::Persons)
        .cloned()
        .collect();
    let periphery_households = technique::periphery_households(policy, periphery_hours, &needs)?;
    let mut households = vec![
        HouseholdTemplate {
            id: HouseholdTemplateId(1),
            needs,
        },
        HouseholdTemplate {
            id: HouseholdTemplateId(2),
            needs: person_needs,
        },
    ];
    households.extend(periphery_households);
    Ok((commodities, labels, recipes, households))
}
fn commodity(policy: &NationalGamePolicy, key: &str, quantity: u64) -> Result<CommodityAmount> {
    let good = policy
        .commodities
        .get(key)
        .ok_or(NationalOpeningError::Policy)?;
    if quantity == 0 {
        return Err(NationalOpeningError::Policy);
    }
    Ok(CommodityAmount {
        good_id: good.good_id,
        unit_id: good.unit_id,
        quantity,
    })
}

/// The products that clear by price, in the policy's order of paying: `None` for a policy with no order
/// (schema 7 and earlier). No wants (stage 5); no plans from spare money and no adjustment rule unless the
/// scenario asks for the adjusted economy (`[economy_adjustment]`, PER-371). The country bench turns rules
/// on itself.
pub(super) fn market_clearing(policy: &NationalGamePolicy) -> Result<Option<MarketClearingPolicy>> {
    let Some(order) = &policy.markets.paying_order else {
        // Admission lets the setting through under schema 8 only, where the order is always written.
        if policy.economy_adjustment {
            return Err(NationalOpeningError::Policy);
        }
        return Ok(None);
    };
    let paying_order = order
        .iter()
        .map(|key| {
            let good = policy
                .commodities
                .get(key)
                .ok_or(NationalOpeningError::Policy)?;
            Ok((good.good_id, good.unit_id))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut clearing = MarketClearingPolicy {
        paying_order,
        household_wants: vec![],
        plans_from_spare_money: false,
        service_inputs_from_the_market: false,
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
        public_budgets_spend_idle_cash: false,
        restart_reads_every_supplier: false,
        restart_counts_orders_and_idle_machines: false,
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
        hiring_reads_refused_services: false,
        services_serve_workplaces_first: false,
        bills_between_businesses: false,
        limits_share_the_margin: false,
        restock_by_shares: true,
        employers_move_pay: false,
        makers_close_the_gap_in_parts: false,
        owners_restart_in_part: false,
        public_grants_cover_shortfalls: false,
        payouts_without_period_cap: false,
        equipment_fund_counts_savings: false,
        households_budget_each_want: false,
        households_limit_each_unit: false,
        hands_go_where_they_pay: false,
        equipment_soonest_maker_first: false,
        growth_out_of_surplus: None,
        public_debt: None,
        share_market: None,
        household_shares: Vec::new(),
        seller_reaches: Vec::new(),
        adjustments: vec![],
    };
    if policy.economy_adjustment {
        super::adjusted::adjust_market_clearing(&mut clearing);
    }
    clearing.growth_out_of_surplus = policy.growth;
    clearing.bills_between_businesses = policy.credit.bills;
    // Public debt (ADR362): the terms; the City PD's capture names the borrower and its lenders.
    clearing.public_debt =
        policy
            .credit
            .public_debt
            .map(|debt| babylon_material_circuit::PublicDebtTerms {
                base_rate_bps: debt.base_rate_bps,
                step_bps: debt.step_bps,
                highest_rate_bps: debt.highest_rate_bps,
                bound_periods: debt.bound_periods,
                opening_debt: debt.opening_debt,
                borrowers: Vec::new(),
            });
    // The share market: the terms; the plants held abroad join them once every claim is dealt.
    clearing.share_market = policy.credit.share_market.map(|market| ShareMarketTerms {
        loan_rate_ppm: market.loan_rate_bps * PPM_PER_BPS,
        opening_years: market.opening_years,
        trust_in_rise_ppm: market.trust_in_rise_bps * PPM_PER_BPS,
        most_over_profit_ppm: market.most_over_profit_bps * PPM_PER_BPS,
        least_of_books_ppm: market.least_of_books_bps * PPM_PER_BPS,
        opens_at: market.opens_at,
        index_members: market.index_members,
        plants_abroad: Vec::new(),
    });
    Ok(Some(clearing))
}

/// The parts per million in a basis point.
const PPM_PER_BPS: u32 = 100;

/// The scale an account's want row carries: a luxury of an account named in the luxury scales has
/// its scale, every other row (a comfort, an account with no scale) 10,000.
pub(super) fn want_scale(want: &GameWant, scale_bps: Option<u32>) -> u32 {
    scale_bps
        .filter(|_| want.tier == WantTier::Luxury)
        .unwrap_or(WANT_SCALE_ONE_BPS)
}

/// What an account wants of one row, as the engine counts it: `floor(units x count x bps / 10_000)`, with
/// `units` the row's units per basis at the account's place (`technique::basket_units`) and `count` the
/// account's persons or households by the row's basis. It equals `HouseholdWant::quantity` on the same figures.
pub(super) fn want_quantity(
    want: &GameWant,
    units: u64,
    count: u64,
    scale_bps: Option<u32>,
) -> Result<u64> {
    let rows = super::quantity(count, units)?;
    let bps = want_scale(want, scale_bps);
    if bps == WANT_SCALE_ONE_BPS {
        return Ok(rows);
    }
    let scaled = u128::from(rows) * u128::from(bps) / u128::from(WANT_SCALE_ONE_BPS);
    u64::try_from(scaled).map_err(|_| NationalOpeningError::Arithmetic)
}

/// The wants of every household account of the opening, in canonical order (principal, tier, good,
/// unit), each scaled by the account's luxury scale, if the scenario names one, and in a periphery region
/// lowered as its needs are (`technique::basket_units`).
/// A want on the households of a collective residence is left out, as a household need is.
pub(super) fn household_wants(builder: &Builder<'_>) -> Result<Vec<HouseholdWant>> {
    let policy = builder.policy;
    let scales = &builder.luxury_scales;
    let mut rows = Vec::new();
    for household in &builder.opening.households {
        for want in &policy.household_wants {
            if household.kind == HouseholdKind::CollectiveResidence
                && want.basis == HouseholdNeedBasis::Households
            {
                continue;
            }
            let good = policy
                .commodities
                .get(&want.key)
                .ok_or(NationalOpeningError::Policy)?;
            rows.push(HouseholdWant {
                principal_id: household.principal_id,
                tier: want.tier,
                good_id: good.good_id,
                unit_id: good.unit_id,
                basis: want.basis,
                units_per_basis: technique::basket_units(
                    builder,
                    household.location,
                    household.kind,
                    &want.key,
                    want.units_per_basis,
                )?,
                scale_bps: want_scale(want, scales.get(&household.principal_id).copied()),
            });
        }
    }
    if rows.len() > MAX_HOUSEHOLD_WANTS {
        return Err(NationalOpeningError::Bounds);
    }
    rows.sort_unstable_by_key(|w| (w.principal_id, w.tier, w.good_id, w.unit_id));
    Ok(rows)
}

/// The storable goods the shop handles: every storable good a need or a want names, needs first in
/// their order, with its handling.
pub(super) fn shop_goods(policy: &NationalGamePolicy) -> Result<Vec<(String, GameHandling)>> {
    let keys = policy
        .household_needs
        .iter()
        .map(|need| &need.key)
        .chain(policy.household_wants.iter().map(|want| &want.key));
    let mut goods: Vec<(String, GameHandling)> = Vec::new();
    for key in keys {
        let good = policy
            .commodities
            .get(key)
            .ok_or(NationalOpeningError::Policy)?;
        if matches!(good.kind, CommodityKind::Storable { .. }) && !goods.iter().any(|g| &g.0 == key)
        {
            goods.push((key.clone(), markets::handling(policy, key)?));
        }
    }
    Ok(goods)
}

/// A part's label in the scenario: its hub's geoid, then `/<position>` for a part with a position;
/// a counterpart's key; a dependency's code.
pub(super) fn part_label(domain: FinancialDomainId) -> String {
    match domain.location {
        EconomicLocation::County(county) => {
            let hub = county.geoid().as_str().to_owned();
            match domain.representative {
                None | Some((_, ReservePosition::WholeCell)) => hub,
                Some((_, position)) => format!(
                    "{hub}/{}",
                    match position {
                        ReservePosition::NoLaborForce => "none",
                        ReservePosition::BelowCellReserveRate => "below",
                        ReservePosition::AtCellReserveRate => "at",
                        ReservePosition::AboveCellReserveRate => "above",
                        ReservePosition::WholeCell =>
                            unreachable!("a whole region has no position"),
                    }
                ),
            }
        }
        EconomicLocation::Foreign(counterpart) => counterpart.as_str().to_owned(),
        EconomicLocation::Dependency(dependency) => dependency.m49().to_owned(),
    }
}

/// The luxury scale of every account the scenario names: every account of a part and budget key,
/// an account carved from another (an aid child, the claimant) in its own domain, which is its
/// parent's. A scale that names no account is a `Policy` refusal.
pub(super) fn luxury_scales(
    builder: &Builder<'_>,
) -> Result<BTreeMap<FinalDemandPrincipalId, u32>> {
    let mut scales = BTreeMap::new();
    let mut used = vec![false; builder.policy.luxury_scales.len()];
    if builder.policy.luxury_scales.is_empty() {
        return Ok(scales);
    }
    for household in &builder.opening.households {
        let domain = builder.domain(
            AccountId::Household(household.principal_id),
            household.location,
        )?;
        let key = *builder
            .household_keys
            .get(&household.principal_id)
            .ok_or(NationalOpeningError::Identity)?;
        let label = part_label(domain);
        for (index, scale) in builder.policy.luxury_scales.iter().enumerate() {
            if scale.place == label && scale.key == key {
                used[index] = true;
                scales.insert(household.principal_id, scale.bps);
            }
        }
    }
    if used.contains(&false) {
        return Err(NationalOpeningError::Policy);
    }
    Ok(scales)
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_kernel::economic_identity::TradeSet;

    const FIXTURE: &str =
        include_str!("../../../../../../content/scenarios/national-rebuilt/defines.toml");
    const SHIPPED: &str = include_str!("../../../../../../content/scenarios/national/defines.toml");

    #[test]
    fn the_catalog_clears_by_price_under_schema_8() {
        let policy = NationalGamePolicy::parse(FIXTURE).expect("the fixture admits");
        let clearing = market_clearing(&policy)
            .expect("the order resolves")
            .expect("schema 8 clears by price");
        let keys = policy
            .markets
            .paying_order
            .as_ref()
            .expect("schema 8 has an order");
        assert_eq!(clearing.paying_order.len(), 16);
        for (key, (good, unit)) in keys.iter().zip(&clearing.paying_order) {
            let commodity = &policy.commodities[key];
            assert_eq!((commodity.good_id, commodity.unit_id), (*good, *unit));
        }
        assert_eq!(clearing.household_wants.len(), 0);
        assert!(!clearing.plans_from_spare_money);
        assert!(clearing.restock_by_shares);
        assert_eq!(clearing.adjustments.len(), 0);
        let shipped = NationalGamePolicy::parse(SHIPPED).expect("the shipped policy admits");
        assert_eq!(market_clearing(&shipped), Ok(None));
    }

    #[test]
    fn recipe_ids_follow_the_set() {
        use EconomicFunction::*;
        let id = |set, function| recipe_id(set, function).map(|id| id.0);
        assert_eq!(id(TradeSet::Ten, DistributionTransport), Ok(4));
        assert_eq!(id(TradeSet::Ten, PublicProvisioning), Ok(10));
        assert_eq!(id(TradeSet::Twelve, ConsumerGoods), Ok(7));
        assert_eq!(id(TradeSet::Twelve, DistributionTransport), Ok(9));
        assert_eq!(id(TradeSet::Twelve, PublicProvisioning), Ok(18));
        assert_eq!(
            id(TradeSet::Ten, ConsumerGoods),
            Err(NationalOpeningError::Policy)
        );
    }

    #[test]
    fn the_compiler_and_the_engine_count_a_want_alike() {
        use babylon_material_circuit::{GoodId, HouseholdCohort};
        let principal = FinalDemandPrincipalId::from_bytes([1; 32]);
        let cases: [(u64, u32, u64, WantTier); 8] = [
            (2, 10_000, 5, WantTier::Luxury),
            (2, 12_500, 5, WantTier::Luxury),
            (2, 20_000, 5, WantTier::Luxury),
            (1, 15_000, 3, WantTier::Luxury),
            (1, 9_000, 10, WantTier::Luxury),
            (u64::MAX, 20_000, 1, WantTier::Luxury),
            (u64::MAX, 10_000, 2, WantTier::Luxury),
            (2, 12_500, 5, WantTier::Comfort),
        ];
        for (units_per_basis, bps, persons, tier) in cases {
            let game = GameWant {
                key: "leisure".to_owned(),
                tier,
                basis: HouseholdNeedBasis::Persons,
                units_per_basis,
            };
            let engine = HouseholdWant {
                principal_id: principal,
                tier,
                good_id: GoodId::from_bytes([2; 32]),
                unit_id: UnitId::from_bytes([3; 32]),
                basis: HouseholdNeedBasis::Persons,
                units_per_basis: game.units_per_basis,
                scale_bps: want_scale(&game, Some(bps)),
            };
            let cohort = HouseholdCohort {
                kind: HouseholdKind::Ordinary,
                principal_id: principal,
                households: persons,
                persons,
            };
            assert_eq!(
                want_quantity(&game, game.units_per_basis, persons, Some(bps)).ok(),
                engine.quantity(&cohort).ok(),
                "{units_per_basis} x {persons} at {bps} ({tier:?})"
            );
        }
        let luxury = GameWant {
            key: "leisure".to_owned(),
            tier: WantTier::Luxury,
            basis: HouseholdNeedBasis::Persons,
            units_per_basis: 2,
        };
        assert_eq!(want_quantity(&luxury, 2, 5, Some(12_500)), Ok(12));
        assert_eq!(want_quantity(&luxury, 2, 5, None), Ok(10));
        assert!(want_quantity(&luxury, u64::MAX, 2, None).is_err());
    }
}
