//! Designed opening instruments with finite use, real sourcing and installation.
use super::ways::Ways;
use super::{
    dealing, markets, routes, technique, ActorContext, Builder, NationalOpeningError, Result,
};
use crate::economic_catalog::CatalogCapacity;
use crate::national_economy::{GameMachines, GameProcurement};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::{EconomicFunction, TradeSet};
use babylon_kernel::economic_location::EconomicLocation;

use babylon_kernel::content_digest;
use babylon_material_circuit::{
    AccountId, EquipmentAssetId, EquipmentBinding, EquipmentCarryingValue, EquipmentCohortId,
    EquipmentDefinition, EquipmentDefinitionId, EquipmentPosition, InstallationInput,
    InstallationPolicy, InstallationTarget, InstalledEquipmentCohort, InvestmentPolicy, ProcessId,
    ProductiveEquipment, RollingProcessSupply, SiteId, SiteTurns, StaffingPoolBinding,
    StaffingWorkSource, SupplierRoute, SupplierTransport,
};
use markets::Preferences;
use markets::Providers;
use routes::Network;
use std::collections::{BTreeMap, BTreeSet};

/// The most rows a table of the material circuit holds (`MAX_MATERIAL_CIRCUIT_ROWS`).
const ROW_BOUND: u64 = 65_536;
/// The ages a process opens with under schema 8 when its machines are few.
const LEAST_AGES: u64 = 8;
/// The most ages a process opens with: a cohort's age is a whole percent of its life, so 50 are two percent apart.
const MOST_AGES: u64 = 50;
/// Above `LEAST_AGES`, one age for every 100 machines (D261230-machine-orders-come-evenly). An eighth of a
/// workplace's machines is more than its cash pays for at one close, and its orders would come in one lump.
/// `ages` keeps a table's rows under `ROW_BOUND`; the ages above it count against
/// `MAX_INSTALLED_EQUIPMENT_COHORTS`, as the machines bought in play do.
const MACHINES_OF_ONE_AGE: u64 = 100;
/// The life, as a multiple of its trade's, of the machines of a place's only maker of machines (schema 8): a
/// life no game reaches, because nothing in the place could replace them and the engine lets no workplace
/// be its own supplier.
const SOLE_MAKER_LIFE: u64 = 1_000;

pub(super) fn wire(
    builder: &mut Builder<'_>,
    providers: &Providers,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
) -> Result<()> {
    let sited = SiteDefinitions::of(builder)?;
    let definitions = &sited.core;
    let mut distinct: Vec<EquipmentDefinition> = sited.values().cloned().collect();
    distinct.sort_unstable_by_key(|d| d.id);
    distinct.dedup_by_key(|d| d.id);
    let mut equipment = ProductiveEquipment {
        definitions: distinct.clone(),
        bindings: vec![],
        installation_inputs: vec![],
        installation_policies: vec![],
        investment_policies: vec![],
        site_turns: vec![],
    };
    let mut position = EquipmentPosition::default();
    for definition in &distinct {
        for (key, coefficient) in &builder.policy.equipment.installation_inputs {
            let good = builder.commodity(key)?;
            equipment.installation_inputs.push(InstallationInput {
                definition_id: definition.id,
                good_id: good.good_id,
                unit_id: good.unit_id,
                quantity_per_equipment_unit: *coefficient,
            });
        }
    }
    let abroad = equipment_abroad(builder)?;
    let machines = deal_machines(builder, providers, network, &abroad, definitions)?;
    let mut sourcing = Sourcing {
        providers,
        network,
        preferences,
        abroad: &abroad,
        machines: machines.as_ref(),
        ways: Ways::of(builder),
    };
    let actors: Vec<_> = builder.actors.values().cloned().collect();
    let ages = machine_ages(processes_with_machines(builder, &actors)?)?;
    let mut sole_definitions = BTreeMap::new();
    for actor in actors.into_iter().filter(|a| a.process_id.is_some()) {
        let ordinary = sited.get(&actor)?;
        let sole = sole_maker(builder, &mut sourcing, &actor, ordinary)?;
        let definition = sole.as_ref().unwrap_or(ordinary);
        // The maker is found first: under schema 8 the machines are carried at its posted price.
        policies(
            builder,
            &actor,
            definition,
            &mut equipment,
            (&mut sourcing, sole.is_some()),
        )?;
        let maker = equipment
            .investment_policies
            .last()
            .filter(|row| Some(row.process_id) == actor.process_id)
            .map(|row| (row.process_id, row.supplier_site_id));
        if let (Some((process_id, _)), Some(&turns)) =
            (maker, builder.policy.site_turns.get(&actor.function))
        {
            equipment.site_turns.push(SiteTurns { process_id, turns });
        }
        let maker = maker.map(|(_, supplier)| supplier);
        opening_asset(
            builder,
            &actor,
            definition,
            (ages, carrying_price(builder, &actor, maker, false)?),
            (&mut equipment, &mut position),
        )?;
        if let Some(sole) = sole {
            sole_definitions.insert(sole.id, sole);
        }
    }
    equipment.definitions.extend(sole_definitions.into_values());
    equipment.definitions.sort_unstable_by_key(|d| d.id);
    equipment.bindings.sort_unstable_by_key(|r| r.process_id);
    position
        .cohorts
        .sort_unstable_by_key(|r| (r.process_id, r.id));
    position.pending.sort_unstable_by_key(|r| r.id);
    equipment
        .installation_inputs
        .sort_unstable_by_key(|r| (r.definition_id, r.good_id, r.unit_id));
    equipment
        .installation_policies
        .sort_unstable_by_key(|r| r.process_id);
    equipment
        .investment_policies
        .sort_unstable_by_key(|r| r.process_id);
    equipment.site_turns.sort_unstable_by_key(|r| r.process_id);
    bind_installation_work(builder, &equipment)?;
    builder.opening.equipment.sort_unstable_by_key(|r| r.asset);
    builder.opening.equipment_position = position;
    builder.opening.capacity =
        CatalogCapacity::Rolling(RollingProcessSupply::Equipment(Box::new(equipment)));
    Ok(())
}

