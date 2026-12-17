//! The reading itself: two books carried from period to period, and what each period's fold gives.
//!
//! The reading opens once, at the campaign's opening, with two books of the same positions: the estimate,
//! each position valued at its recipe hours (`RecipeHours::opening_book`), and the recorded book, each
//! position at zero (`babylon_recorded_labor::opening_book`). Each close folds both books over the period
//! with `Carry::Hours` and keeps the closing books for the next close. Everything the period measures is read
//! from the estimate's fold; the recorded fold says how much of it still rests on the opening estimate.
//!
//! The households' purses are opened once too and follow the money of every period, so money paid as wages
//! keeps its kind after the period it was paid in. The hours of what reached households paid with wages are
//! v; they are shared out to the sites by the wages each accrued in the period. Money only shares v out:
//! every total stays in hours.

use super::composition::{HoursComposition, SiteKind};
use super::recipe_hours::{Holders, RecipeHours, RecipeHoursError, Unvalued};
use crate::class_wage_hours::{self, Orders};
use babylon_material_circuit::{
    AccountId, CapacitySupply, EquipmentCohortId, InstallationId, MaterialCatalog,
    MaterialCircuitState, MaterialCircuitTransition, MoneyTransferReceipt, ProcessId,
    RollingProcessSupply, SiteId, WageAccrualReceipt,
};
use babylon_recorded_labor::{
    self as labor, Book, Carry, ClaimError, ClaimHours, Handed, LaborEdge, LaborId, LaborNode,
    LaborReceiptFamily, Paid, PeriodView, Purses, RecordedLaborError,
};
use std::collections::BTreeMap;

/// Closed refusals of the reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfitRateError {
    /// The recipes would not solve, or the opening would not value.
    Recipes(RecipeHoursError),
    /// The ledger refused the period.
    Ledger(RecordedLaborError),
    /// The purses could not follow the period's money, or do not match its book.
    Claim(ClaimError),
    /// An agency's paid visit is in a transition, whose hours the reading does not follow.
    Agency,
    /// The two folds handed over different moves.
    RunsDiffer,
    /// Goods reached a household by no order of the period.
    Unordered,
    /// A process the catalog does not name.
    UnknownProcess(ProcessId),
    /// Work posted to a node that is no process, maintenance or installation, and not by a merchant.
    UnexpectedWork(LaborNode),
    /// A closing position names equipment or an installation the closing state does not hold.
    UnknownHolder(LaborNode),
    /// A wage accrued below zero.
    NegativeWage,
    /// A figure left the range of the arithmetic.
    Arithmetic,
}

/// One site's period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SiteRow {
    /// What the site is to the reading.
    pub kind: SiteKind,
    /// Its hours.
    pub hours: HoursComposition,
}

/// One period's reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfitRatePeriod {
    /// The period closed.
    pub period: u64,
    /// Every site with any hours, wage or capacity in the period.
    pub sites: BTreeMap<SiteId, SiteRow>,
    /// Hours in what reached households, split by the money that paid for it.
    pub to_households: ClaimHours,
    /// The part of v that went to wages of employers that are not sites, and the rounding of the share-out.
    pub variable_unattributed: u128,
    /// All hours held at the close, in the estimate's book.
    pub closing_estimate: u128,
    /// All hours held at the close, in the recorded book.
    pub closing_recorded: u128,
}

/// The receipts and states of one period that the reading reads.
pub struct PeriodRecords<'a> {
    /// The ledger's view of the period.
    pub view: PeriodView<'a>,
    /// The period's money transfers, in their order.
    pub money_transfers: &'a [MoneyTransferReceipt],
    /// The period's wage accruals.
    pub wage_accruals: &'a [WageAccrualReceipt],
}

/// The rate of profit read in hours, carried from the opening period to period.
#[derive(Clone, Debug)]
pub struct ProfitRateReading {
    recipes: RecipeHours,
    unvalued: Unvalued,
    opening_estimate: u128,
    estimate: Book,
    recorded: Book,
    purses: Purses,
    process_sites: BTreeMap<ProcessId, SiteId>,
    kinds: BTreeMap<SiteId, SiteKind>,
}

