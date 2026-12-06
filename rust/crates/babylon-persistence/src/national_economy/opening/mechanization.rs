//! Mechanization on reinvestment at the national opening (PER-388): where the scenario turns the switch on, each
//! business of a private trade with machines, a wage and a machine price gets a range for its process, written
//! into the market policy.
//!
//! A business's range is derived from the side file's `Designed` terms and its own opening (ruling of
//! 2026-12-06): r0 = the labour of a batch at the wage it pays over the wear a batch puts on its machine at the
//! price it reckons a machine at, R = r0 x (10,000 + `first_step_rise_bps`) / 10,000. The step k to k + 1 pays
//! where the machine factor `(1 - e) / (1 - d)` stands above `1 / (1 + r d)`, r the wage-to-machine ratio of the
//! time; so `e = d (1 + R) / (1 + R d)`, rounded up in basis points, makes the first step pay only once r passes
//! R. Each later step needs r higher by `1 / (1 - e)`. `max_steps` is the last step whose hours factor holds at
//! `floor_hours_bps` of the opening. Every number is whole and checked.
use super::{amount, Builder, Result};
use crate::economic_catalog::CatalogCapacity;
use crate::national_economy::opening::NationalOpeningError;
use crate::national_economy::GameMechanization;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::technique::{
    self, MechanizationRange, FACTOR_ONE_PPB, MAX_MECHANIZATION_STEPS,
};
use babylon_material_circuit::{LaborCompensation, ProcessId, RollingProcessSupply, SiteId};
use std::collections::BTreeMap;

/// One, in basis points.
const BPS_ONE: i128 = 10_000;