/// The batches each process's machines can serve in period 1 (schema 8), as the engine reads them
/// (`process_available`, rolling supply): over a process's opening cohorts, the sum of `min(machines x batches a
/// machine serves in a period, the service its machines have left)`. A process with no machines serves none. Every
/// location is read, and a site's machines are those of the definition installed at it: a place's only maker of
/// machines outside the counties has its own (`sole_maker`).
///
/// # Errors
/// `Policy` for a scenario whose machines are not counted by their workers; `Arithmetic` on overflow.
pub(super) fn opening_batches(
    builder: &Builder<'_>,
    providers: &Providers,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
) -> Result<BTreeMap<SiteId, u64>> {
    let GameMachines::Workers { .. } = &builder.policy.equipment.machines else {
        return Err(NationalOpeningError::Policy);
    };
    let definitions = SiteDefinitions::of(builder)?;
    let actors: Vec<_> = builder.actors.values().cloned().collect();
    let ages = machine_ages(processes_with_machines(builder, &actors)?)?;
    let abroad = BTreeSet::new();
    let mut sourcing = Sourcing {
        providers,
        network,
        preferences,
        abroad: &abroad,
        machines: None,
        ways: None,
    };
    let mut found = BTreeMap::new();
    for actor in &actors {
        let Some(process) = actor.process_id else {
            continue;
        };
        let ordinary = definitions.get(actor)?;
        let sole = sole_maker(builder, &mut sourcing, actor, ordinary)?;
        let definition = sole.as_ref().unwrap_or(ordinary);
        let units = machine_units(builder, actor, actor.force, definition)?;
        let mut batches = 0_u64;
        if units > 0 {
            for cohort in
                opening_cohorts(process, units, definition.service_batches_per_unit, ages)?
            {
                let nameplate = cohort
                    .units
                    .checked_mul(definition.batches_per_unit_per_period)
                    .ok_or(NationalOpeningError::Arithmetic)?;
                batches = batches
                    .checked_add(nameplate.min(cohort.remaining_service_batches))
                    .ok_or(NationalOpeningError::Arithmetic)?;
            }
        }
        found.insert(actor.site_id, batches);
    }
    Ok(found)
}

/// What a process's sourcing reads: the sellers, the routes, the cached preferences and the processes that
/// buy their machines abroad.
struct Sourcing<'a, 'n> {
    providers: &'a Providers,
    network: &'a mut Network<'n>,
    preferences: &'a mut Preferences,
    abroad: &'a BTreeSet<ProcessId>,
    /// Under schema 8, the maker each home process that buys its machines at home was dealt.
    machines: Option<&'a BTreeMap<SiteId, SiteId>>,
    /// The further makers such a process gets a way to, where the scenario sets them (PER-379).
    ways: Option<Ways>,
}

/// Under schema 8, deals the home processes that buy their machines at home one maker each (the engine's rule),
/// by nearness and room: a process's weight is its replacement machines. `None` under schema 7 and earlier.
fn deal_machines(
    builder: &Builder<'_>,
    providers: &Providers,
    network: &mut Network<'_>,
    abroad: &BTreeSet<ProcessId>,
    definitions: &BTreeMap<EconomicFunction, EquipmentDefinition>,
) -> Result<Option<BTreeMap<SiteId, SiteId>>> {
    if builder.policy.trades != TradeSet::Twelve
        || !matches!(
            builder.policy.markets.procurement,
            GameProcurement::ByProduct { .. }
        )
    {
        return Ok(None);
    }
    let good = builder.commodity("equipment")?;
    let cargo = good.cargo.ok_or(NationalOpeningError::Policy)?;
    let Some(locations) = providers.get(&(good.good_id, good.unit_id)) else {
        return Ok(Some(BTreeMap::new()));
    };
    let mut weights = Vec::new();
    for actor in builder.actors.values() {
        let Some(process) = actor.process_id else {
            continue;
        };
        if !matches!(actor.location, EconomicLocation::County(_)) || abroad.contains(&process) {
            continue;
        }
        let definition = definitions
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)?;
        weights.push((
            actor.site_id,
            replacement_units(builder, actor, definition)?,
        ));
    }
    let custom = dealing::customs(builder, weights.into_iter())?;
    let makers = dealing::domestic_makers(builder, locations)?;
    let dealt = dealing::deal_makers(
        builder,
        network,
        cargo,
        &custom,
        &makers,
        (1, dealing::Last::Next),
    )?;
    Ok(Some(
        dealt
            .into_iter()
            .filter_map(|(buyer, shares)| match (buyer, shares.first()) {
                (AccountId::Site(site), Some(share)) => Some((site, share.maker)),
                _ => None,
            })
            .collect(),
    ))
}

/// Which domestic processes buy their machines abroad (schema 8): processes in order of
/// sha256(b"NationalEquipmentAbroadV1\0" ++ process id), taken while the replacement machines of those taken stay
/// at or under `floor(total replacement machines x import_bps["equipment"] / 10_000)`, the total being that of every
/// domestic process; a process whose own machines would pass it is skipped, and the next tried. Empty under
/// schema 7 and earlier.
pub(super) fn equipment_abroad(builder: &Builder<'_>) -> Result<BTreeSet<ProcessId>> {
    let GameProcurement::ByProduct { import_bps, .. } = &builder.policy.markets.procurement else {
        return Ok(BTreeSet::new());
    };
    let share = *import_bps
        .get("equipment")
        .ok_or(NationalOpeningError::Policy)?;
    let definitions = definitions(builder)?;
    let mut rows: Vec<([u8; 32], ProcessId, u64)> = Vec::new();
    for actor in builder.actors.values() {
        let Some(process) = actor.process_id else {
            continue;
        };
        if !matches!(actor.location, EconomicLocation::County(_)) {
            continue;
        }
        let definition = definitions
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)?;
        let machines = replacement_units(builder, actor, definition)?;
        let mut identity = b"NationalEquipmentAbroadV1\0".to_vec();
        identity.extend_from_slice(&process.as_bytes());
        rows.push((content_digest::sha256_of(&identity), process, machines));
    }
    let total: u128 = rows
        .iter()
        .map(|(_, _, machines)| u128::from(*machines))
        .sum();
    let bound = total * u128::from(share) / 10_000;
    rows.sort_unstable();
    let (mut taken, mut found) = (0_u128, BTreeSet::new());
    for (_, process, machines) in rows {
        let machines = u128::from(machines);
        if machines > 0 && taken + machines <= bound {
            taken += machines;
            found.insert(process);
        }
    }
    Ok(found)
}

