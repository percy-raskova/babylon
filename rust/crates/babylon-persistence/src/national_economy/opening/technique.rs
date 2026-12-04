//! The technique a workplace makes by (PER-378, `[abroad.periphery_technique]`, an experiment switch): the core's,
//! the country's recipe, or abroad in a periphery region that region's own, the same recipe with more hours of
//! labour a batch. Off, every workplace makes by the core technique and nothing here changes the opening.
//!
//! Under schema 8 the hours are calibrated against the gap the opening already has: a region's own price, at its
//! lower wage and the core's hours, already makes its batch take more hours a dollar than the nation's, so the
//! table's factor is divided by that gap (and never goes under the core's hours). Its wage an hour is lowered by
//! the same factor (`periphery_wage`), so its price and its wage bill a batch stay where they are without the
//! switch while its hours a batch rise: exchange equal in money, unequal in hours.
use super::build::Builder;
use super::{markets, templates, NationalOpeningError, Result};
use crate::economic_catalog::{RecipeTemplate, RecipeTemplateId};
use crate::national_economy::{GameProfileWage, NationalGamePolicy};
use crate::national_trade_pay::NationalTradePayReference;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use std::collections::BTreeMap;

/// The hours of labour a batch of each trade in each periphery region, worked out once when the opening starts.
pub(in crate::national_economy) type PeripheryHours =
    BTreeMap<(ForeignCounterpart, EconomicFunction), u64>;

/// A periphery recipe's id is its core recipe's plus this times its region's code (1 to 12), above every id the
/// pace appends.
const PERIPHERY_RECIPE_OFFSET: u16 = 1_000;

/// The periphery region a place makes in, or `None` for a core place.
pub(super) fn periphery_region(
    policy: &NationalGamePolicy,
    location: EconomicLocation,
) -> Option<ForeignCounterpart> {
    match location {
        EconomicLocation::Foreign(region) if periphery(policy, location) => Some(region),
        _ => None,
    }
}

fn periphery_id(core: RecipeTemplateId, region: ForeignCounterpart) -> Result<RecipeTemplateId> {
    PERIPHERY_RECIPE_OFFSET
        .checked_mul(u16::from(region as u8))
        .and_then(|offset| core.0.checked_add(offset))
        .map(RecipeTemplateId)
        .ok_or(NationalOpeningError::Arithmetic)
}

/// Whether a place makes by the periphery technique.
pub(super) fn periphery(policy: &NationalGamePolicy, location: EconomicLocation) -> bool {
    policy
        .periphery_technique
        .as_ref()
        .is_some_and(|technique| technique.periphery(location))
}

/// The hours of labour a batch of the trade takes in the place: the core recipe's, or the periphery's.
///
/// # Errors
/// `Policy` for a trade with no recipe or a recipe with no hours.
pub(super) fn hours(
    builder: &Builder<'_>,
    function: EconomicFunction,
    location: EconomicLocation,
) -> Result<u64> {
    let core = core_hours(builder.policy, function)?;
    Ok(periphery_region(builder.policy, location)
        .and_then(|region| builder.periphery_hours.get(&(region, function)).copied())
        .unwrap_or(core))
}

fn core_hours(policy: &NationalGamePolicy, function: EconomicFunction) -> Result<u64> {
    let core = policy
        .recipes
        .get(&function)
        .ok_or(NationalOpeningError::Policy)?
        .labor_hours_per_batch;
    if core == 0 {
        return Err(NationalOpeningError::Policy);
    }
    Ok(core)
}

