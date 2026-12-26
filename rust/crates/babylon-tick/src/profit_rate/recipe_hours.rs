//! The hours each good's catalog recipe takes (λ), used once to value the stock that exists at the opening.
//!
//! The recorded-labor ledger follows every hour worked after the opening, but the stock that exists at the
//! opening carries no hours (`unknown_opening`). Percy's ruling: value that opening stock once at the hours
//! its catalog recipe takes, then let the ledger carry every new hour. λ of a good, in micro-hours per native
//! unit, is the average over the processes that make it, weighted by the capacity installed at the opening, of
//! (the hours of a batch + the inputs of a batch at their λ + the equipment a batch wears + the maintenance a
//! batch uses) / the units a batch makes. Equipment wears one service batch per process batch, and a
//! maintained process uses one service batch of maintenance per batch, as the engine's wear and maintenance
//! receipts count them. At a workplace whose hours do not all go into goods, only the part that does is counted
//! (ADR322 H2), as the ledger counts it from then on.
//!
//! The solve is a monotone Jacobi iteration from zero in whole micro-hours with floor division; it stops when
//! no value changes and refuses when that does not happen within `MAX_ROUNDS`. A good no process makes (an
//! import with no producer, a good only data names) has no λ: the opening book counts its stock as unvalued,
//! never silently as zero hours.

use babylon_material_circuit::{
    CapacitySupply, CircuitAccounting, EquipmentCohortId, EquipmentDefinition,
    EquipmentDefinitionId, GoodId, InstallationId, MaterialCatalog, MaterialCircuitState,
    ProcessId, ProductiveEquipment, RollingProcessSupply, StoringShare, UnitId,
};
use babylon_recorded_labor::{
    self as labor, Book, LaborBasis, LaborId, LaborNode, Position, RecordedLaborError,
    MICROS_PER_HOUR,
};
use std::collections::{BTreeMap, BTreeSet};

/// A good in its native unit.
pub type GoodKey = (GoodId, UnitId);

/// The most rounds the solve takes before it refuses.
pub const MAX_ROUNDS: u32 = 100_000;

/// Closed refusals of the recipe solve and of the opening valuation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipeHoursError {
    /// A figure left the range of the arithmetic: the recipes use more than they make.
    Arithmetic,
    /// Some value still changed after `MAX_ROUNDS` rounds.
    NotConverged {
        /// The rounds taken.
        rounds: u32,
    },
    /// A recipe divides by zero: a batch makes nothing, or a unit of equipment or a maintenance job serves no
    /// batch.
    ZeroDivisor(ProcessId),
    /// The ledger refused the opening's positions.
    Ledger(RecordedLaborError),
    /// An opening position names equipment, an installation, a lot or a maintenance service the state does
    /// not hold, or a node no stock can be.
    UnknownPosition(LaborNode),
}

/// The equipment one process batch wears: its machine and installation materials per unit, the hours of
/// installing a unit, and the service batches a unit gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Installed {
    pub(crate) per_unit: Vec<(GoodKey, u64)>,
    pub(crate) hours_micro: u128,
    pub(crate) service_batches_per_unit: u64,
}

/// The maintenance one process batch uses: the spare parts and hours of a job and the batches a job enables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Upkeep {
    pub(crate) spare: GoodKey,
    pub(crate) spare_units: u64,
    pub(crate) hours_micro: u128,
    pub(crate) batches_per_job: u64,
}

/// One process's recipe for one batch, and its weight among the processes that make its good.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Recipe {
    pub(crate) process: ProcessId,
    pub(crate) output: GoodKey,
    pub(crate) output_per_batch: u64,
    pub(crate) weight: u128,
    pub(crate) hours_micro: u128,
    pub(crate) inputs: Vec<(GoodKey, u64)>,
    pub(crate) installed: Option<Installed>,
    pub(crate) upkeep: Option<Upkeep>,
}