fn bind_installation_work(
    builder: &mut Builder<'_>,
    equipment: &ProductiveEquipment,
) -> Result<()> {
    let processes: BTreeSet<_> = equipment
        .installation_policies
        .iter()
        .map(|policy| policy.process_id)
        .collect();
    for staffing in &mut builder.opening.staffing {
        let actor = builder
            .actors
            .get(&staffing.pool.site_id())
            .ok_or(NationalOpeningError::Identity)?;
        let Some(process) = actor.process_id.filter(|id| processes.contains(id)) else {
            continue;
        };
        let mut sources = staffing.pool.work_sources().to_vec();
        sources.push(StaffingWorkSource::Installation(process));
        staffing.pool = StaffingPoolBinding::try_new(
            staffing.pool.pool_id(),
            staffing.pool.site_id(),
            staffing.pool.unit_id(),
            staffing.pool.labor_force(),
            staffing.pool.policy(),
            sources,
        )
        .map_err(|_| NationalOpeningError::Policy)?;
    }
    Ok(())
}

/// The processes that open with machines, which sets how many ages each may open with (decision 3).
fn processes_with_machines(builder: &Builder<'_>, actors: &[ActorContext]) -> Result<u64> {
    let GameMachines::Workers {
        workers_per_machine,
        ..
    } = &builder.policy.equipment.machines
    else {
        return Ok(0);
    };
    let mut count = 0_u64;
    for actor in actors.iter().filter(|a| a.process_id.is_some()) {
        let workers = workers_per_machine
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)?;
        if machines_for(actor.force, *workers)? > 0 {
            count += 1;
        }
    }
    Ok(count)
}

/// The definitions of a workplace's machines: its trade's, wherever it works. A periphery workplace (PER-378)
/// works the same machine as the core, serving the core's batches a period; its technique is fewer machines a
/// worker (`technique::periphery_machines`), not a machine that serves fewer batches.
struct SiteDefinitions {
    core: BTreeMap<EconomicFunction, EquipmentDefinition>,
}

impl SiteDefinitions {
    fn of(builder: &Builder<'_>) -> Result<Self> {
        Ok(Self {
            core: definitions(builder)?,
        })
    }

    fn get(&self, actor: &ActorContext) -> Result<&EquipmentDefinition> {
        self.core
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)
    }

    fn values(&self) -> impl Iterator<Item = &EquipmentDefinition> {
        self.core.values()
    }
}

/// One definition per trade under schema 8: its id from sha256(b"NationalEquipmentDefinitionV2\0" ++ good ++ unit
/// ++ trade key), `batches_per_unit_per_period = ceil(work_hours_per_person x workers_per_machine /
/// labor_hours_per_batch)` (the most batches a machine can serve in a period), `service_batches_per_unit =
/// batches_per_unit_per_period x life` (ADR371: a machine ages by its nameplate each period, run or idle, so it
/// lasts its trade's life in periods).
/// Under schema 7 and earlier every trade shares the one definition of today.
fn definitions(builder: &Builder<'_>) -> Result<BTreeMap<EconomicFunction, EquipmentDefinition>> {
    let good = builder.commodity("equipment")?;
    let policy = builder.policy;
    if policy.equipment.installation_hours_per_unit == 0 {
        return Err(NationalOpeningError::Policy);
    }
    let make = |identity: Vec<u8>, batches: u64, service: u64| {
        if batches == 0 || service == 0 {
            return Err(NationalOpeningError::Policy);
        }
        Ok(EquipmentDefinition {
            id: EquipmentDefinitionId::from_bytes(content_digest::sha256_of(&identity)),
            equipment_good_id: good.good_id,
            equipment_unit_id: good.unit_id,
            batches_per_unit_per_period: batches,
            service_batches_per_unit: service,
            installation_labor_unit_id: builder.labor_unit,
            installation_hours_per_unit: policy.equipment.installation_hours_per_unit,
        })
    };
    let mut found = BTreeMap::new();
    match &policy.equipment.machines {
        GameMachines::Batches {
            batches_per_unit_per_period,
            service_batches_per_unit,
            ..
        } => {
            let mut identity = b"NationalEquipmentDefinitionV1\0".to_vec();
            identity.extend_from_slice(&good.good_id.as_bytes());
            identity.extend_from_slice(&good.unit_id.as_bytes());
            let definition = make(
                identity,
                *batches_per_unit_per_period,
                *service_batches_per_unit,
            )?;
            for function in policy.recipes.keys() {
                found.insert(*function, definition.clone());
            }
        }
        GameMachines::Workers {
            workers_per_machine,
            life_periods,
        } => {
            for (function, workers) in workers_per_machine {
                let recipe = policy
                    .recipes
                    .get(function)
                    .ok_or(NationalOpeningError::Policy)?;
                let hours = policy
                    .work_hours_per_person
                    .checked_mul(*workers)
                    .ok_or(NationalOpeningError::Arithmetic)?;
                if recipe.labor_hours_per_batch == 0 {
                    return Err(NationalOpeningError::Policy);
                }
                let batches = hours.div_ceil(recipe.labor_hours_per_batch);
                let life = life_periods
                    .get(function)
                    .ok_or(NationalOpeningError::Policy)?;
                let service = batches
                    .checked_mul(*life)
                    .ok_or(NationalOpeningError::Arithmetic)?;
                let mut identity = b"NationalEquipmentDefinitionV2\0".to_vec();
                identity.extend_from_slice(&good.good_id.as_bytes());
                identity.extend_from_slice(&good.unit_id.as_bytes());
                identity.extend_from_slice(function.source_key().as_bytes());
                found.insert(*function, make(identity, batches, service)?);
            }
        }
    }
    Ok(found)
}