/// Each periphery region's hours a batch of each trade; empty with the switch off.
///
/// Under schema 8 (a private trade, a wage as a fraction of the nation's and the pay table) the region's own
/// price at the core's hours is found as the opening would post it, and the table's hours are scaled by it over
/// the national price: `ceil(core x 10^8 x own / (output_per_worker_bps x price_distortion_bps x national))`, never
/// under the core's. Otherwise the table's hours stand.
///
/// # Errors
/// `Policy` for a trade with no recipe; `Arithmetic` on overflow; the own price's errors.
pub(super) fn calibrate(
    policy: &NationalGamePolicy,
    pay: Option<&NationalTradePayReference>,
) -> Result<PeripheryHours> {
    let Some(technique) = &policy.periphery_technique else {
        return Ok(PeripheryHours::new());
    };
    let mut found = PeripheryHours::new();
    for region in technique.periphery_regions() {
        let profile = policy
            .counterparts
            .get(&region)
            .ok_or(NationalOpeningError::Policy)?;
        for (function, recipe) in &policy.recipes {
            let core = core_hours(policy, *function)?;
            let national_price = policy
                .commodities
                .get(&recipe.output)
                .and_then(|good| good.price.as_ref())
                .map(|price| price.opening);
            let hours = match (pay, profile.wage, recipe.margin_bps, national_price) {
                (
                    Some(pay),
                    GameProfileWage::FractionOfUnitedStates { bps },
                    Some(_),
                    Some(national),
                ) => {
                    let nation = pay.national_wage(*function);
                    let own_wage = nation
                        .micro_units()
                        .checked_mul(i128::from(bps))
                        .ok_or(NationalOpeningError::Arithmetic)?
                        / 10_000;
                    let own = markets::own_price(
                        *function,
                        national,
                        Currency::from_micro_units(own_wage),
                        nation,
                        recipe,
                        (recipe.output_units_per_batch, core),
                    )?;
                    technique.calibrated_hours(core, region, own, national)
                }
                _ => technique.hours(core, region),
            };
            found.insert((region, *function), hours);
        }
    }
    Ok(found)
}

/// A periphery workplace's wage an hour: the data's lowered by its hours a batch over the core's, so its wage bill
/// a batch is the core technique's; a core place's wage, or a trade with no recipe, unchanged. At least one
/// millionth.
///
/// # Errors
/// `Policy` for a trade with no recipe; `Arithmetic` on overflow.
pub(super) fn periphery_wage(
    builder: &Builder<'_>,
    function: EconomicFunction,
    location: EconomicLocation,
    wage: Currency,
) -> Result<Currency> {
    if !periphery(builder.policy, location) || !builder.policy.recipes.contains_key(&function) {
        return Ok(wage);
    }
    let site = hours(builder, function, location)?;
    let core = core_hours(builder.policy, function)?;
    if site == core {
        return Ok(wage);
    }
    let lowered = wage
        .micro_units()
        .checked_mul(i128::from(core))
        .ok_or(NationalOpeningError::Arithmetic)?
        / i128::from(site);
    Ok(Currency::from_micro_units(lowered.max(1)))
}

/// The recipe a workplace of the trade in the place is installed on.
///
/// # Errors
/// `Policy` for a trade outside the scenario's set; `Arithmetic` past the id space.
pub(super) fn recipe_id(
    policy: &NationalGamePolicy,
    function: EconomicFunction,
    location: EconomicLocation,
) -> Result<RecipeTemplateId> {
    let core = templates::recipe_id(policy.trades, function)?;
    match periphery_region(policy, location) {
        Some(region) => periphery_id(core, region),
        None => Ok(core),
    }
}

/// The periphery recipes, one for each periphery region and core recipe, appended only with the switch on: the
/// core's in everything but its id and its region's hours of labour a batch.
///
/// # Errors
/// `Arithmetic` past the id space.
pub(super) fn periphery_templates(
    policy: &NationalGamePolicy,
    hours: &PeripheryHours,
    core: &[RecipeTemplate],
) -> Result<Vec<RecipeTemplate>> {
    let Some(technique) = &policy.periphery_technique else {
        return Ok(vec![]);
    };
    let mut found = Vec::new();
    for region in technique.periphery_regions() {
        for function in policy.recipes.keys() {
            let id = templates::recipe_id(policy.trades, *function)?;
            let Some(template) = core.iter().find(|template| template.id == id) else {
                continue;
            };
            let mut periphery = template.clone();
            periphery.id = periphery_id(template.id, region)?;
            if let (Some(labor), Some(own)) =
                (periphery.labor.as_mut(), hours.get(&(region, *function)))
            {
                labor.hours_per_batch = *own;
            }
            found.push(periphery);
        }
    }
    Ok(found)
}
