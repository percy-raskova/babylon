//! Mechanization on reinvestment at the national opening (PER-388): where the scenario turns the switch on, each
//! business of a private trade with machines and labour gets a range for its process, and each industry its range's
//! processes are bound to (an equipment definition) a row with its fleet at the opening, written into the market
//! policy.
//!
//! The opening writes only the side file's `Designed` terms (ruling of 2026-12-06): each step cuts the hours of a
//! batch by `hours_cut_bps` and is set, when a business decides it, to cut what a unit costs by `cost_cut_bps` at
//! the business's own wage and machine price of that moment; nothing of a step's machines is derived here.
//! `max_steps` is the last step whose hours factor holds at `floor_hours_bps` of the opening. An industry opens
//! each next step after building `unlock_share_bps` of its installed units at the opening; it opens none at the
//! opening. Every number is whole and checked.
use super::{Builder, Result};
use crate::economic_catalog::CatalogCapacity;
use crate::national_economy::opening::NationalOpeningError;
use crate::national_economy::GameMechanization;
use babylon_material_circuit::technique::{
    self, MechanizationIndustry, MechanizationRange, FACTOR_ONE_PPB, MAX_MECHANIZATION_STEPS,
};
use babylon_material_circuit::{EquipmentDefinitionId, ProcessId, RollingProcessSupply, SiteId};
use std::collections::BTreeMap;

/// The last step of a range whose hours factor holds at the floor: 0 where the floor allows no step.
///
/// # Errors
/// `Policy` for a cut out of its bounds; `Arithmetic` on overflow.
pub(super) fn max_steps(terms: GameMechanization) -> Result<u16> {
    let range = MechanizationRange {
        process_id: ProcessId::from_bytes([0; 32]),
        hours_cut_bps: terms.hours_cut_bps,
        cost_cut_bps: terms.cost_cut_bps,
        max_steps: MAX_MECHANIZATION_STEPS,
    };
    let floor = u64::from(terms.floor_hours_bps)
        .checked_mul(FACTOR_ONE_PPB / 10_000)
        .ok_or(NationalOpeningError::Arithmetic)?;
    let mut steps = 0_u16;
    for step in 1..=MAX_MECHANIZATION_STEPS {
        let factor =
            technique::hours_factor(&range, step).map_err(|_| NationalOpeningError::Policy)?;
        if factor < floor {
            break;
        }
        steps = step;
    }
    Ok(steps)
}

/// Under the switch, each business's range for its process with machines and each industry's opening fleet,
/// written into the market policy with the switch; nothing where the scenario does not turn it on. Read after the
/// machines are wired.
///
/// A business of a private trade (one with a margin) whose recipe asks labour gets a range. An industry's opening
/// fleet is the units of every installed cohort of every process bound to its definition; a range whose industry
/// holds no machine at the opening is left out, as it could never open a step.
///
/// # Errors
/// `Policy` for a switch without a market policy or machines, a process without a site, recipe or trade;
/// `Arithmetic` on overflow.
pub(super) fn wire(builder: &mut Builder<'_>) -> Result<()> {
    let Some(terms) = builder.policy.mechanization else {
        return Ok(());
    };
    let functions: BTreeMap<ProcessId, _> = builder
        .actors
        .values()
        .filter_map(|actor| Some((actor.process_id?, actor.function)))
        .collect();
    let CatalogCapacity::Rolling(RollingProcessSupply::Equipment(content)) =
        &builder.opening.capacity
    else {
        return Err(NationalOpeningError::Policy);
    };
    let definition_of: BTreeMap<ProcessId, EquipmentDefinitionId> = content
        .bindings
        .iter()
        .map(|binding| (binding.process_id, binding.definition_id))
        .collect();
    let mut fleets: BTreeMap<EquipmentDefinitionId, u64> = BTreeMap::new();
    for cohort in &builder.opening.equipment_position.cohorts {
        let definition = definition_of
            .get(&cohort.process_id)
            .ok_or(NationalOpeningError::Policy)?;
        let fleet = fleets.entry(*definition).or_insert(0);
        *fleet = fleet
            .checked_add(cohort.units)
            .ok_or(NationalOpeningError::Arithmetic)?;
    }
    let steps = max_steps(terms)?;
    let mut ranges = Vec::new();
    let mut industries = BTreeMap::new();
    for binding in &content.bindings {
        let function = functions
            .get(&binding.process_id)
            .ok_or(NationalOpeningError::Policy)?;
        if steps == 0
            || builder
                .policy
                .recipes
                .get(function)
                .is_none_or(|recipe| recipe.margin_bps.is_none())
            || !asks_labour(builder, binding.site_id, binding.process_id)?
        {
            continue;
        }
        let Some(&opening_units) = fleets.get(&binding.definition_id).filter(|&&n| n > 0) else {
            continue;
        };
        ranges.push(MechanizationRange {
            process_id: binding.process_id,
            hours_cut_bps: terms.hours_cut_bps,
            cost_cut_bps: terms.cost_cut_bps,
            max_steps: steps,
        });
        industries.insert(
            binding.definition_id,
            MechanizationIndustry {
                definition_id: binding.definition_id,
                opening_units,
                unlock_share_bps: terms.unlock_share_bps,
            },
        );
    }
    ranges.sort_unstable_by_key(|row| row.process_id);
    let policy = builder
        .opening
        .market_clearing
        .as_mut()
        .ok_or(NationalOpeningError::Policy)?;
    policy.mechanize_on_reinvest = true;
    policy.mechanization = ranges;
    policy.mechanization_industries = industries.into_values().collect();
    Ok(())
}

/// Whether a site's process asks labour of a batch.
///
/// # Errors
/// `Policy` for a process without a site or recipe.
fn asks_labour(builder: &Builder<'_>, site: SiteId, process: ProcessId) -> Result<bool> {
    let seed = builder
        .sites
        .get(&site)
        .and_then(|&index| builder.opening.sites.get(index))
        .ok_or(NationalOpeningError::Policy)?;
    let installed = seed
        .processes
        .iter()
        .find(|row| row.process_id == process)
        .ok_or(NationalOpeningError::Policy)?;
    Ok(builder
        .opening
        .recipes
        .iter()
        .find(|row| row.id == installed.recipe)
        .ok_or(NationalOpeningError::Policy)?
        .labor
        .as_ref()
        .is_some_and(|labour| labour.hours_per_batch > 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESIGNED: GameMechanization = GameMechanization {
        hours_cut_bps: 1_000,
        cost_cut_bps: 200,
        unlock_share_bps: 1_000,
        floor_hours_bps: 2_500,
    };

    #[test]
    fn max_steps_holds_hours_at_a_quarter() {
        // 0.9^13 = 0.254 holds a quarter; 0.9^14 = 0.229 does not.
        assert_eq!(max_steps(DESIGNED), Ok(13));
        // A cut of a fifth reaches a quarter in six steps: 0.8^6 = 0.262, 0.8^7 = 0.210.
        let fifth = GameMechanization {
            hours_cut_bps: 2_000,
            ..DESIGNED
        };
        assert_eq!(max_steps(fifth), Ok(6));
        // A floor above the first step's hours allows none.
        let high = GameMechanization {
            floor_hours_bps: 9_500,
            ..DESIGNED
        };
        assert_eq!(max_steps(high), Ok(0));
    }
}