/// Under schema 8, the second definition of its trade's machine that a place's only maker of machines is bound
/// to, or `None`: a process outside the counties, with machines, that makes equipment in a place with no other
/// workplace that does (`primary_supplier` finds it none). The definition is the trade's in everything but its
/// service, `SOLE_MAKER_LIFE x service_batches_per_unit`, and its own id.
fn sole_maker(
    builder: &Builder<'_>,
    sourcing: &mut Sourcing<'_, '_>,
    actor: &ActorContext,
    ordinary: &EquipmentDefinition,
) -> Result<Option<EquipmentDefinition>> {
    if builder.policy.trades != TradeSet::Twelve
        || matches!(actor.location, EconomicLocation::County(_))
        || machine_units(builder, actor, actor.force, ordinary)? == 0
    {
        return Ok(None);
    }
    let good = builder.commodity("equipment")?;
    let Some(locations) = sourcing.providers.get(&(good.good_id, good.unit_id)) else {
        return Ok(None);
    };
    if !locations.at(actor.location).contains(&actor.site_id) {
        return Ok(None);
    }
    let other = markets::primary_supplier(
        locations,
        sourcing.network,
        sourcing.preferences,
        actor.location,
        actor.site_id,
        good,
    )?;
    if other.is_some() {
        return Ok(None);
    }
    let mut identity = b"NationalEquipmentSoleMakerV1\0".to_vec();
    identity.extend_from_slice(&ordinary.id.as_bytes());
    Ok(Some(EquipmentDefinition {
        id: EquipmentDefinitionId::from_bytes(content_digest::sha256_of(&identity)),
        service_batches_per_unit: ordinary
            .service_batches_per_unit
            .checked_mul(SOLE_MAKER_LIFE)
            .ok_or(NationalOpeningError::Arithmetic)?,
        ..ordinary.clone()
    }))
}

/// The batches a machine's workers run in its life under schema 8, `life_periods` periods, to the nearest
/// batch (a half up) and at least 1: `max(1, floor((2 x hours x workers x life + L) / (2 x L)))`, in u128.
///
/// # Errors
/// `Policy` for a batch of 0 hours; `Arithmetic` on overflow.
fn machine_life_batches(
    hours_per_person: u64,
    workers_per_machine: u64,
    life_periods: u64,
    labor_hours_per_batch: u64,
) -> Result<u64> {
    if labor_hours_per_batch == 0 {
        return Err(NationalOpeningError::Policy);
    }
    let hours = u128::from(hours_per_person)
        .checked_mul(u128::from(workers_per_machine))
        .and_then(|h| h.checked_mul(u128::from(life_periods)))
        .and_then(|h| h.checked_mul(2))
        .ok_or(NationalOpeningError::Arithmetic)?;
    let batch = u128::from(labor_hours_per_batch);
    let rounded = hours
        .checked_add(batch)
        .ok_or(NationalOpeningError::Arithmetic)?
        / (2 * batch);
    u64::try_from(rounded.max(1)).map_err(|_| NationalOpeningError::Arithmetic)
}

/// A site's machines under schema 8: the persons over the trade's workers a machine, rounded up.
fn machines_for(persons: u64, workers_per_machine: u64) -> Result<u64> {
    if workers_per_machine == 0 {
        return Err(NationalOpeningError::Policy);
    }
    Ok(persons.div_ceil(workers_per_machine))
}

/// The cohorts a process with few machines may open with: 8, or the row bound over the processes when that is fewer; `Bounds` when that is 0.
pub(super) fn machine_ages(processes: u64) -> Result<u64> {
    let room = ROW_BOUND.checked_div(processes).unwrap_or(LEAST_AGES);
    match room.min(LEAST_AGES) {
        0 => Err(NationalOpeningError::Bounds),
        ages => Ok(ages),
    }
}

/// The ages a process of `units` machines opens with: enough that no more than `MACHINES_OF_ONE_AGE` wear out at one
/// close, from `least` to `MOST_AGES`.
fn ages_for(units: u64, least: u64) -> u64 {
    units
        .div_ceil(MACHINES_OF_ONE_AGE)
        .clamp(least, MOST_AGES.max(least))
}

/// A process's cohorts as (machines, percent of life left): `c = min(units, ages)` cohorts, `ages` as `ages_for`
/// raises it from the least the caller gives, cohort `k` holding
/// `units / c` machines plus one for `k < units % c`, at the age `1 + (k x 100 / c + s) % 100` where `s` is the
/// first byte of the process id modulo `100 / c`.
fn cohort_plan(process: ProcessId, units: u64, ages: u64) -> Result<Vec<(u64, u64)>> {
    if ages == 0 || ages > 100 {
        return Err(NationalOpeningError::Bounds);
    }
    let cohorts = units.min(ages_for(units, ages));
    let Some(share) = units.checked_div(cohorts) else {
        return Ok(Vec::new());
    };
    let extra = units % cohorts;
    let start = u64::from(process.as_bytes()[0]) % (100 / cohorts);
    Ok((0..cohorts)
        .map(|k| {
            (
                share + u64::from(k < extra),
                1 + (k * 100 / cohorts + start) % 100,
            )
        })
        .collect())
}

/// A process's opening cohorts under schema 8: up to `ages` cohorts of every age (decision 3). A cohort's
/// remaining service is `life_batches x machines x age / 100`, rounded down and at least 1.
fn opening_cohorts(
    process: ProcessId,
    units: u64,
    life_batches: u64,
    ages: u64,
) -> Result<Vec<InstalledEquipmentCohort>> {
    cohort_plan(process, units, ages)?
        .into_iter()
        .enumerate()
        .map(|(k, (machines, age))| {
            let remaining = u64::try_from(
                (u128::from(life_batches) * u128::from(machines) * u128::from(age) / 100).max(1),
            )
            .map_err(|_| NationalOpeningError::Arithmetic)?;
            let mut identity = b"NationalOpeningEquipmentV2\0".to_vec();
            identity.extend_from_slice(&process.as_bytes());
            identity.push(u8::try_from(k).map_err(|_| NationalOpeningError::Bounds)?);
            Ok(InstalledEquipmentCohort {
                id: EquipmentCohortId::from_bytes(content_digest::sha256_of(&identity)),
                process_id: process,
                units: machines,
                remaining_service_batches: remaining,
                usable_from_period: 1,
            })
        })
        .collect()
}

fn equipment_price(builder: &Builder<'_>, actor: &ActorContext) -> Result<Currency> {
    Ok(builder
        .commodity("equipment")?
        .price
        .as_ref()
        .ok_or(NationalOpeningError::Policy)?
        .scaled(actor.price_scale_bps)
        .map_err(|_| NationalOpeningError::Arithmetic)?
        .opening)
}