/// A trade's cut in the workers a machine needs and its last step, from the labour of a batch at its wage and
/// the wear a batch puts on its machine: `None` for a trade whose batch costs no labour or no wear (no trade-off
/// to step along), whose cut would reach the whole of a machine's workers, or whose floor allows no step.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn derive(
    terms: GameMechanization,
    labour: Currency,
    wear: Currency,
) -> Result<Option<(u16, u16)>> {
    let (labour, wear) = (labour.micro_units(), wear.micro_units());
    if labour <= 0 || wear <= 0 {
        return Ok(None);
    }
    let d = i128::from(terms.hours_cut_bps);
    let checked = |value: Option<i128>| value.ok_or(NationalOpeningError::Arithmetic);
    // R = N / M.
    let n = checked(labour.checked_mul(BPS_ONE + i128::from(terms.first_step_rise_bps)))?;
    let m = checked(wear.checked_mul(BPS_ONE))?;
    // e in basis points: 10,000 x d (M + N) / (10,000 M + N d), rounded up.
    let numerator = checked(
        m.checked_add(n)
            .and_then(|sum| sum.checked_mul(d))
            .and_then(|value| value.checked_mul(BPS_ONE)),
    )?;
    let denominator = checked(
        m.checked_mul(BPS_ONE)
            .and_then(|value| value.checked_add(n.checked_mul(d)?)),
    )?;
    let e = numerator
        .checked_add(denominator - 1)
        .ok_or(NationalOpeningError::Arithmetic)?
        / denominator;
    let Ok(e) = u16::try_from(e) else {
        return Ok(None);
    };
    if e == 0 || i128::from(e) >= BPS_ONE {
        return Ok(None);
    }
    let range = MechanizationRange {
        process_id: ProcessId::from_bytes([0; 32]),
        hours_cut_bps: terms.hours_cut_bps,
        workers_per_machine_cut_bps: e,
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
    Ok((steps > 0).then_some((e, steps)))
}

/// Under the switch, each business's range for its process with machines, written into the market policy with
/// the switch; nothing where the scenario does not turn it on. Read after the markets are wired: the wages, the
/// prices and the machines are set.
///
/// A business's range is derived from its own opening, as its first decision will read it: the labour of a batch
/// of its recipe at the wage its workers of that labour are paid (`opening.employment`, every term of a site
/// carrying its one wage, so the mean the tick reads is that wage), and the wear a batch puts on its machine at the
/// price it reckons a machine at, over its machine's batches of service, rounded up. That price is the cheapest
/// posted by a maker it has a way to where any maker may fill an order, else its dealt maker's. A business of a
/// private trade with no wage or no such price gets no range: it could not reckon a step.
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
    let any_maker = builder
        .opening
        .market_clearing
        .as_ref()
        .ok_or(NationalOpeningError::Policy)?
        .equipment_from_any_maker;
    let CatalogCapacity::Rolling(RollingProcessSupply::Equipment(content)) =
        &builder.opening.capacity
    else {
        return Err(NationalOpeningError::Policy);
    };
    let mut ranges = Vec::new();
    for binding in &content.bindings {
        let function = functions
            .get(&binding.process_id)
            .ok_or(NationalOpeningError::Policy)?;
        if builder
            .policy
            .recipes
            .get(function)
            .is_none_or(|recipe| recipe.margin_bps.is_none())
        {
            continue;
        }
        let definition = content
            .definitions
            .iter()
            .find(|row| row.id == binding.definition_id)
            .ok_or(NationalOpeningError::Policy)?;
        let Some(labour) = labour_of(builder, binding.site_id, binding.process_id)? else {
            continue;
        };
        let machine = (definition.equipment_good_id, definition.equipment_unit_id);
        let price = if any_maker {
            builder
                .opening
                .logistics
                .supplier_routes
                .iter()
                .filter(|row| {
                    row.buyer_site_id == binding.site_id
                        && row.supplier_site_id != binding.site_id
                        && (row.good_id, row.unit_id) == machine
                })
                .filter_map(|row| builder.offer(row.supplier_site_id, machine.0, machine.1))
                .map(|offer| offer.unit_price)
                .min()
        } else {
            content
                .investment_policies
                .iter()
                .find(|row| row.process_id == binding.process_id)
                .and_then(|row| builder.offer(row.supplier_site_id, machine.0, machine.1))
                .map(|offer| offer.unit_price)
        };
        let Some(price) = price.map(Currency::micro_units) else {
            continue;
        };
        let service = i128::from(definition.service_batches_per_unit);
        if service == 0 || price < 0 {
            return Err(NationalOpeningError::Arithmetic);
        }
        let wear = Currency::from_micro_units(
            price
                .checked_add(service - 1)
                .ok_or(NationalOpeningError::Arithmetic)?
                / service,
        );
        if let Some((e, max_steps)) = derive(terms, labour, wear)? {
            ranges.push(MechanizationRange {
                process_id: binding.process_id,
                hours_cut_bps: terms.hours_cut_bps,
                workers_per_machine_cut_bps: e,
                max_steps,
            });
        }
    }
    ranges.sort_unstable_by_key(|row| row.process_id);
    let policy = builder
        .opening
        .market_clearing
        .as_mut()
        .ok_or(NationalOpeningError::Policy)?;
    policy.mechanize_on_reinvest = true;
    policy.mechanization = ranges;
    Ok(())
}

