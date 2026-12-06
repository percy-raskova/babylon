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
use crate::economic_catalog::{
    HouseholdNeedCoefficient, HouseholdTemplate, HouseholdTemplateId, RecipeTemplate,
    RecipeTemplateId,
};
use crate::national_economy::{
    GameNeed, GamePeripheryTechnique, GameProfile, GameProfileWage, NationalGamePolicy,
};
use crate::national_trade_pay::NationalTradePayReference;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::{CommodityKind, HouseholdKind, HouseholdNeedBasis};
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

/// A periphery region's household template id is this plus its region's code (1 to 12), past the core's two.
const PERIPHERY_HOUSEHOLD_OFFSET: u16 = 100;

/// The household template of a periphery region's ordinary households.
pub(super) fn household_template(region: ForeignCounterpart) -> HouseholdTemplateId {
    HouseholdTemplateId(PERIPHERY_HOUSEHOLD_OFFSET + u16::from(region as u8))
}

/// The divisor a periphery region's factor lowers a good of `weight` by: `10^6 + (factor - 10^6) x weight / 10,000`.
fn lowering_divisor(factor: u128, weight: u16) -> u128 {
    PPM + factor.saturating_sub(PPM) * u128::from(weight) / 10_000
}

/// A need per head in a periphery region: the core's over the need's part of the region's factor,
/// `round(units x 10^6 / f)` with `f = 10^6 + (factor - 10^6) x weight / 10,000`, never under one unit.
fn periphery_need(units: u64, factor: u128, weight: u16) -> Result<u64> {
    let divisor = lowering_divisor(factor, weight);
    let scaled = (u128::from(units) * PPM + divisor / 2) / divisor;
    u64::try_from(scaled.max(1)).map_err(|_| NationalOpeningError::Arithmetic)
}

/// A household need's basis and units per basis at a place: the core's, or for an ordinary household of a
/// periphery region the core's lowered by the need's weight of the region's factor (`periphery_row`). Every
/// rule that sizes a household's needs (its template, its opening pantry and cash, its purchase rows, its shop's
/// stock and hours) reads it here, and counts the household's persons or households by the basis it returns.
///
/// # Errors
/// `Policy` for a region with no profile; `Arithmetic` on overflow.
pub(super) fn need_row(
    builder: &Builder<'_>,
    location: EconomicLocation,
    kind: HouseholdKind,
    need: &GameNeed,
) -> Result<(HouseholdNeedBasis, u64)> {
    let policy = builder.policy;
    let (Some(technique), Some(region), HouseholdKind::Ordinary) = (
        &policy.periphery_technique,
        periphery_region(policy, location),
        kind,
    ) else {
        return Ok((need.basis, need.units_per_basis));
    };
    let Some(&factor) = builder.periphery_hours.factor_ppm.get(&region) else {
        return Ok((need.basis, need.units_per_basis));
    };
    periphery_row(policy, technique, region, factor, need)
}

/// A periphery region's row of a need: per head `periphery_need`, except a need per head that the lowering
/// takes under one unit, which one unit a head would keep at the core's. That need is stated per household,
/// `periphery_need` of its units times the region's profile's persons a household, so it falls with the factor as
/// far as a whole unit a household allows (public provision, one unit a head, is the one such need of the rebuilt
/// scenario).
fn periphery_row(
    policy: &NationalGamePolicy,
    technique: &GamePeripheryTechnique,
    region: ForeignCounterpart,
    factor: u128,
    need: &GameNeed,
) -> Result<(HouseholdNeedBasis, u64)> {
    let weight = technique
        .need_weight
        .get(&need.key)
        .copied()
        .unwrap_or(10_000);
    let divisor = lowering_divisor(factor, weight);
    if need.basis != HouseholdNeedBasis::Persons
        || u128::from(need.units_per_basis) * PPM >= divisor
    {
        return Ok((
            need.basis,
            periphery_need(need.units_per_basis, factor, weight)?,
        ));
    }
    let size = policy
        .counterparts
        .get(&region)
        .ok_or(NationalOpeningError::Policy)?
        .persons_per_household;
    Ok((
        HouseholdNeedBasis::Households,
        periphery_need(
            need.units_per_basis
                .checked_mul(size)
                .ok_or(NationalOpeningError::Arithmetic)?,
            factor,
            weight,
        )?,
    ))
}