fn opening_asset(
    builder: &mut Builder<'_>,
    actor: &ActorContext,
    definition: &EquipmentDefinition,
    (ages, price): (u64, Currency),
    (equipment, position): (&mut ProductiveEquipment, &mut EquipmentPosition),
) -> Result<()> {
    let process = actor.process_id.ok_or(NationalOpeningError::Identity)?;
    equipment.bindings.push(EquipmentBinding {
        process_id: process,
        site_id: actor.site_id,
        definition_id: definition.id,
    });
    match &builder.policy.equipment.machines {
        GameMachines::Batches {
            opening_remaining_service_bps,
            ..
        } => {
            let fractions = *opening_remaining_service_bps;
            batch_asset(builder, actor, definition, fractions, position)
        }
        GameMachines::Workers { .. } => {
            let units = machine_units(builder, actor, actor.force, definition)?;
            worker_assets(builder, actor, definition, (units, ages, price), position)
        }
    }
}

/// Schema 8: a site's machines open in cohorts of every age; each carries the share of its price that is left.
fn worker_assets(
    builder: &mut Builder<'_>,
    actor: &ActorContext,
    definition: &EquipmentDefinition,
    (units, ages, price): (u64, u64, Currency),
    position: &mut EquipmentPosition,
) -> Result<()> {
    let process = actor.process_id.ok_or(NationalOpeningError::Identity)?;
    if units == 0 {
        return Ok(());
    }
    let plan = cohort_plan(process, units, ages)?;
    let cohorts = opening_cohorts(process, units, definition.service_batches_per_unit, ages)?;
    for ((machines, age), cohort) in plan.into_iter().zip(cohorts) {
        let original = super::amount(machines, price)?.micro_units();
        let carrying = original
            .checked_mul(i128::from(age))
            .ok_or(NationalOpeningError::Arithmetic)?
            / 100;
        builder.opening.equipment.push(EquipmentCarryingValue {
            asset: EquipmentAssetId::Installed(cohort.id),
            owner: actor.site_id,
            amount: Currency::from_micro_units(carrying),
        });
        position.cohorts.push(cohort);
    }
    Ok(())
}

/// Schema 7 and earlier: today's single cohort, from the grain's endowment where the site has one.
fn batch_asset(
    builder: &mut Builder<'_>,
    actor: &ActorContext,
    definition: &EquipmentDefinition,
    fractions: [u16; 4],
    position: &mut EquipmentPosition,
) -> Result<()> {
    let process = actor.process_id.ok_or(NationalOpeningError::Identity)?;
    let endowment = builder.endowments.get(&actor.site_id);
    let units = if let Some(endowment) = endowment {
        endowment.equipment_units
    } else {
        machine_units(builder, actor, actor.employed, definition)?
    };
    if units == 0 {
        return Ok(());
    }
    let fraction = fractions[usize::from(actor.site_id.as_bytes()[0]) % fractions.len()];
    if fraction == 0 || fraction > 10_000 {
        return Err(NationalOpeningError::Policy);
    }
    let life = super::quantity(units, definition.service_batches_per_unit)?;
    let remaining = if let Some(endowment) = endowment {
        endowment.equipment_service_batches
    } else {
        u64::try_from(u128::from(life) * u128::from(fraction) / 10_000)
            .map_err(|_| NationalOpeningError::Arithmetic)?
    };
    if remaining == 0 {
        return Err(NationalOpeningError::Policy);
    }
    let mut identity = b"NationalOpeningEquipmentV1\0".to_vec();
    identity.extend_from_slice(&process.as_bytes());
    let id = EquipmentCohortId::from_bytes(content_digest::sha256_of(&identity));
    position.cohorts.push(InstalledEquipmentCohort {
        id,
        process_id: process,
        units,
        remaining_service_batches: remaining,
        usable_from_period: 1,
    });
    let price = equipment_price(builder, actor)?;
    let original = super::amount(units, price)?.micro_units();
    let carrying = (original / 10_000)
        .checked_mul(i128::from(fraction))
        .and_then(|n| n.checked_add((original % 10_000) * i128::from(fraction) / 10_000))
        .ok_or(NationalOpeningError::Arithmetic)?;
    builder.opening.equipment.push(EquipmentCarryingValue {
        asset: EquipmentAssetId::Installed(id),
        owner: actor.site_id,
        amount: Currency::from_micro_units(
            endowment.map_or(carrying, |e| e.equipment_carrying_micros),
        ),
    });
    Ok(())
}

/// One period of a site's machines' wear under schema 8: the machines `machines_for` gives for `actor.force`
/// (lowered at a periphery workplace, `technique::periphery_machines`),
/// times the price they are carried at (`carrying_price`: the posted price of the process's own maker of
/// machines, else the equipment's opening price at the actor's price scale), over its trade's life in periods
/// (ADR371), rounded up. Zero under schema 7 and earlier, whose machines have no life in periods. Read after the offers
/// are sorted (`markets::wire`).
pub(super) fn wear_per_period(builder: &Builder<'_>, actor: &ActorContext) -> Result<Currency> {
    let GameMachines::Workers {
        workers_per_machine,
        life_periods,
    } = &builder.policy.equipment.machines
    else {
        return Ok(Currency::from_micro_units(0));
    };
    let workers = workers_per_machine
        .get(&actor.function)
        .ok_or(NationalOpeningError::Policy)?;
    let life = life_periods
        .get(&actor.function)
        .ok_or(NationalOpeningError::Policy)?;
    let machines = technique::periphery_machines(
        builder,
        actor.function,
        actor.location,
        machines_for(actor.force, *workers)?,
    )?;
    let maker = actor
        .process_id
        .and_then(|process| investment_supplier(builder, process));
    wear(
        machines,
        carrying_price(builder, actor, maker, true)?,
        *life,
    )
}

/// The maker a process buys its machines from, once the equipment is written.
fn investment_supplier(builder: &Builder<'_>, process: ProcessId) -> Option<SiteId> {
    let CatalogCapacity::Rolling(RollingProcessSupply::Equipment(equipment)) =
        &builder.opening.capacity
    else {
        return None;
    };
    let policies = &equipment.investment_policies;
    policies
        .binary_search_by_key(&process, |row| row.process_id)
        .ok()
        .map(|index| policies[index].supplier_site_id)
}