/// The labour of a batch of a site's process at the wage the site pays its workers of that labour: `None` where
/// its recipe asks no labour or the site pays no wage for it.
///
/// # Errors
/// `Policy` for a process without a site or recipe; `Arithmetic` on overflow.
fn labour_of(builder: &Builder<'_>, site: SiteId, process: ProcessId) -> Result<Option<Currency>> {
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
    let Some(labour) = builder
        .opening
        .recipes
        .iter()
        .find(|row| row.id == installed.recipe)
        .ok_or(NationalOpeningError::Policy)?
        .labor
        .as_ref()
    else {
        return Ok(None);
    };
    let wage = builder
        .opening
        .employment
        .iter()
        .filter(|row| (row.site_id, row.unit_id) == (site, labour.unit_id))
        .filter_map(|row| match row.compensation {
            LaborCompensation::Wage(rate) => Some(rate),
            LaborCompensation::WorkingOwner | LaborCompensation::UnpaidFamily => None,
        })
        .max();
    wage.map(|wage| amount(labour.hours_per_batch, wage))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_material_circuit::technique::{step_pays, MachineRate};
    use babylon_material_circuit::{EquipmentDefinition, EquipmentDefinitionId, GoodId, UnitId};

    const DESIGNED: GameMechanization = GameMechanization {
        hours_cut_bps: 1_000,
        first_step_rise_bps: 1_000,
        floor_hours_bps: 2_500,
    };

    fn micros(n: i128) -> Currency {
        Currency::from_micro_units(n)
    }

    fn range(e: u16, max_steps: u16) -> MechanizationRange {
        MechanizationRange {
            process_id: ProcessId::from_bytes([1; 32]),
            hours_cut_bps: DESIGNED.hours_cut_bps,
            workers_per_machine_cut_bps: e,
            max_steps,
        }
    }

    #[test]
    fn the_first_step_pays_only_above_a_tenth_rise() {
        // A batch of 1,000 hours at 20 an hour against wear of 400 a batch: a machine of 40,000,000 over a life of
        // 100,000 batches, so r0 = 50 and R = 55. Batches this long and lives this long leave the engine's rounding
        // below what a hundredth of the wage can tip.
        let (hours, wage, life) = (1_000_u64, 20_000_000_i128, 100_000_u64);
        let price = 40_000_000_000_000_i128;
        let labour = amount(hours, micros(wage)).expect("labour");
        let wear = micros(price / i128::from(life));
        let (e, max_steps) = derive(DESIGNED, labour, wear)
            .expect("derived")
            .expect("a range");
        // e = d (1 + R) / (1 + R d) = 0.1 x 56 / 6.5 = 0.86154, rounded up.
        assert_eq!(e, 8_616);
        let range = range(e, max_steps);
        let machine = EquipmentDefinition {
            id: EquipmentDefinitionId::from_bytes([2; 32]),
            equipment_good_id: GoodId::from_bytes([3; 32]),
            equipment_unit_id: UnitId::from_bytes([4; 32]),
            batches_per_unit_per_period: 10,
            service_batches_per_unit: life,
            installation_labor_unit_id: UnitId::from_bytes([5; 32]),
            installation_hours_per_unit: 1,
        };
        let service = |step| {
            MachineRate::new(&machine, Some(&range), step)
                .and_then(|rate| rate.service_per_unit())
                .expect("service")
        };
        let pays = |rise_bps: i128| {
            step_pays(
                micros(wage * (10_000 + rise_bps) / 10_000),
                micros(price),
                [hours, technique::hours(&range, hours, 1).expect("hours")],
                [service(0), service(1)],
            )
            .expect("the test")
        };
        assert!(!pays(0), "at the opening");
        assert!(!pays(900), "at a rise of 9%");
        assert!(pays(1_100), "at a rise of 11%");
    }

    #[test]
    fn max_steps_holds_hours_at_a_quarter() {
        let opening = (micros(20_000_000_000), micros(400_000_000));
        let (_, steps) = derive(DESIGNED, opening.0, opening.1)
            .expect("derived")
            .expect("a range");
        // 0.9^13 = 0.254 holds a quarter; 0.9^14 = 0.229 does not.
        assert_eq!(steps, 13);
        let range = range(2_000, steps);
        let quarter = FACTOR_ONE_PPB / 4;
        assert!(technique::hours_factor(&range, 13).expect("factor") >= quarter);
        assert!(technique::hours_factor(&range, 14).expect("factor") < quarter);
        // A cut of a fifth reaches a quarter in six steps: 0.8^6 = 0.262, 0.8^7 = 0.210.
        let fifth = GameMechanization {
            hours_cut_bps: 2_000,
            ..DESIGNED
        };
        let (_, steps) = derive(fifth, opening.0, opening.1)
            .expect("derived")
            .expect("a range");
        assert_eq!(steps, 6);
        // A batch of no labour or no wear has nothing to step along.
        assert_eq!(derive(DESIGNED, micros(0), opening.1), Ok(None));
        assert_eq!(derive(DESIGNED, opening.0, micros(0)), Ok(None));
    }
}
