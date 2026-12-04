//! The technique a workplace makes by (PER-378, `[abroad.periphery_technique]`, an experiment switch): the core's,
//! the country's recipe, or abroad in a periphery region that region's own, the same recipe with more hours of
//! labour a batch. Off, every workplace makes by the core technique and nothing here changes the opening.
use super::{templates, NationalOpeningError, Result};
use crate::economic_catalog::{RecipeTemplate, RecipeTemplateId};
use crate::national_economy::NationalGamePolicy;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};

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
    policy: &NationalGamePolicy,
    function: EconomicFunction,
    location: EconomicLocation,
) -> Result<u64> {
    let core = policy
        .recipes
        .get(&function)
        .ok_or(NationalOpeningError::Policy)?
        .labor_hours_per_batch;
    if core == 0 {
        return Err(NationalOpeningError::Policy);
    }
    Ok(
        match (
            &policy.periphery_technique,
            periphery_region(policy, location),
        ) {
            (Some(technique), Some(region)) => technique.hours(core, region),
            _ => core,
        },
    )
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
    core: &[RecipeTemplate],
) -> Result<Vec<RecipeTemplate>> {
    let Some(technique) = &policy.periphery_technique else {
        return Ok(vec![]);
    };
    let mut found = Vec::new();
    for region in technique.periphery_regions() {
        for template in core {
            let mut periphery = template.clone();
            periphery.id = periphery_id(template.id, region)?;
            if let Some(labor) = periphery.labor.as_mut() {
                labor.hours_per_batch = technique.hours(labor.hours_per_batch, region);
            }
            found.push(periphery);
        }
    }
    Ok(found)
}