/// Units per basis of a good in a household's basket, need or want, at a place: the core's `units`, or for
/// an ordinary household of a periphery region the core's lowered by the good's weight of the region's factor.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn basket_units(
    builder: &Builder<'_>,
    location: EconomicLocation,
    kind: HouseholdKind,
    key: &str,
    units: u64,
) -> Result<u64> {
    let policy = builder.policy;
    let (Some(technique), Some(region), HouseholdKind::Ordinary) = (
        &policy.periphery_technique,
        periphery_region(policy, location),
        kind,
    ) else {
        return Ok(units);
    };
    let Some(&factor) = builder.periphery_hours.factor_ppm.get(&region) else {
        return Ok(units);
    };
    let weight = technique.need_weight.get(key).copied().unwrap_or(10_000);
    periphery_need(units, factor, weight)
}

/// The periphery region of an ordinary household whose region is calibrated; `None` for every other household.
fn household_region(
    builder: &Builder<'_>,
    location: EconomicLocation,
    kind: HouseholdKind,
) -> Option<ForeignCounterpart> {
    periphery_region(builder.policy, location).filter(|region| {
        kind == HouseholdKind::Ordinary && builder.periphery_hours.factor_ppm.contains_key(region)
    })
}

/// The scale a periphery region's ordinary households' wants of each service take, in basis points (PER-378, a
/// designed rule, not data): what the region's own providers of the service make in a period at the opening, less
/// what its workplaces use of it and its households need of it, over what its households want of it, at most
/// 10,000 and at least 1. The periphery's service sectors are as small as the data staffs them because its
/// super-exploited workers buy few services, so its households want no more of a service than its own sector can
/// serve. Without it Sub-Saharan Africa's households wanted about 940 times what its leisure sector makes; the
/// sector planned to that, ordered 200 times its machines, and the region's makers of machines hired many times
/// their staff to fill the orders. Empty with the switch off; a service a region's households want none of has no
/// entry.
///
/// # Errors
/// `Policy` for a good outside the scenario; `Arithmetic` on overflow.
pub(super) fn service_want_scales(
    builder: &Builder<'_>,
) -> Result<BTreeMap<(ForeignCounterpart, String), u32>> {
    let policy = builder.policy;
    let mut scales = BTreeMap::new();
    if policy.periphery_technique.is_none() {
        return Ok(scales);
    }
    let service = |key: &str| -> Result<bool> {
        Ok(!matches!(
            builder.commodity(key)?.kind,
            CommodityKind::Storable { .. }
        ))
    };
    let (mut room, mut wanted) = (
        BTreeMap::<(ForeignCounterpart, &str), i128>::new(),
        BTreeMap::<(ForeignCounterpart, &str), u128>::new(),
    );
    for actor in builder.actors.values() {
        let (Some(region), Some(recipe)) = (
            periphery_region(policy, actor.location)
                .filter(|region| builder.periphery_hours.factor_ppm.contains_key(region)),
            policy.recipes.get(&actor.function),
        ) else {
            continue;
        };
        let units = builder
            .paced_units
            .get(&actor.site_id)
            .copied()
            .unwrap_or(recipe.output_units_per_batch);
        let batches = i128::from(actor.planned_batches);
        if service(&recipe.output)? {
            *room.entry((region, recipe.output.as_str())).or_default() +=
                batches * i128::from(units);
        }
        for (key, per) in &recipe.inputs {
            if service(key)? {
                // A paced site's inputs a batch move with its units a batch.
                *room.entry((region, key.as_str())).or_default() -=
                    batches * i128::from(*per) * i128::from(units)
                        / i128::from(recipe.output_units_per_batch.max(1));
            }
        }
    }
    for household in &builder.opening.households {
        let Some(region) = household_region(builder, household.location, household.kind) else {
            continue;
        };
        let count = |basis: HouseholdNeedBasis| match basis {
            HouseholdNeedBasis::Persons => household.persons,
            HouseholdNeedBasis::Households => household.households,
        };
        for need in &policy.household_needs {
            if service(&need.key)? {
                let (basis, per) = need_row(builder, household.location, household.kind, need)?;
                *room.entry((region, need.key.as_str())).or_default() -=
                    i128::from(super::quantity(count(basis), per)?);
            }
        }
        for want in &policy.household_wants {
            if service(&want.key)? {
                let per = basket_units(
                    builder,
                    household.location,
                    household.kind,
                    &want.key,
                    want.units_per_basis,
                )?;
                let scale = builder.luxury_scales.get(&household.principal_id).copied();
                *wanted.entry((region, want.key.as_str())).or_default() += u128::from(
                    templates::want_quantity(want, per, count(want.basis), scale)?,
                );
            }
        }
    }
    for ((region, key), want) in wanted.into_iter().filter(|(_, want)| *want > 0) {
        let left = u128::try_from(room.get(&(region, key)).copied().unwrap_or(0).max(0))
            .map_err(|_| NationalOpeningError::Arithmetic)?;
        let bps = (left.saturating_mul(10_000) / want).clamp(1, 10_000);
        scales.insert(
            (region, key.to_owned()),
            u32::try_from(bps).map_err(|_| NationalOpeningError::Arithmetic)?,
        );
    }
    Ok(scales)
}

