//! The technique a workplace makes by (PER-378, `[abroad.periphery_technique]`, an experiment switch): the core's,
//! the country's recipe, or abroad in a periphery region the periphery's, the same recipe with more hours of
//! labour a batch. Off, every workplace makes by the core technique and nothing here changes the opening.
use super::{templates, NationalOpeningError, Result};
use crate::economic_catalog::{RecipeTemplate, RecipeTemplateId};
use crate::national_economy::NationalGamePolicy;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::EconomicLocation;

/// A periphery recipe's id is its core recipe's plus this, above every id the pace appends.
const PERIPHERY_RECIPE_OFFSET: u16 = 1_000;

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
    Ok(match &policy.periphery_technique {
        Some(technique) if technique.periphery(location) => technique.hours(core),
        _ => core,
    })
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
    if !periphery(policy, location) {
        return Ok(core);
    }
    core.0
        .checked_add(PERIPHERY_RECIPE_OFFSET)
        .map(RecipeTemplateId)
        .ok_or(NationalOpeningError::Arithmetic)
}

/// The periphery recipes, one for each core recipe with labour, appended only with the switch on: the core's in
/// everything but its id and its hours of labour a batch.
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
    core.iter()
        .map(|template| {
            let mut periphery = template.clone();
            periphery.id = RecipeTemplateId(
                template
                    .id
                    .0
                    .checked_add(PERIPHERY_RECIPE_OFFSET)
                    .ok_or(NationalOpeningError::Arithmetic)?,
            );
            if let Some(labor) = periphery.labor.as_mut() {
                labor.hours_per_batch = technique.hours(labor.hours_per_batch);
            }
            Ok(periphery)
        })
        .collect()
}