/// The price a process's machines are carried at. Under schema 8, the opening price its maker posts for
/// equipment (`maker`: the supplier of its investment policy; `sorted` says whether the offers are sorted, so
/// that `Builder::offer` reads them, or still being written, so that `Builder::posted_price` does); a process
/// with no maker, and every process under schema 7, keeps the scenario's opening price at its price scale.
fn carrying_price(
    builder: &Builder<'_>,
    actor: &ActorContext,
    maker: Option<SiteId>,
    sorted: bool,
) -> Result<Currency> {
    let own = equipment_price(builder, actor)?;
    let (GameMachines::Workers { .. }, Some(maker)) = (&builder.policy.equipment.machines, maker)
    else {
        return Ok(own);
    };
    let good = builder.commodity("equipment")?;
    let posted = if sorted {
        builder
            .offer(maker, good.good_id, good.unit_id)
            .map(|offer| offer.unit_price)
    } else {
        builder.posted_price(maker, good.good_id, good.unit_id)
    };
    posted.ok_or(NationalOpeningError::MissingObservation)
}

/// What one batch of a trade wears of its machines, under schema 8: the equipment's national opening price over
/// the batches its workers run in the trade's life (`machine_life_batches`), rounded up (O5's refusal reads it).
/// A machine ages by its life whatever it runs (ADR371), so a batch its workers run carries this much. Before
/// schema 8, over the service its definition gives.
///
/// # Errors
/// `Policy` for a trade with no machine definition or recipe; `Arithmetic` on overflow.
pub(super) fn wear_per_batch(
    builder: &Builder<'_>,
    function: EconomicFunction,
) -> Result<Currency> {
    let policy = builder.policy;
    let batches = match &policy.equipment.machines {
        GameMachines::Workers {
            workers_per_machine,
            life_periods,
        } => {
            let recipe = policy
                .recipes
                .get(&function)
                .ok_or(NationalOpeningError::Policy)?;
            let (Some(workers), Some(life)) = (
                workers_per_machine.get(&function),
                life_periods.get(&function),
            ) else {
                return Err(NationalOpeningError::Policy);
            };
            machine_life_batches(
                policy.work_hours_per_person,
                *workers,
                *life,
                recipe.labor_hours_per_batch,
            )?
        }
        GameMachines::Batches { .. } => {
            definitions(builder)?
                .remove(&function)
                .ok_or(NationalOpeningError::Policy)?
                .service_batches_per_unit
        }
    };
    let price = builder
        .commodity("equipment")?
        .price
        .as_ref()
        .ok_or(NationalOpeningError::Policy)?
        .opening
        .micro_units();
    let batches = i128::from(batches);
    if batches == 0 || price < 0 {
        return Err(NationalOpeningError::Arithmetic);
    }
    Ok(Currency::from_micro_units(
        price
            .checked_add(batches - 1)
            .ok_or(NationalOpeningError::Arithmetic)?
            / batches,
    ))
}

/// Its arithmetic: ceil(machines x price / `life_periods`).
fn wear(machines: u64, price: Currency, life_periods: u64) -> Result<Currency> {
    let value = super::amount(machines, price)?.micro_units();
    let life = i128::from(life_periods);
    if life == 0 || value < 0 {
        return Err(NationalOpeningError::Arithmetic);
    }
    let rounded_up = value
        .checked_add(life - 1)
        .ok_or(NationalOpeningError::Arithmetic)?
        / life;
    Ok(Currency::from_micro_units(rounded_up))
}

fn machine_units(
    builder: &Builder<'_>,
    actor: &ActorContext,
    persons: u64,
    definition: &EquipmentDefinition,
) -> Result<u64> {
    if let GameMachines::Workers {
        workers_per_machine,
        ..
    } = &builder.policy.equipment.machines
    {
        let workers = workers_per_machine
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)?;
        return technique::periphery_machines(
            builder,
            actor.function,
            actor.location,
            machines_for(persons, *workers)?,
        );
    }
    if let Some(endowment) = builder.endowments.get(&actor.site_id) {
        if persons == actor.employed {
            return Ok(endowment.equipment_units);
        }
        if persons == actor.force {
            return Ok(endowment.workforce_equipment_units);
        }
        return Err(NationalOpeningError::Identity);
    }
    let batches = super::quantity(persons, builder.policy.work_hours_per_person)?
        / technique::hours(builder, actor.function, actor.location)?;
    Ok(batches.div_ceil(definition.batches_per_unit_per_period))
}

/// The machines a site replaces: those of its whole workforce under schema 8 (O14), of its jobs before.
fn replacement_units(
    builder: &Builder<'_>,
    actor: &ActorContext,
    definition: &EquipmentDefinition,
) -> Result<u64> {
    let persons = match builder.policy.equipment.machines {
        GameMachines::Workers { .. } => actor.force,
        GameMachines::Batches { .. } => actor.employed,
    };
    machine_units(builder, actor, persons, definition)
}

/// The maker a process buys its machines from and the most it buys a period: the one it was dealt, or the
/// nearest in its own place, else (outside the counties, or abroad by share) the next candidate.
fn choose_maker(
    builder: &Builder<'_>,
    actor: &ActorContext,
    starts: u64,
    sourcing: &mut Sourcing<'_, '_>,
) -> Result<Option<(SiteId, u64)>> {
    let Sourcing {
        providers,
        network,
        preferences,
        abroad,
        machines,
        ..
    } = sourcing;
    let process = actor.process_id.ok_or(NationalOpeningError::Identity)?;
    let good = builder.commodity("equipment")?.clone();
    let cargo = good.cargo.ok_or(NationalOpeningError::Policy)?;
    let locations = providers
        .get(&(good.good_id, good.unit_id))
        .ok_or(NationalOpeningError::MissingObservation)?;
    let dealt = machines.filter(|_| {
        matches!(actor.location, EconomicLocation::County(_)) && !abroad.contains(&process)
    });
    let primary = if let Some(dealt) = dealt {
        dealt.get(&actor.site_id).copied()
    } else {
        markets::primary_supplier(
            locations,
            network,
            preferences,
            actor.location,
            actor.site_id,
            &good,
        )?
    };
    let by_product = matches!(
        builder.policy.markets.procurement,
        GameProcurement::ByProduct { .. }
    );
    let domestic = matches!(actor.location, EconomicLocation::County(_));
    let (supplier, cap) = if by_product && domestic && abroad.contains(&process) {
        let secondary =
            markets::secondary_supplier(builder, locations, network, actor.site_id, cargo)?;
        (secondary.or(primary), starts)
    } else if let Some(supplier) = primary {
        (Some(supplier), starts)
    } else {
        let secondary =
            markets::secondary_supplier(builder, locations, network, actor.site_id, cargo)?;
        let cap = if by_product && domestic {
            starts
        } else {
            let share = markets::foreign_share_bps(builder.policy, actor.location, "equipment")?;
            u64::try_from(u128::from(starts) * u128::from(share) / 10_000)
                .map_err(|_| NationalOpeningError::Arithmetic)?
        };
        (secondary, cap)
    };
    Ok(supplier.filter(|_| cap > 0).map(|supplier| (supplier, cap)))
}