/// The opening stock no recipe values: positions of goods no process makes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unvalued {
    /// The positions counted at zero hours.
    pub positions: u64,
    /// Their native units, summed across goods.
    pub units: u128,
    /// The goods.
    pub goods: BTreeSet<GoodKey>,
}

/// λ of every good a process makes, and the recipe value of a batch of each process's equipment and upkeep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecipeHours {
    goods: BTreeMap<GoodKey, u128>,
    equipment_batch: BTreeMap<ProcessId, u128>,
    equipment_unit: BTreeMap<ProcessId, u128>,
    upkeep_batch: BTreeMap<ProcessId, u128>,
    rounds: u32,
}

impl RecipeHours {
    /// Solve λ from the catalog, weighting processes by the capacity installed in `opening`.
    ///
    /// # Errors
    /// `ZeroDivisor`, `Arithmetic` and `NotConverged` as `solve`.
    pub fn of_catalog(
        catalog: &MaterialCatalog,
        opening: &MaterialCircuitState,
    ) -> Result<Self, RecipeHoursError> {
        Self::solve(&recipes_of(catalog, opening)?)
    }

    /// Solve λ from recipes by monotone Jacobi rounds from zero.
    ///
    /// # Errors
    /// `ZeroDivisor` for a recipe that divides by zero; `Arithmetic` or `NotConverged` when the recipes use
    /// more than they make.
    pub(crate) fn solve(recipes: &[Recipe]) -> Result<Self, RecipeHoursError> {
        for recipe in recipes {
            let zero_unit = recipe
                .installed
                .as_ref()
                .is_some_and(|i| i.service_batches_per_unit == 0);
            let zero_job = recipe
                .upkeep
                .as_ref()
                .is_some_and(|u| u.batches_per_job == 0);
            if recipe.output_per_batch == 0 || zero_unit || zero_job {
                return Err(RecipeHoursError::ZeroDivisor(recipe.process));
            }
        }
        let mut solved = Self {
            goods: recipes.iter().map(|r| (r.output, 0)).collect(),
            ..Self::default()
        };
        for round in 1..=MAX_ROUNDS {
            let next = solved.round(recipes)?;
            if next == solved.goods {
                solved.rounds = round;
                for recipe in recipes {
                    solved.value_assets(recipe)?;
                }
                return Ok(solved);
            }
            solved.goods = next;
        }
        Err(RecipeHoursError::NotConverged { rounds: MAX_ROUNDS })
    }

    /// Micro-hours per native unit of a good; `None` when no process makes it.
    #[must_use]
    pub fn good(&self, key: GoodKey) -> Option<u128> {
        self.goods.get(&key).copied()
    }

    /// Micro-hours in one service batch of a process's equipment; zero for a process without equipment.
    #[must_use]
    pub fn equipment_batch(&self, process: ProcessId) -> u128 {
        self.equipment_batch.get(&process).copied().unwrap_or(0)
    }

    /// Micro-hours in one unit of a process's equipment before it is installed: the machine and its
    /// installation materials, not the installing.
    #[must_use]
    pub fn equipment_unit(&self, process: ProcessId) -> u128 {
        self.equipment_unit.get(&process).copied().unwrap_or(0)
    }

    /// Micro-hours in one service batch of a process's maintenance; zero for a process without maintenance.
    #[must_use]
    pub fn upkeep_batch(&self, process: ProcessId) -> u128 {
        self.upkeep_batch.get(&process).copied().unwrap_or(0)
    }

    /// The rounds the solve took.
    #[must_use]
    pub const fn rounds(&self) -> u32 {
        self.rounds
    }

    fn lambda(&self, key: GoodKey) -> u128 {
        self.good(key).unwrap_or(0)
    }

    fn sum_of(&self, rows: &[(GoodKey, u64)]) -> Result<u128, RecipeHoursError> {
        rows.iter().try_fold(0_u128, |sum, (key, quantity)| {
            self.lambda(*key)
                .checked_mul(u128::from(*quantity))
                .and_then(|value| sum.checked_add(value))
                .ok_or(RecipeHoursError::Arithmetic)
        })
    }