fn sum(total: &mut u128, amount: u128) -> Result<(), ProfitRateError> {
    *total = total
        .checked_add(amount)
        .ok_or(ProfitRateError::Arithmetic)?;
    Ok(())
}

impl ProfitRateReading {
    /// Open the reading at the campaign's opening.
    ///
    /// # Errors
    /// `Recipes` when the recipes do not solve or the opening does not value; `Ledger`; `Claim` when the
    /// opening keeps no money book.
    pub fn open(
        catalog: &MaterialCatalog,
        opening: &MaterialCircuitState,
    ) -> Result<Self, ProfitRateError> {
        let recipes =
            RecipeHours::of_catalog(catalog, opening).map_err(ProfitRateError::Recipes)?;
        let (estimate, unvalued) = recipes
            .opening_book(catalog, opening)
            .map_err(ProfitRateError::Recipes)?;
        let recorded =
            labor::opening_book(catalog, opening, Carry::Hours).map_err(ProfitRateError::Ledger)?;
        let opening_estimate = book_total(&estimate)?;
        let purses = Purses::open(opening).map_err(ProfitRateError::Claim)?;
        let process_sites = catalog
            .process_outputs
            .iter()
            .map(|o| (o.process_id, o.site_id))
            .collect();
        let mut kinds: BTreeMap<SiteId, SiteKind> = catalog
            .merchants
            .iter()
            .map(|m| (m.site_id, SiteKind::Merchant))
            .collect();
        for output in &catalog.process_outputs {
            kinds.insert(output.site_id, SiteKind::Producing);
        }
        Ok(Self {
            recipes,
            unvalued,
            opening_estimate,
            estimate,
            recorded,
            purses,
            process_sites,
            kinds,
        })
    }

    /// λ and the recipe values the opening was valued at.
    #[must_use]
    pub const fn recipes(&self) -> &RecipeHours {
        &self.recipes
    }

    /// The opening stock no recipe valued.
    #[must_use]
    pub const fn unvalued(&self) -> &Unvalued {
        &self.unvalued
    }

    /// All hours the opening estimate put into the opening book.
    #[must_use]
    pub const fn opening_estimate(&self) -> u128 {
        self.opening_estimate
    }

    /// What a site is to the reading.
    #[must_use]
    pub fn kind_of(&self, site: SiteId) -> SiteKind {
        self.kinds.get(&site).copied().unwrap_or(SiteKind::Other)
    }

    /// Read the period `before` closed into `transition`.
    ///
    /// # Errors
    /// `Agency` for a period with agency visits; as `close_records`.
    pub fn close(
        &mut self,
        catalog: &MaterialCatalog,
        before: &MaterialCircuitState,
        transition: &MaterialCircuitTransition,
    ) -> Result<ProfitRatePeriod, ProfitRateError> {
        if !transition.agency_attendance.is_empty() {
            return Err(ProfitRateError::Agency);
        }
        self.close_records(
            catalog,
            &PeriodRecords {
                view: class_wage_hours::view_of(before, transition),
                money_transfers: &transition.money_transfers,
                wage_accruals: &transition.wage_accruals,
            },
        )
    }