fn policies(
    builder: &mut Builder<'_>,
    actor: &ActorContext,
    definition: &EquipmentDefinition,
    equipment: &mut ProductiveEquipment,
    (sourcing, sole): (&mut Sourcing<'_, '_>, bool),
) -> Result<()> {
    let process = actor.process_id.ok_or(NationalOpeningError::Identity)?;
    let Some((starts, maximum)) = installation_policy(builder, actor, definition, equipment)?
    else {
        return Ok(());
    };
    if sole {
        // A place's only maker of machines buys none (`sole_maker`): no inputs, no route, no policy.
        return Ok(());
    }
    for (key, coefficient) in builder.policy.equipment.installation_inputs.clone() {
        markets::procure(
            builder,
            sourcing.providers,
            sourcing.network,
            sourcing.preferences,
            markets::ProcurementNeed {
                buyer: actor.site_id,
                key: &key,
                required: super::quantity(starts, coefficient)?,
                on_day_one: super::quantity(starts, coefficient)?,
                target_bps: builder.policy.supplies_target_bps(actor.function, &key),
            },
        )?;
    }
    let good = builder.commodity("equipment")?.clone();
    let cargo = good.cargo.ok_or(NationalOpeningError::Policy)?;
    let Some((supplier, cap)) = choose_maker(builder, actor, starts, sourcing)? else {
        return Ok(());
    };
    let mut makers = vec![supplier];
    let was_dealt = sourcing
        .machines
        .is_some_and(|dealt| dealt.get(&actor.site_id) == Some(&supplier))
        && matches!(actor.location, EconomicLocation::County(_))
        && !sourcing.abroad.contains(&process);
    let mut others_only_while_shut = false;
    if let Some(ways) = sourcing.ways.as_mut() {
        let locations = sourcing
            .providers
            .get(&(good.good_id, good.unit_id))
            .ok_or(NationalOpeningError::MissingObservation)?;
        let near = (locations, cargo);
        makers.extend(if was_dealt {
            ways.beside(builder, sourcing.network, near, actor, &[supplier])?
        } else if matches!(actor.location, EconomicLocation::County(_)) {
            // The makers at home stand in for the one abroad once its region is cut off, and for no other reason.
            let at_home = ways.for_a_shut_way(builder, sourcing.network, near, actor, supplier)?;
            others_only_while_shut = !at_home.is_empty();
            at_home
        } else {
            ways.abroad(builder, sourcing.network, near, actor, supplier)?
        });
    }
    for maker in makers {
        let from = builder.actors[&maker].location;
        builder
            .opening
            .logistics
            .supplier_routes
            .push(SupplierRoute {
                buyer_site_id: actor.site_id,
                supplier_site_id: maker,
                good_id: good.good_id,
                unit_id: good.unit_id,
                route_id: routes::route_id(from, actor.location, cargo),
                transport_kind: if from == actor.location {
                    SupplierTransport::Local
                } else {
                    SupplierTransport::Staged
                },
            });
    }
    equipment.investment_policies.push(InvestmentPolicy {
        process_id: process,
        supplier_site_id: supplier,
        replacement_target_units: replacement_units(builder, actor, definition)?,
        maximum_installed_units: maximum,
        maximum_purchase_per_period: cap,
        expansion_earnings_fraction_bps: builder.policy.equipment.expansion_earnings_fraction_bps,
        cash_floor: markets::payroll(builder, actor.site_id)?,
        others_only_while_shut,
    });
    Ok(())
}