    /// One unit of equipment before installing, and one service batch of it, at the current λ.
    fn installed_values(&self, installed: &Installed) -> Result<(u128, u128), RecipeHoursError> {
        let unit = self.sum_of(&installed.per_unit)?;
        let batch = unit
            .checked_add(installed.hours_micro)
            .ok_or(RecipeHoursError::Arithmetic)?
            / u128::from(installed.service_batches_per_unit);
        Ok((unit, batch))
    }

    fn upkeep_value(&self, upkeep: &Upkeep) -> Result<u128, RecipeHoursError> {
        Ok(self
            .lambda(upkeep.spare)
            .checked_mul(u128::from(upkeep.spare_units))
            .and_then(|parts| parts.checked_add(upkeep.hours_micro))
            .ok_or(RecipeHoursError::Arithmetic)?
            / u128::from(upkeep.batches_per_job))
    }

    /// Micro-hours of one batch of `recipe` at the current λ.
    fn batch_cost(&self, recipe: &Recipe) -> Result<u128, RecipeHoursError> {
        let mut cost = recipe
            .hours_micro
            .checked_add(self.sum_of(&recipe.inputs)?)
            .ok_or(RecipeHoursError::Arithmetic)?;
        if let Some(installed) = &recipe.installed {
            let (_, batch) = self.installed_values(installed)?;
            cost = cost
                .checked_add(batch)
                .ok_or(RecipeHoursError::Arithmetic)?;
        }
        if let Some(upkeep) = &recipe.upkeep {
            cost = cost
                .checked_add(self.upkeep_value(upkeep)?)
                .ok_or(RecipeHoursError::Arithmetic)?;
        }
        Ok(cost)
    }

    /// One Jacobi round: every good's λ from the current values.
    fn round(&self, recipes: &[Recipe]) -> Result<BTreeMap<GoodKey, u128>, RecipeHoursError> {
        // Per good: (Σ weight · per-unit cost, Σ weight, Σ per-unit cost, processes) — the last two are the
        // plain average used when no maker of the good has installed capacity.
        let mut sums: BTreeMap<GoodKey, (u128, u128, u128, u128)> = BTreeMap::new();
        for recipe in recipes {
            let per_unit = self.batch_cost(recipe)? / u128::from(recipe.output_per_batch);
            let row = sums.entry(recipe.output).or_default();
            let weighted = per_unit
                .checked_mul(recipe.weight)
                .ok_or(RecipeHoursError::Arithmetic)?;
            row.0 = row
                .0
                .checked_add(weighted)
                .ok_or(RecipeHoursError::Arithmetic)?;
            row.1 = row
                .1
                .checked_add(recipe.weight)
                .ok_or(RecipeHoursError::Arithmetic)?;
            row.2 = row
                .2
                .checked_add(per_unit)
                .ok_or(RecipeHoursError::Arithmetic)?;
            row.3 = row.3.checked_add(1).ok_or(RecipeHoursError::Arithmetic)?;
        }
        sums.into_iter()
            .map(|(key, (weighted, weight, plain, count))| {
                // A good is in `sums` only with a recipe, so `count` is at least 1.
                let value = weighted
                    .checked_div(weight)
                    .or_else(|| plain.checked_div(count))
                    .ok_or(RecipeHoursError::Arithmetic)?;
                Ok((key, value))
            })
            .collect()
    }

    fn value_assets(&mut self, recipe: &Recipe) -> Result<(), RecipeHoursError> {
        if let Some(installed) = &recipe.installed {
            let (unit, batch) = self.installed_values(installed)?;
            self.equipment_unit.insert(recipe.process, unit);
            self.equipment_batch.insert(recipe.process, batch);
        }
        if let Some(upkeep) = &recipe.upkeep {
            let value = self.upkeep_value(upkeep)?;
            self.upkeep_batch.insert(recipe.process, value);
        }
        Ok(())
    }

