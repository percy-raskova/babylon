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
use crate::national_economy::{GameProfile, GameProfileWage, NationalGamePolicy};
use crate::national_trade_pay::NationalTradePayReference;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use std::collections::BTreeMap;

/// Each periphery region's technique, worked out once when the opening starts.
#[derive(Debug, Default)]
pub(in crate::national_economy) struct PeripheryHours {
    /// The hours of labour a batch of each trade with a recipe.
    hours: BTreeMap<(ForeignCounterpart, EconomicFunction), u64>,
    /// The region's calibrated average factor, in millionths: its calibrated trades' hours a batch over the
    /// core's, weighted by the region's employment weights. A trade with no own price takes it for its hours, and a
    /// trade with no recipe for its wage.
    factor_ppm: BTreeMap<ForeignCounterpart, u128>,
}

const PPM: u128 = 1_000_000;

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
        .and_then(|region| {
            builder
                .periphery_hours
                .hours
                .get(&(region, function))
                .copied()
        })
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
/// under the core's. A trade with no own price (public provision) takes the region's calibrated average factor;
/// where nothing is calibrated (before schema 8) the table's hours stand.
///
/// # Errors
/// `Policy` for a trade with no recipe or a region with no profile; `Arithmetic` on overflow; the own price's
/// errors.
pub(super) fn calibrate(
    policy: &NationalGamePolicy,
    pay: Option<&NationalTradePayReference>,
) -> Result<PeripheryHours> {
    let Some(technique) = &policy.periphery_technique else {
        return Ok(PeripheryHours::default());
    };
    let mut found = PeripheryHours::default();
    for region in technique.periphery_regions() {
        let profile = policy
            .counterparts
            .get(&region)
            .ok_or(NationalOpeningError::Policy)?;
        let weights: BTreeMap<_, _> = policy
            .trades
            .functions()
            .iter()
            .copied()
            .zip(profile.function_weights_bps.iter().copied())
            .collect();
        let (mut weighted, mut weight) = (0_u128, 0_u128);
        let mut uncalibrated = Vec::new();
        for function in policy.recipes.keys() {
            let core = core_hours(policy, *function)?;
            let hours = if let Some(hours) = own_hours(policy, pay, profile, *function, region)? {
                let w = u128::from(weights.get(function).copied().unwrap_or(0));
                weighted += w * u128::from(hours) * PPM / u128::from(core);
                weight += w;
                hours
            } else {
                uncalibrated.push((*function, core));
                technique.hours(core, region)
            };
            found.hours.insert((region, *function), hours);
        }
        if let Some(factor) = weighted.checked_div(weight) {
            let factor = factor.max(PPM);
            for (function, core) in uncalibrated {
                let hours = (u128::from(core) * factor).div_ceil(PPM);
                found.hours.insert(
                    (region, function),
                    u64::try_from(hours).map_err(|_| NationalOpeningError::Arithmetic)?,
                );
            }
            found.factor_ppm.insert(region, factor);
        }
    }
    Ok(found)
}

/// The money and goods of a periphery region's people and its shop at the opening, lowered by the region's
/// calibrated average factor so they match its makers' output at its own technique: each person's opening cash
/// (so a household's cash falls by the factor whatever its persons), and the stock, its carrying amount and the
/// cash of each workplace with no recipe (the region's distribution, which keeps its shop). Nothing changes with
/// the switch off or in a core place.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn rescale_periphery(builder: &mut Builder<'_>) -> Result<()> {
    let policy = builder.policy;
    let factors = builder.periphery_hours.factor_ppm.clone();
    let lowered = |amount: Currency, factor: u128| -> Result<Currency> {
        let micros =
            u128::try_from(amount.micro_units()).map_err(|_| NationalOpeningError::Arithmetic)?;
        let scaled = micros
            .checked_mul(PPM)
            .ok_or(NationalOpeningError::Arithmetic)?
            / factor;
        Ok(Currency::from_micro_units(
            i128::try_from(scaled).map_err(|_| NationalOpeningError::Arithmetic)?,
        ))
    };
    for household in &mut builder.opening.households {
        let Some(factor) =
            periphery_region(policy, household.location).and_then(|r| factors.get(&r))
        else {
            continue;
        };
        if household.persons == 0 {
            continue;
        }
        let persons = i128::from(household.persons);
        let each = Currency::from_micro_units(household.opening_cash.micro_units() / persons);
        let rest = household.opening_cash.micro_units() % persons;
        let each = lowered(each, *factor)?.micro_units();
        let rest = lowered(Currency::from_micro_units(rest), *factor)?.micro_units();
        household.opening_cash = Currency::from_micro_units(
            each.checked_mul(persons)
                .and_then(|cash| cash.checked_add(rest))
                .ok_or(NationalOpeningError::Arithmetic)?,
        );
    }
    for site in &mut builder.opening.sites {
        let Some(factor) = periphery_region(policy, site.location).and_then(|r| factors.get(&r))
        else {
            continue;
        };
        if policy.recipes.contains_key(&site.function) {
            continue;
        }
        site.opening_cash = lowered(site.opening_cash, *factor)?;
        for stock in &mut site.opening_stock {
            let quantity = u128::from(stock.amount.quantity)
                .checked_mul(PPM)
                .ok_or(NationalOpeningError::Arithmetic)?
                / factor;
            stock.amount.quantity =
                u64::try_from(quantity).map_err(|_| NationalOpeningError::Arithmetic)?;
            stock.total_cost = lowered(stock.total_cost, *factor)?;
        }
    }
    Ok(())
}