/// A household's want scale at a place: `base` (the scenario's luxury scale or one), times its region's scale of
/// the good (`service_want_scales`) for an ordinary household of a periphery region, at least 1.
pub(super) fn want_scale_at(
    builder: &Builder<'_>,
    scales: &BTreeMap<(ForeignCounterpart, String), u32>,
    (location, kind): (EconomicLocation, HouseholdKind),
    key: &str,
    base: u32,
) -> u32 {
    household_region(builder, location, kind)
        .and_then(|region| scales.get(&(region, key.to_owned())))
        .map_or(base, |scale| {
            u32::try_from(u64::from(base) * u64::from(*scale) / 10_000)
                .unwrap_or(u32::MAX)
                .max(1)
        })
}

/// The household template of a household at a place: a periphery region's own for its ordinary households,
/// else the core's (`core`).
pub(super) fn template_at(
    builder: &Builder<'_>,
    location: EconomicLocation,
    kind: HouseholdKind,
    core: HouseholdTemplateId,
) -> HouseholdTemplateId {
    match (periphery_region(builder.policy, location), kind) {
        (Some(region), HouseholdKind::Ordinary)
            if builder.periphery_hours.factor_ppm.contains_key(&region) =>
        {
            household_template(region)
        }
        _ => core,
    }
}