    /// The book of `state`'s positions, each valued once at its recipe hours and still marked
    /// `unknown_opening`, and the positions no recipe values.
    ///
    /// # Errors
    /// `Ledger` when the ledger refuses the positions; `UnknownPosition`; `Arithmetic`.
    pub fn opening_book(
        &self,
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
    ) -> Result<(Book, Unvalued), RecipeHoursError> {
        let positions = labor::positions_of(catalog, state).map_err(RecipeHoursError::Ledger)?;
        let holders = Holders::of(state);
        let mut book = Book::new();
        let mut unvalued = Unvalued::default();
        for (node, quantity) in positions {
            let valued = self.per_unit(node, &holders)?;
            if valued.is_none() {
                let good = holders
                    .good_of(node)
                    .ok_or(RecipeHoursError::UnknownPosition(node))?;
                unvalued.positions = unvalued
                    .positions
                    .checked_add(1)
                    .ok_or(RecipeHoursError::Arithmetic)?;
                unvalued.units = unvalued
                    .units
                    .checked_add(u128::from(quantity))
                    .ok_or(RecipeHoursError::Arithmetic)?;
                unvalued.goods.insert(good);
            }
            let per_unit = valued.unwrap_or(0);
            let recorded_micro_hours = per_unit
                .checked_mul(u128::from(quantity))
                .ok_or(RecipeHoursError::Arithmetic)?;
            book.insert(
                node,
                Position {
                    quantity,
                    basis: LaborBasis {
                        recorded_micro_hours,
                        unknown_opening: true,
                    },
                },
            );
        }
        Ok((book, unvalued))
    }

    /// Micro-hours per unit of a position's quantity; `None` for a good no process makes.
    fn per_unit(
        &self,
        node: LaborNode,
        holders: &Holders,
    ) -> Result<Option<u128>, RecipeHoursError> {
        let unknown = RecipeHoursError::UnknownPosition(node);
        Ok(match node {
            LaborNode::SiteStock { .. }
            | LaborNode::HouseholdStock { .. }
            | LaborNode::Freight { .. } => {
                let good = holders.good_of(node).ok_or(unknown)?;
                self.good(good)
            }
            LaborNode::Equipment { cohort } => {
                let process = holders
                    .cohorts
                    .get(&EquipmentCohortId::from_bytes(cohort.0))
                    .ok_or(unknown)?;
                Some(self.equipment_batch(*process))
            }
            LaborNode::Installation { installation } => {
                let process = holders
                    .installations
                    .get(&InstallationId::from_bytes(installation.0))
                    .ok_or(unknown)?;
                Some(self.equipment_unit(*process))
            }
            LaborNode::Maintenance { process } => {
                Some(self.upkeep_batch(ProcessId::from_bytes(process.0)))
            }
            LaborNode::Process { .. }
            | LaborNode::Work { .. }
            | LaborNode::HouseholdWork { .. }
            | LaborNode::CommonLand { .. }
            | LaborNode::Sink { .. } => return Err(unknown),
        })
    }
}

/// What the state's holders of hours hold: each cohort's and each installation's process, each lot's good.
pub(crate) struct Holders {
    pub(crate) cohorts: BTreeMap<EquipmentCohortId, ProcessId>,
    pub(crate) installations: BTreeMap<InstallationId, ProcessId>,
    lots: BTreeMap<[u8; 32], GoodKey>,
}

impl Holders {
    pub(crate) fn of(state: &MaterialCircuitState) -> Self {
        let equipment = &state.capacity_reservations.equipment;
        let mut lots: BTreeMap<[u8; 32], GoodKey> = state
            .freight
            .iter()
            .map(|lot| (lot.lot_id.as_bytes(), (lot.good_id, lot.unit_id)))
            .collect();
        if let CircuitAccounting::Monetary(economy) = &state.accounting {
            for lot in &economy.aid.freight {
                lots.insert(lot.lot_id.as_bytes(), (lot.good_id, lot.unit_id));
            }
        }
        Self {
            cohorts: equipment
                .cohorts
                .iter()
                .map(|c| (c.id, c.process_id))
                .collect(),
            installations: equipment
                .pending
                .iter()
                .map(|p| (p.id, p.process_id))
                .collect(),
            lots,
        }
    }