/// A trade's calibrated hours a batch in a periphery region, or `None` where it has no own price (public
/// provision, or before schema 8).
fn own_hours(
    policy: &NationalGamePolicy,
    pay: Option<&NationalTradePayReference>,
    profile: &GameProfile,
    function: EconomicFunction,
    region: ForeignCounterpart,
) -> Result<Option<u64>> {
    let (Some(technique), Some(recipe)) =
        (&policy.periphery_technique, policy.recipes.get(&function))
    else {
        return Err(NationalOpeningError::Policy);
    };
    let national = policy
        .commodities
        .get(&recipe.output)
        .and_then(|good| good.price.as_ref())
        .map(|price| price.opening);
    let (Some(pay), GameProfileWage::FractionOfUnitedStates { bps }, Some(_), Some(national)) =
        (pay, profile.wage, recipe.margin_bps, national)
    else {
        return Ok(None);
    };
    let core = core_hours(policy, function)?;
    let nation = pay.national_wage(function);
    let own_wage = nation
        .micro_units()
        .checked_mul(i128::from(bps))
        .ok_or(NationalOpeningError::Arithmetic)?
        / 10_000;
    let own = markets::own_price(
        function,
        national,
        Currency::from_micro_units(own_wage),
        nation,
        recipe,
        (recipe.output_units_per_batch, core),
    )?;
    Ok(Some(
        technique.calibrated_hours(core, region, own, national),
    ))
}

/// A periphery workplace's wage an hour: the data's lowered by its hours a batch over the core's, so its wage bill
/// a batch is the core technique's; for a trade with no recipe (distribution and transport), lowered by the
/// region's calibrated average factor. A core place's wage unchanged. At least one millionth.
///
/// # Errors
/// `Policy` for a recipe with no hours; `Arithmetic` on overflow.
pub(super) fn periphery_wage(
    builder: &Builder<'_>,
    function: EconomicFunction,
    location: EconomicLocation,
    wage: Currency,
) -> Result<Currency> {
    let Some(region) = periphery_region(builder.policy, location) else {
        return Ok(wage);
    };
    let (by, over) = if builder.policy.recipes.contains_key(&function) {
        (
            u128::from(core_hours(builder.policy, function)?),
            u128::from(hours(builder, function, location)?),
        )
    } else {
        match builder.periphery_hours.factor_ppm.get(&region) {
            Some(factor) => (PPM, *factor),
            None => return Ok(wage),
        }
    };
    if by >= over {
        return Ok(wage);
    }
    let lowered = u128::try_from(wage.micro_units())
        .map_err(|_| NationalOpeningError::Arithmetic)?
        .checked_mul(by)
        .ok_or(NationalOpeningError::Arithmetic)?
        / over;
    Ok(Currency::from_micro_units(
        i128::try_from(lowered)
            .map_err(|_| NationalOpeningError::Arithmetic)?
            .max(1),
    ))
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
            if let (Some(labor), Some(own)) = (
                periphery.labor.as_mut(),
                hours.hours.get(&(region, *function)),
            ) {
                labor.hours_per_batch = *own;
            }
            found.push(periphery);
        }
    }
    Ok(found)
}