fn installation_policy(
    builder: &Builder<'_>,
    actor: &ActorContext,
    definition: &EquipmentDefinition,
    equipment: &mut ProductiveEquipment,
) -> Result<Option<(u64, u64)>> {
    let process = actor.process_id.ok_or(NationalOpeningError::Identity)?;
    let maximum = machine_units(builder, actor, actor.force, definition)?;
    let hours = super::quantity(actor.force, builder.policy.work_hours_per_person)?;
    let hours = u64::try_from(
        u128::from(hours) * u128::from(builder.policy.equipment.installation_workforce_hours_bps)
            / 10_000,
    )
    .map_err(|_| NationalOpeningError::Arithmetic)?;
    if maximum == 0 || hours == 0 {
        return Ok(None);
    }
    let starts = hours
        .div_ceil(definition.installation_hours_per_unit)
        .min(maximum);
    equipment.installation_policies.push(InstallationPolicy {
        process_id: process,
        target: InstallationTarget::ProductionPlan {
            replacement_units: replacement_units(builder, actor, definition)?,
        },
        maximum_started_units_per_period: starts,
        maximum_hours_per_period: hours,
    });
    Ok(Some((starts, maximum)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::national_economy::NationalGamePolicy;

    #[test]
    fn wear_is_a_period_of_the_machines_life() {
        let micros = |n| Currency::from_micro_units(n);
        assert_eq!(
            wear(100, micros(1_000_000_000), 100),
            Ok(micros(1_000_000_000))
        );
        assert_eq!(wear(3, micros(1_000_000), 100), Ok(micros(30_000)));
        assert_eq!(wear(1, micros(1_000_001), 100), Ok(micros(10_001)));
        assert_eq!(wear(1, micros(1), 0), Err(NationalOpeningError::Arithmetic));
    }

    fn process(first: u8) -> ProcessId {
        let mut bytes = [7_u8; 32];
        bytes[0] = first;
        ProcessId::from_bytes(bytes)
    }

    #[test]
    fn a_machine_s_life_follows_its_workers_hours() {
        assert_eq!(machine_life_batches(160, 4, 100, 16), Ok(4_000));
        assert_eq!(machine_life_batches(160, 4, 100, 126), Ok(508));
        assert_eq!(machine_life_batches(160, 4, 100, 7_724), Ok(8));
        assert_eq!(machine_life_batches(160, 4, 100, 100_000), Ok(1));
        assert_eq!(machine_life_batches(160, 40, 100, 410), Ok(1_561));
        assert_eq!(
            machine_life_batches(160, 4, 100, 0),
            Err(NationalOpeningError::Policy)
        );
    }

    #[test]
    fn a_definition_lasts_its_trade_s_class_life_at_its_nameplate() {
        let mut policy = NationalGamePolicy::parse(include_str!(
            "../../../../../../content/scenarios/national-rebuilt/defines.toml"
        ))
        .expect("the fixture admits");
        policy
            .recipes
            .get_mut(&EconomicFunction::Food)
            .expect("food recipe")
            .labor_hours_per_batch = 126;
        let transport =
            crate::national_transport::national_transport_reference().expect("transport");
        let builder = Builder::new(&policy, None, transport, None).expect("builder");
        let found = definitions(&builder).expect("definitions");
        let food = &found[&EconomicFunction::Food];
        // ceil(160 x 4 / 126) = 6 batches a period, over food's class life of 12 years at 13 periods a year
        // (ADR371): 6 x 156 = 936.
        assert_eq!(food.batches_per_unit_per_period, 6);
        assert_eq!(food.service_batches_per_unit, 936);
    }

    #[test]
    fn machines_follow_workers_not_batches() {
        // 400 workers of 160 hours, four to a machine: a batch of 16 or of 32 hours changes the batches
        // a machine does (40 or 20), never the machines.
        for (batch_hours, batches_a_machine) in [(16_u64, 40_u64), (32, 20)] {
            assert_eq!((160_u64 * 4).div_ceil(batch_hours), batches_a_machine);
            assert_eq!(machines_for(400, 4), Ok(100));
        }
        assert_eq!(machines_for(401, 4), Ok(101));
        assert_eq!(machines_for(0, 4), Ok(0));
        assert_eq!(machines_for(1, 0), Err(NationalOpeningError::Policy));
    }

    #[test]
    fn ages_spread_over_the_life() {
        let cohorts = opening_cohorts(process(13), 800, 4_000, 8).expect("cohorts");
        assert_eq!(cohorts.len(), 8);
        assert!(cohorts.iter().all(|c| c.units == 100));
        let ages: BTreeSet<u64> = cohorts
            .iter()
            .map(|c| c.remaining_service_batches * 100 / (4_000 * c.units))
            .collect();
        assert_eq!(ages.len(), 8, "eight distinct ages: {ages:?}");
        assert!(ages.iter().all(|a| (1..=100).contains(a)));
        let ids: BTreeSet<_> = cohorts.iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), 8);
        let small = opening_cohorts(process(13), 3, 4_000, 8).expect("cohorts");
        assert_eq!(small.len(), 3);
        assert!(small.iter().all(|c| c.units == 1));
        let uneven = opening_cohorts(process(13), 10, 4_000, 8).expect("cohorts");
        assert_eq!(uneven.iter().map(|c| c.units).sum::<u64>(), 10);
        assert_eq!(uneven.iter().filter(|c| c.units == 2).count(), 2);
        assert_eq!(
            opening_cohorts(process(13), 0, 4_000, 8)
                .expect("none")
                .len(),
            0
        );
        assert_eq!(
            opening_cohorts(process(13), 1, 4_000, 0),
            Err(NationalOpeningError::Bounds)
        );
    }

    /// D261225-machine-ages: a region's whole trade does not wear out an eighth at a time.
    #[test]
    fn many_machines_open_with_many_ages() {
        let lots = |units| {
            let cohorts = opening_cohorts(process(13), units, 4_000, 8).expect("cohorts");
            assert_eq!(cohorts.iter().map(|c| c.units).sum::<u64>(), units);
            (
                cohorts.len(),
                cohorts.iter().map(|c| c.units).max().expect("a lot"),
            )
        };
        assert_eq!(lots(800), (8, 100));
        assert_eq!(lots(801), (9, 89), "one machine more, one age more");
        assert_eq!(lots(2_400), (24, 100), "a middling maker of machines");
        assert_eq!(lots(5_000), (50, 100));
        assert_eq!(
            lots(10_955_361),
            (50, 219_108),
            "builders in the rest of Asia"
        );
        let cohorts = opening_cohorts(process(13), 1_000_000, 4_000, 8).expect("cohorts");
        let ages: BTreeSet<u64> = cohorts
            .iter()
            .map(|c| c.remaining_service_batches * 100 / (4_000 * c.units))
            .collect();
        assert_eq!(ages.len(), 50, "fifty distinct ages: {ages:?}");
        assert!(ages
            .iter()
            .zip(ages.iter().skip(1))
            .all(|(a, b)| b - a == 2));
        assert_eq!(ages_for(10, 6), 6, "the row bound's fewer ages stand");
    }

    #[test]
    fn the_start_of_the_spread_differs_by_process() {
        let age = |first| {
            let c = opening_cohorts(process(first), 1, 4_000, 8).expect("cohorts");
            c[0].remaining_service_batches
        };
        assert_ne!(age(0), age(1));
        assert_eq!(age(0), 40, "1 + 0 = a hundredth of 4,000");
        assert_eq!(age(99), 4_000, "1 + 99 = the whole life");
        assert_eq!(age(100), 40, "the first byte counts modulo 100");
    }

    #[test]
    fn machine_ages_fit_the_row_bound() {
        assert_eq!(machine_ages(7_463), Ok(8));
        assert_eq!(machine_ages(10_000), Ok(6));
        assert_eq!(machine_ages(65_536), Ok(1));
        assert_eq!(machine_ages(65_537), Err(NationalOpeningError::Bounds));
        assert_eq!(machine_ages(0), Ok(8));
    }
}