    /// The good a stock or lot node holds.
    fn good_of(&self, node: LaborNode) -> Option<GoodKey> {
        let key =
            |good: LaborId, unit: LaborId| (GoodId::from_bytes(good.0), UnitId::from_bytes(unit.0));
        match node {
            LaborNode::SiteStock { good, unit, .. }
            | LaborNode::HouseholdStock { good, unit, .. } => Some(key(good, unit)),
            LaborNode::Freight { lot } => self.lots.get(&lot.0).copied(),
            _ => None,
        }
    }
}

/// The micro-hours of `hours` that go into goods at a workplace that stores `bps` ten-thousandths of them.
fn stored_micro(hours: u64, bps: u16) -> Result<u128, RecipeHoursError> {
    u128::from(hours)
        .checked_mul(MICROS_PER_HOUR)
        .and_then(|micro| micro.checked_mul(u128::from(bps)))
        .map(|micro| micro / u128::from(StoringShare::WHOLE_BPS))
        .ok_or(RecipeHoursError::Arithmetic)
}

/// What the recipes read of the catalog and the opening, by the process, each row met once: a country has tens of
/// thousands of processes, and a scan of every row for each took half a minute at each opening of a game.
struct RowsByProcess<'a> {
    /// The hours a batch takes.
    hours: BTreeMap<ProcessId, u128>,
    /// The definition of the equipment a process runs on.
    equipment: BTreeMap<ProcessId, &'a EquipmentDefinition>,
    /// What a unit of each definition takes to install.
    installation: BTreeMap<EquipmentDefinitionId, Vec<(GoodKey, u64)>>,
    /// The batches a period installed at the opening.
    capacity: BTreeMap<ProcessId, u128>,
}

impl<'a> RowsByProcess<'a> {
    fn read(
        catalog: &'a MaterialCatalog,
        opening: &MaterialCircuitState,
    ) -> Result<Self, RecipeHoursError> {
        let mut hours = BTreeMap::new();
        for row in &catalog.labor_coefficients {
            let bps = catalog
                .process_outputs
                .binary_search_by_key(&row.process_id, |output| output.process_id)
                .map_or(StoringShare::WHOLE_BPS, |index| {
                    catalog.storing_bps(catalog.process_outputs[index].site_id)
                });
            add(
                &mut hours,
                row.process_id,
                stored_micro(row.quantity_per_batch, bps)?,
            )?;
        }
        let content = catalog.equipment_content();
        let mut installation = BTreeMap::<_, Vec<_>>::new();
        for row in content.into_iter().flat_map(|c| &c.installation_inputs) {
            installation
                .entry(row.definition_id)
                .or_default()
                .push(((row.good_id, row.unit_id), row.quantity_per_equipment_unit));
        }
        Ok(Self {
            hours,
            equipment: content.map_or_else(BTreeMap::new, equipment_of),
            installation,
            capacity: installed_capacity(catalog, opening)?,
        })
    }
}

/// The definition each process's first binding names.
fn equipment_of(content: &ProductiveEquipment) -> BTreeMap<ProcessId, &EquipmentDefinition> {
    let mut definitions = BTreeMap::new();
    for definition in &content.definitions {
        definitions.entry(definition.id).or_insert(definition);
    }
    let mut equipment = BTreeMap::new();
    for binding in &content.bindings {
        if let Some(definition) = definitions.get(&binding.definition_id) {
            equipment.entry(binding.process_id).or_insert(*definition);
        }
    }
    equipment
}

fn add<K: Ord>(sums: &mut BTreeMap<K, u128>, key: K, amount: u128) -> Result<(), RecipeHoursError> {
    let sum = sums.entry(key).or_default();
    *sum = sum
        .checked_add(amount)
        .ok_or(RecipeHoursError::Arithmetic)?;
    Ok(())
}