    /// Read one period from its records. The books and purses move on only when the whole period reads.
    ///
    /// # Errors
    /// `Ledger` when the ledger refuses the period; `Claim` when the purses cannot follow its money;
    /// `RunsDiffer`, `Unordered`, `UnknownProcess`, `UnexpectedWork`, `UnknownHolder`, `NegativeWage`,
    /// `Arithmetic`.
    pub fn close_records(
        &mut self,
        catalog: &MaterialCatalog,
        records: &PeriodRecords<'_>,
    ) -> Result<ProfitRatePeriod, ProfitRateError> {
        let view = &records.view;
        let estimate = labor::fold_period(&self.estimate, catalog, view, Carry::Hours)
            .map_err(ProfitRateError::Ledger)?;
        let recorded = labor::fold_period(&self.recorded, catalog, view, Carry::Hours)
            .map_err(ProfitRateError::Ledger)?;
        let mut purses = self.purses.clone();
        let paid = purses
            .follow(records.money_transfers)
            .map_err(ProfitRateError::Claim)?;
        purses.check(view.after).map_err(ProfitRateError::Claim)?;
        let orders = Orders {
            fulfillments: view.receipts.local_fulfillments,
            services: view.receipts.service_performance,
        };
        let to_households = to_households(orders, &paid, &estimate.handed, &recorded.handed)?;
        let (wages, all_wages) = wages_by_site(records.wage_accruals)?;
        let (variable, variable_unattributed) = share_out(to_households.work, &wages, all_wages)?;
        let mut sites: BTreeMap<SiteId, HoursComposition> = BTreeMap::new();
        for (site, flow) in flows(&estimate.edges, &self.process_sites)? {
            let row = sites.entry(site).or_default();
            row.living = flow.living;
            row.handling = flow.handling;
            row.constant_used = flow.constant;
        }
        for (site, flow) in flows(&recorded.edges, &self.process_sites)? {
            sites.entry(site).or_default().constant_used_recorded = flow.constant;
        }
        for (site, hours) in variable {
            sites.entry(site).or_default().variable = hours;
        }
        let holders = Holders::of(view.after);
        for (site, hours) in held(&estimate.closing, &holders, &self.process_sites)? {
            sites.entry(site).or_default().capital_advanced = hours;
        }
        for (site, hours) in held(&recorded.closing, &holders, &self.process_sites)? {
            sites.entry(site).or_default().capital_advanced_recorded = hours;
        }
        self.add_batches(catalog, view, &mut sites)?;
        let result = ProfitRatePeriod {
            period: view.period,
            sites: sites
                .into_iter()
                .map(|(site, hours)| {
                    let kind = self.kind_of(site);
                    (site, SiteRow { kind, hours })
                })
                .collect(),
            to_households,
            variable_unattributed,
            closing_estimate: estimate.closing_recorded,
            closing_recorded: recorded.closing_recorded,
        };
        self.estimate = estimate.closing;
        self.recorded = recorded.closing;
        self.purses = purses;
        Ok(result)
    }

    /// The batches each site produced and the capacity it had at the period's opening.
    fn add_batches(
        &self,
        catalog: &MaterialCatalog,
        view: &PeriodView<'_>,
        sites: &mut BTreeMap<SiteId, HoursComposition>,
    ) -> Result<(), ProfitRateError> {
        let mut produced: BTreeMap<ProcessId, u128> = BTreeMap::new();
        for row in view.receipts.production {
            sum(
                produced.entry(row.process_id).or_default(),
                u128::from(row.produced_batches),
            )?;
        }
        for (&process, &site) in &self.process_sites {
            let batches = produced.get(&process).copied().unwrap_or(0);
            let capacity = capacity(catalog, view.before, process)?;
            if batches == 0 && capacity.is_none_or(|c| c == 0) {
                continue;
            }
            let row = sites.entry(site).or_default();
            sum(&mut row.produced_batches, batches)?;
            if let Some(capacity) = capacity {
                sum(&mut row.capacity_batches, capacity)?;
                sum(&mut row.produced_within_capacity, batches)?;
            }
        }
        if let Some(process) = produced
            .keys()
            .find(|p| !self.process_sites.contains_key(p))
        {
            return Err(ProfitRateError::UnknownProcess(*process));
        }
        Ok(())
    }
}

fn book_total(book: &Book) -> Result<u128, ProfitRateError> {
    book.values().try_fold(0_u128, |total, position| {
        total
            .checked_add(position.basis.recorded_micro_hours)
            .ok_or(ProfitRateError::Arithmetic)
    })
}

/// One site's flows of the period in one fold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Flow {
    pub(crate) living: u128,
    pub(crate) handling: u128,
    pub(crate) constant: u128,
}

fn site_of_process(
    process: LaborId,
    process_sites: &BTreeMap<ProcessId, SiteId>,
) -> Result<SiteId, ProfitRateError> {
    let process = ProcessId::from_bytes(process.0);
    process_sites
        .get(&process)
        .copied()
        .ok_or(ProfitRateError::UnknownProcess(process))
}