/// The household templates of the periphery regions, appended only with the switch on: the core's ordinary
/// needs, each per head lowered by its weight of the region's factor (`need_weight_bps`). `core` is in the
/// policy's need order.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn periphery_households(
    policy: &NationalGamePolicy,
    hours: &PeripheryHours,
    core: &[HouseholdNeedCoefficient],
) -> Result<Vec<HouseholdTemplate>> {
    let Some(technique) = &policy.periphery_technique else {
        return Ok(vec![]);
    };
    let mut found = Vec::new();
    for region in technique.periphery_regions() {
        let Some(&factor) = hours.factor_ppm.get(&region) else {
            continue;
        };
        let needs = policy
            .household_needs
            .iter()
            .zip(core)
            .map(|(need, coefficient)| {
                let (basis, units_per_basis) =
                    periphery_row(policy, technique, region, factor, need)?;
                Ok(HouseholdNeedCoefficient {
                    basis,
                    units_per_basis,
                    ..coefficient.clone()
                })
            })
            .collect::<Result<Vec<_>>>()?;
        found.push(HouseholdTemplate {
            id: household_template(region),
            needs,
        });
    }
    Ok(found)
}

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
/// Under schema 8 (a private trade, a wage as a fraction of the nation's and the pay table) the region's factor
/// is calibrated from its trades: each private trade's own price at the core's hours is found as the opening would
/// post it, its hours are the table's scaled by it over the national price, `ceil(core x 10^8 x own /
/// (output_per_worker_bps x price_distortion_bps x national))`, never under the core's, and the factor is those
/// hours over the core's, averaged by the region's weight of each trade, never under one. Every trade of the
/// region then works at that one factor, `ceil(core x factor)`: a trade calibrated apart from its buyers would be
/// staffed for more or less than the region's own workplaces buy of it (business services, calibrated at about
/// half the factor of the trades that buy them, made twice what they sold and stopped every trade by period 5).
/// Where nothing is calibrated (before schema 8) the table's hours stand.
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
        let mut cores = Vec::new();
        for function in policy.recipes.keys() {
            let core = core_hours(policy, *function)?;
            if let Some(hours) = own_hours(policy, pay, profile, *function, region)? {
                let w = u128::from(weights.get(function).copied().unwrap_or(0));
                weighted += w * u128::from(hours) * PPM / u128::from(core);
                weight += w;
            }
            found
                .hours
                .insert((region, *function), technique.hours(core, region));
            cores.push((*function, core));
        }
        if let Some(factor) = weighted.checked_div(weight) {
            let factor = factor.max(PPM);
            for (function, core) in cores {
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

/// How far a periphery workplace's technique lowers what a worker carries: its hours a batch over the core's, as
/// `(core, own)`; for a trade with no recipe (distribution and transport), the region's calibrated average factor.
/// `None` at a core place, where nothing is calibrated, or where the own hours are not above the core's.
///
/// # Errors
/// `Policy` for a recipe with no hours.
fn lowering(
    builder: &Builder<'_>,
    function: EconomicFunction,
    location: EconomicLocation,
) -> Result<Option<(u128, u128)>> {
    let Some(region) = periphery_region(builder.policy, location) else {
        return Ok(None);
    };
    let (by, over) = if builder.policy.recipes.contains_key(&function) {
        (
            u128::from(core_hours(builder.policy, function)?),
            u128::from(hours(builder, function, location)?),
        )
    } else {
        match builder.periphery_hours.factor_ppm.get(&region) {
            Some(factor) => (PPM, *factor),
            None => return Ok(None),
        }
    };
    Ok((by < over).then_some((by, over)))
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
    let Some((by, over)) = lowering(builder, function, location)? else {
        return Ok(wage);
    };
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

/// A periphery workplace's machines when machines are counted by workers: the core's for its workers lowered by
/// the same factor as its wage, so its machines a batch are the core technique's and its workers each work fewer
/// (a less machine-heavy technique). Without it a periphery region opens with the core's machines a worker while
/// its makers of machines make a batch in more hours, so replacing them asks more machines than it can make. A
/// core place's machines unchanged; at least one where the core's count has any.
///
/// # Errors
/// `Policy` for a recipe with no hours; `Arithmetic` on overflow.
pub(super) fn periphery_machines(
    builder: &Builder<'_>,
    function: EconomicFunction,
    location: EconomicLocation,
    machines: u64,
) -> Result<u64> {
    let Some((by, over)) = lowering(builder, function, location)? else {
        return Ok(machines);
    };
    if machines == 0 {
        return Ok(0);
    }
    let lowered = u128::from(machines)
        .checked_mul(by)
        .ok_or(NationalOpeningError::Arithmetic)?
        .div_ceil(over);
    u64::try_from(lowered).map_err(|_| NationalOpeningError::Arithmetic)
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

#[cfg(test)]
mod tests {
    use super::{lowering_divisor, periphery_need, PPM};

    #[test]
    fn a_need_falls_by_its_weight_of_the_factor_and_keeps_one_unit() {
        // A factor of 3.5: a need of full weight falls by 3.5, of half weight by 2.25, of none not at all.
        let factor = 3_500_000;
        assert_eq!(lowering_divisor(factor, 10_000), 3_500_000);
        assert_eq!(lowering_divisor(factor, 5_000), 2_250_000);
        assert_eq!(lowering_divisor(factor, 0), PPM);
        assert_eq!(periphery_need(28, factor, 10_000), Ok(8));
        assert_eq!(periphery_need(28, factor, 5_000), Ok(12));
        assert_eq!(periphery_need(28, factor, 0), Ok(28));
        // One unit a head cannot fall per head: it keeps one, so it is stated per household instead.
        assert_eq!(periphery_need(1, factor, 10_000), Ok(1));
        // Per household of four: 4 / 3.5 rounds to 1, a quarter of a unit a head; of seven, 2.
        assert_eq!(periphery_need(4, factor, 10_000), Ok(1));
        assert_eq!(periphery_need(7, factor, 10_000), Ok(2));
        // A factor under the core's lowers nothing.
        assert_eq!(periphery_need(28, PPM / 2, 10_000), Ok(28));
    }
}