/// Every process's recipe from the catalog, weighted by the capacity installed in `opening`.
///
/// # Errors
/// `Arithmetic` when a figure overflows.
pub(crate) fn recipes_of(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
) -> Result<Vec<Recipe>, RecipeHoursError> {
    let rows = RowsByProcess::read(catalog, opening)?;
    catalog
        .process_outputs
        .iter()
        .map(|output| {
            let process = output.process_id;
            let first = catalog
                .input_coefficients
                .partition_point(|c| c.process_id < process);
            let inputs = catalog.input_coefficients[first..]
                .iter()
                .take_while(|c| c.process_id == process)
                .map(|c| ((c.good_id, c.unit_id), c.quantity_per_batch))
                .collect();
            let installed = rows
                .equipment
                .get(&process)
                .map(|definition| -> Result<Installed, RecipeHoursError> {
                    let machine = (
                        (definition.equipment_good_id, definition.equipment_unit_id),
                        1,
                    );
                    let materials = rows.installation.get(&definition.id);
                    Ok(Installed {
                        per_unit: std::iter::once(machine)
                            .chain(materials.into_iter().flatten().copied())
                            .collect(),
                        hours_micro: stored_micro(
                            definition.installation_hours_per_unit,
                            catalog.storing_bps(output.site_id),
                        )?,
                        service_batches_per_unit: definition.service_batches_per_unit,
                    })
                })
                .transpose()?;
            let upkeep = catalog
                .maintenance_binding
                .as_ref()
                .filter(|b| b.consumer_process_id == process)
                .map(|b| -> Result<Upkeep, RecipeHoursError> {
                    Ok(Upkeep {
                        spare: (b.spare_good_id, b.spare_unit_id),
                        spare_units: b.spare_units_per_job,
                        hours_micro: stored_micro(
                            b.labor_units_per_job,
                            catalog.storing_bps(b.provider_site_id),
                        )?,
                        batches_per_job: b.enabled_batches_per_job,
                    })
                })
                .transpose()?;
            Ok(Recipe {
                process,
                output: (output.good_id, output.unit_id),
                output_per_batch: output.quantity_per_batch,
                weight: rows.capacity.get(&process).copied().unwrap_or(1),
                hours_micro: rows.hours.get(&process).copied().unwrap_or(0),
                inputs,
                installed,
                upkeep,
            })
        })
        .collect()
}

/// Batches a period of each process's capacity installed at the opening: its cohorts' units times the rate of its
/// equipment, or its nameplate. A process that has neither has no row, and counts for 1.
fn installed_capacity(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
) -> Result<BTreeMap<ProcessId, u128>, RecipeHoursError> {
    let mut capacity = BTreeMap::new();
    let CapacitySupply::Rolling(supply) = &catalog.capacity_policy else {
        return Ok(capacity);
    };
    match &supply.processes {
        RollingProcessSupply::CapturedNameplate(rows) => {
            for row in rows {
                capacity
                    .entry(row.process_id)
                    .or_insert_with(|| u128::from(row.batches_per_period));
            }
        }
        RollingProcessSupply::Equipment(content) => {
            let equipment = equipment_of(content);
            for binding in &content.bindings {
                capacity.entry(binding.process_id).or_insert(0);
            }
            for cohort in &opening.capacity_reservations.equipment.cohorts {
                if !capacity.contains_key(&cohort.process_id) {
                    continue;
                }
                let rate = equipment
                    .get(&cohort.process_id)
                    .map_or(0, |d| u128::from(d.batches_per_unit_per_period));
                let batches = u128::from(cohort.units)
                    .checked_mul(rate)
                    .ok_or(RecipeHoursError::Arithmetic)?;
                add(&mut capacity, cohort.process_id, batches)?;
            }
        }
    }
    Ok(capacity)
}

#[cfg(test)]
#[path = "recipe_hours_tests.rs"]
mod tests;