/// Living labour, merchants' handling and constant capital used up, by site, from one fold's edges.
///
/// # Errors
/// `UnexpectedWork`; `UnknownProcess`; `Arithmetic`.
pub(crate) fn flows(
    edges: &[LaborEdge],
    process_sites: &BTreeMap<ProcessId, SiteId>,
) -> Result<BTreeMap<SiteId, Flow>, ProfitRateError> {
    let mut result: BTreeMap<SiteId, Flow> = BTreeMap::new();
    for edge in edges {
        let hours = edge.basis.recorded_micro_hours;
        match (edge.source, edge.destination) {
            (LaborNode::Work { site, .. }, destination) => {
                let row = result.entry(SiteId::from_bytes(site.0)).or_default();
                match destination {
                    LaborNode::Process { .. }
                    | LaborNode::Maintenance { .. }
                    | LaborNode::Installation { .. } => sum(&mut row.living, hours)?,
                    _ if edge.receipt.family == LaborReceiptFamily::Handling => {
                        sum(&mut row.handling, hours)?;
                    }
                    other => return Err(ProfitRateError::UnexpectedWork(other)),
                }
            }
            (
                LaborNode::SiteStock { .. }
                | LaborNode::Equipment { .. }
                | LaborNode::Maintenance { .. },
                LaborNode::Process { process },
            ) => {
                let site = site_of_process(process, process_sites)?;
                sum(&mut result.entry(site).or_default().constant, hours)?;
            }
            _ => {}
        }
    }
    Ok(result)
}

/// The hours each site holds as capital at the close: its equipment, installations in progress, the
/// maintenance service of its processes, and its stock. Households' stock and freight are no site's.
///
/// # Errors
/// `UnknownHolder`; `UnknownProcess`; `Arithmetic`.
pub(crate) fn held(
    book: &Book,
    holders: &Holders,
    process_sites: &BTreeMap<ProcessId, SiteId>,
) -> Result<BTreeMap<SiteId, u128>, ProfitRateError> {
    let mut result: BTreeMap<SiteId, u128> = BTreeMap::new();
    for (&node, position) in book {
        let unknown = ProfitRateError::UnknownHolder(node);
        let site = match node {
            LaborNode::SiteStock { site, .. } => SiteId::from_bytes(site.0),
            LaborNode::Equipment { cohort } => {
                let process = holders
                    .cohorts
                    .get(&EquipmentCohortId::from_bytes(cohort.0))
                    .ok_or(unknown)?;
                *process_sites
                    .get(process)
                    .ok_or(ProfitRateError::UnknownProcess(*process))?
            }
            LaborNode::Installation { installation } => {
                let process = holders
                    .installations
                    .get(&InstallationId::from_bytes(installation.0))
                    .ok_or(unknown)?;
                *process_sites
                    .get(process)
                    .ok_or(ProfitRateError::UnknownProcess(*process))?
            }
            LaborNode::Maintenance { process } => site_of_process(process, process_sites)?,
            _ => continue,
        };
        sum(
            result.entry(site).or_default(),
            position.basis.recorded_micro_hours,
        )?;
    }
    Ok(result)
}

/// The hours of what reached households, split by the money that paid for each order.
///
/// # Errors
/// `RunsDiffer`; `Unordered`; `Claim`.
pub(crate) fn to_households(
    orders: Orders<'_>,
    paid: &Paid,
    estimate: &[Handed],
    recorded: &[Handed],
) -> Result<ClaimHours, ProfitRateError> {
    if estimate.len() != recorded.len() {
        return Err(ProfitRateError::RunsDiffer);
    }
    let mut total = ClaimHours::default();
    for (moved, other) in estimate.iter().zip(recorded) {
        if (moved.receipt, moved.from, moved.to, moved.quantity)
            != (other.receipt, other.from, other.to, other.quantity)
        {
            return Err(ProfitRateError::RunsDiffer);
        }
        if !matches!(moved.to, LaborNode::HouseholdStock { .. }) {
            continue;
        }
        let order =
            class_wage_hours::order_of(orders, moved).map_err(|_| ProfitRateError::Unordered)?;
        let mix = paid
            .get(&order)
            .ok_or(ProfitRateError::Claim(ClaimError::Unpaid))?;
        let split = labor::split_hours(moved.basis.recorded_micro_hours, mix)
            .map_err(ProfitRateError::Claim)?;
        total.add(split).map_err(ProfitRateError::Claim)?;
    }
    Ok(total)
}

/// The wages each site accrued, and all wages accrued, in millionths of money.
///
/// # Errors
/// `NegativeWage`; `Arithmetic`.
pub(crate) fn wages_by_site(
    accruals: &[WageAccrualReceipt],
) -> Result<(BTreeMap<SiteId, u128>, u128), ProfitRateError> {
    let mut by_site: BTreeMap<SiteId, u128> = BTreeMap::new();
    let mut all = 0_u128;
    for accrual in accruals {
        let amount = u128::try_from(accrual.amount.micro_units())
            .map_err(|_| ProfitRateError::NegativeWage)?;
        sum(&mut all, amount)?;
        if let AccountId::Site(site) = accrual.employer {
            sum(by_site.entry(site).or_default(), amount)?;
        }
    }
    Ok((by_site, all))
}

/// v shared out to the sites by their wages: each its floor share; what is left, the share of employers that
/// are not sites and the rounding, apart.
///
/// # Errors
/// `Arithmetic`.
pub(crate) fn share_out(
    variable: u128,
    wages: &BTreeMap<SiteId, u128>,
    all_wages: u128,
) -> Result<(BTreeMap<SiteId, u128>, u128), ProfitRateError> {
    let mut shares = BTreeMap::new();
    let mut given = 0_u128;
    if let (Some(whole), Some(rest)) = (
        variable.checked_div(all_wages),
        variable.checked_rem(all_wages),
    ) {
        for (&site, &wage) in wages {
            // The floor of variable * wage / all_wages, without the product of the two.
            let share = whole
                .checked_mul(wage)
                .and_then(|whole| {
                    rest.checked_mul(wage)
                        .and_then(|part| part.checked_div(all_wages))
                        .and_then(|part| whole.checked_add(part))
                })
                .ok_or(ProfitRateError::Arithmetic)?;
            sum(&mut given, share)?;
            shares.insert(site, share);
        }
    }
    let rest = variable
        .checked_sub(given)
        .ok_or(ProfitRateError::Arithmetic)?;
    Ok((shares, rest))
}

/// Batches a period of a process's capacity usable at the opening of `state`'s period: its usable cohorts,
/// each at most its rate and its remaining service, or its nameplate; `None` where the catalog states none.
///
/// # Errors
/// `Arithmetic`.
fn capacity(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    process: ProcessId,
) -> Result<Option<u128>, ProfitRateError> {
    let CapacitySupply::Rolling(supply) = &catalog.capacity_policy else {
        return Ok(None);
    };
    match &supply.processes {
        RollingProcessSupply::CapturedNameplate(rows) => Ok(rows
            .iter()
            .find(|r| r.process_id == process)
            .map(|r| u128::from(r.batches_per_period))),
        RollingProcessSupply::Equipment(content) => {
            let Some(binding) = content.bindings.iter().find(|b| b.process_id == process) else {
                return Ok(None);
            };
            let Some(definition) = content
                .definitions
                .iter()
                .find(|d| d.id == binding.definition_id)
            else {
                return Ok(None);
            };
            let mut total = 0_u128;
            for cohort in &state.capacity_reservations.equipment.cohorts {
                if cohort.process_id != process || cohort.usable_from_period > state.period {
                    continue;
                }
                let rate = cohort
                    .units
                    .checked_mul(definition.batches_per_unit_per_period)
                    .ok_or(ProfitRateError::Arithmetic)?;
                sum(
                    &mut total,
                    u128::from(rate.min(cohort.remaining_service_batches)),
                )?;
            }
            Ok(Some(total))
        }
    }
}

#[cfg(test)]
#[path = "reading_tests.rs"]
mod tests;
