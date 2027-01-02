//! Growth out of surplus (PER-370, ADR463): a business puts its money where it earns most a year.
//!
//! A market policy that names `growth_out_of_surplus` has each business reckon, at the close and before it pays its
//! owners, what one more of its machines would earn a year: what the machine's batches bring at what a unit really sold
//! for in the period, less their wages and inputs and the machine's wear, run as much as those it has, over the money it
//! ties up, which is the machine's price and the wages and inputs of the turns until the goods are paid for. A unit sold
//! for the posted price, or for more where its buyers could pay for more than there was (ADR312), and the inputs are
//! reckoned at what their makers sold them for in the same way. It sets that against the least return its owners ask,
//! which is what the money earns with them:
//!
//! - where a machine earns that and the business is full and sold what it made, it aims at more machines than it holds,
//!   no more a turn than the policy's share; it is full once its plan runs the part of its machines it runs in usual
//!   times;
//! - where a machine earns less, or more stand idle than in usual times, it lets machines that wear out go, no more a turn than the policy's
//!   share, and replaces the rest as before;
//! - where a machine would lose money over a year, it buys none and runs down;
//! - else it replaces what wears out, as before.
//!
//! What it aims at is saved for before the owners are paid (`fund`), so the owners get what no machine would earn
//! enough on. A workplace a public grant carries is not judged by profit. The size each business means to have, in
//! machines, is kept from turn to turn (`MachineSize`), so the shares cap what it wants and not what its makers
//! happen to send. Every number is whole.

use std::collections::{BTreeMap, BTreeSet};

use super::need::SoldFor;
use super::year::{YearOfPlans, TURNS_OF_A_YEAR};
use super::Result;
use super::Room;
use crate::technique::MachineRate;
use crate::{
    CircuitAccounting, EquipmentPosition, GoodId, InstallationDecisionReceipt, MaterialCatalog,
    MaterialCircuitError, MaterialCircuitState, ProcessId, ProductiveEquipment, SiteId, UnitId,
};
use babylon_kernel::currency::Currency;

/// The periods of a year.
pub(super) const PERIODS_PER_YEAR: i128 = 13;
/// One whole in basis points.
const WHOLE: i128 = 10_000;
/// The machines a return is reckoned on, so that one that runs less than a batch a turn is read in whole numbers.
const MANY: u64 = 1_000;
/// The most turns the money of a batch is reckoned to be out: two years.
const LONGEST_TURNOVER: i128 = 2 * PERIODS_PER_YEAR;

/// What a market policy that asks for growth out of surplus names (ADR463).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrowthTerms {
    /// The least a machine must earn a year on the money it ties up, in basis points: what the money earns with the
    /// owners.
    pub least_yearly_return_bps: u32,
    /// The most of its machines a business lets go a turn, in basis points.
    pub most_let_go_bps: u16,
    /// The most machines a business adds a turn past what its plan runs, in basis points of those it holds.
    pub most_added_bps: u16,
    /// The part of its machines a business runs in usual times, in basis points: at that and above it is full, and
    /// what it holds past it stands idle.
    pub usual_use_bps: u16,
}

impl GrowthTerms {
    /// Whether each share is no more than the whole.
    #[must_use]
    pub fn valid(&self) -> bool {
        i128::from(self.most_let_go_bps) <= WHOLE
            && i128::from(self.most_added_bps) <= WHOLE
            && (1..=WHOLE).contains(&i128::from(self.usual_use_bps))
    }

    /// The machines that run `needed` of them at the usual use.
    fn with_spare(&self, needed: u64) -> Result<u64> {
        let units = (u128::from(needed) * 10_000).div_ceil(u128::from(self.usual_use_bps));
        u64::try_from(units).map_err(|_| MaterialCircuitError::Arithmetic)
    }
}

/// The terms of the catalog's market policy, where it asks for growth out of surplus.
pub(crate) fn terms(catalog: &MaterialCatalog) -> Option<GrowthTerms> {
    catalog
        .market_clearing
        .as_ref()
        .and_then(|policy| policy.growth_out_of_surplus)
}

/// What a machine is reckoned from: whole micro units, and batches of a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Machine {
    /// Its price today.
    pub(super) price: i128,
    /// The turns it lasts.
    pub(super) life: i128,
    /// The batches it runs a turn.
    pub(super) batches: i128,
    /// What a batch sells for.
    pub(super) sales: i128,
    /// What a batch costs in wages and inputs.
    pub(super) cost: i128,
    /// The turns the money of a batch is out, in ten-thousandths.
    pub(super) turnover: i128,
}

impl Machine {
    /// What it earns a year on the money it ties up, in basis points, rounded down; `None` where it ties up none.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(super) fn yearly_return_bps(&self) -> Result<Option<i128>> {
        let worked = || -> Option<Option<i128>> {
            let margin = self.sales.checked_sub(self.cost)?;
            // Both sides are held in life-times, so the wear of one turn is the whole price.
            let earned = margin
                .checked_mul(self.batches)?
                .checked_mul(self.life)?
                .checked_sub(self.price)?;
            let circulating = self
                .cost
                .checked_mul(self.batches)?
                .checked_mul(self.turnover)?
                / WHOLE;
            let tied = self
                .price
                .checked_add(circulating)?
                .checked_mul(self.life)?;
            if tied <= 0 {
                return Some(None);
            }
            Some(Some(
                earned
                    .checked_mul(PERIODS_PER_YEAR)?
                    .checked_mul(WHOLE)?
                    .div_euclid(tied),
            ))
        };
        worked().ok_or(MaterialCircuitError::Arithmetic)
    }

    /// The fewest turns of a year in which it must have work to earn at least `least` a year, where it waits `site`
    /// turns for a new site first; `None` where a whole year of work is not enough. It wears in every turn of the year.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    fn turns_to_earn(&self, least: u32, site: u64) -> Result<Option<usize>> {
        for turns in 1..=TURNS_OF_A_YEAR {
            let year = i128::try_from(turns)
                .ok()
                .and_then(|turns| self.batches.checked_mul(turns))
                .zip(self.price.checked_mul(PERIODS_PER_YEAR))
                .map(|(batches, price)| Self {
                    price,
                    batches,
                    ..*self
                })
                .ok_or(MaterialCircuitError::Arithmetic)?;
            let Some(yearly) = year.yearly_return_bps()? else {
                return Ok(None);
            };
            if after_a_site(yearly, self.life, site)? >= i128::from(least) {
                return Ok(Some(turns));
            }
        }
        Ok(None)
    }
}

/// The machines a business means to have of one process (ADR463): what it opened with, and what it has added or let go
/// since.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MachineSize {
    pub process_id: ProcessId,
    pub units: u64,
}

/// A share in basis points of `units`, for one turn: where it is less than a whole machine, that part of the turns
/// has one, each process in its own turns.
fn share_of(units: u64, bps: u16, process: ProcessId, period: u64) -> Result<u64> {
    let bytes = process.as_bytes();
    let own = u128::from(u16::from_be_bytes([bytes[0], bytes[1]]));
    // 6,180 steps through the ten thousand evenly, as the golden section does.
    let turn = (own + u128::from(period) * 6_180) % 10_000;
    let part = u128::from(units)
        .checked_mul(u128::from(bps))
        .and_then(|part| part.checked_add(turn))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    u64::try_from(part / 10_000).map_err(|_| MaterialCircuitError::Arithmetic)
}

/// What a process's aim is steered from.
#[derive(Clone, Copy, Debug)]
pub(super) struct Standing {
    pub(super) process: ProcessId,
    pub(super) period: u64,
    /// The machines it means to have.
    pub(super) size: u64,
    /// The machines it has installed.
    pub(super) installed: u64,
    /// The machines its plan runs.
    pub(super) needed: u64,
    /// Whether it sold what it made: no more is left than it keeps on hand.
    pub(super) sold: bool,
    /// The most machines the work of its last year pays for, where one more of them is a big thing
    /// (D261230-a-machine-is-reckoned-over-a-year). It holds back what is added, and takes nothing away.
    pub(super) pays_for: Option<u64>,
}

/// What a business does with the money one of its processes could take, and why (ADR463).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoneyUse {
    /// It replaces what wears out and pays its owners the rest.
    Keep,
    /// It adds machines: another earns at least what its owners ask, it is full and it sold what it made. The size
    /// stands still in a turn whose share comes to less than a machine, or while it waits for machines ordered before.
    Grow,
    /// It takes a step along its range: machines that save labor earn more than another of those it has.
    SaveLabor,
    /// It lets machines that wear out go: another earns less than its owners ask.
    LetGo,
    /// It lets idle machines go: another would pay, and more stand idle than in usual times.
    LetIdleGo,
}

impl MoneyUse {
    /// The byte a receipt writes for it.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Keep => 0,
            Self::Grow => 1,
            Self::SaveLabor => 2,
            Self::LetGo => 3,
            Self::LetIdleGo => 4,
        }
    }

    /// The use a byte names, if any.
    #[must_use]
    pub const fn of_tag(tag: u8) -> Option<Self> {
        Some(match tag {
            0 => Self::Keep,
            1 => Self::Grow,
            2 => Self::SaveLabor,
            3 => Self::LetGo,
            4 => Self::LetIdleGo,
            _ => return None,
        })
    }
}

/// What a business did with the money one of its processes could take at one close, and what it weighed (ADR463).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoneyUseReceipt {
    /// The period that closed.
    pub period: u64,
    pub process_id: ProcessId,
    pub site_id: SiteId,
    pub chosen: MoneyUse,
    /// What one more of its machines would earn a year on the money it ties up, in basis points.
    pub machine_yearly_bps: i64,
    /// What the next step along its range would earn a year, where it could take one.
    pub step_yearly_bps: Option<i64>,
    /// What the money earns with its owners.
    pub least_yearly_bps: u32,
    /// The machines it meant to have before.
    pub size_before: u64,
    /// The machines it means to have from now on: at a step, machines of the step.
    pub size_after: u64,
}

impl MoneyUseReceipt {
    /// Whether the use is one its own figures allow.
    #[must_use]
    pub fn valid(&self) -> bool {
        let least = i64::from(self.least_yearly_bps);
        let pays = self.machine_yearly_bps >= least;
        match self.chosen {
            MoneyUse::Keep => pays && self.size_after == self.size_before,
            MoneyUse::Grow => pays && self.size_after >= self.size_before,
            MoneyUse::SaveLabor => self.step_yearly_bps.is_some_and(|step| step >= least),
            MoneyUse::LetGo => !pays && self.size_after <= self.size_before,
            MoneyUse::LetIdleGo => pays && self.size_after < self.size_before,
        }
    }
}

/// What a process's aim was reckoned from, for its receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Weighed {
    pub(super) chosen: MoneyUse,
    pub(super) machine: i128,
    pub(super) step: Option<i128>,
    pub(super) least: u32,
    pub(super) size_before: u64,
}

impl Weighed {
    /// The receipt of a process that means to have `size` machines from now on. A return past what a receipt holds is
    /// written as the most it holds.
    pub(super) fn receipt(
        &self,
        period: u64,
        (process_id, site_id): (ProcessId, SiteId),
        size: u64,
    ) -> MoneyUseReceipt {
        let held = |yearly: i128| {
            i64::try_from(yearly).unwrap_or(if yearly < 0 { i64::MIN } else { i64::MAX })
        };
        MoneyUseReceipt {
            period,
            process_id,
            site_id,
            chosen: self.chosen,
            machine_yearly_bps: held(self.machine),
            step_yearly_bps: self.step.map(held),
            least_yearly_bps: self.least,
            size_before: self.size_before,
            size_after: size,
        }
    }
}

/// The machines a process aims at, the most of them it replaces, and the size it means to have from now on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Aim {
    pub(super) target: u64,
    pub(super) replacement: u64,
    pub(super) size: u64,
    /// The cumulative machine factor of the step it takes along its range, where that is the best use of its money.
    pub(super) step: Option<u64>,
    /// What it was reckoned from, where the rule judged it.
    pub(super) weighed: Option<Weighed>,
}

/// The aim of a process whose next machine earns `yearly` a year, in basis points.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn steer(terms: GrowthTerms, yearly: i128, standing: &Standing) -> Result<Aim> {
    let &Standing {
        process,
        period,
        size,
        installed,
        needed,
        sold,
        pays_for,
    } = standing;
    // A machine without work enough in a year is not bought, whatever the plan of this turn runs.
    let most = pays_for.map_or(u64::MAX, |units| units.max(size));
    let pays = yearly >= i128::from(terms.least_yearly_return_bps);
    let spared = terms.with_spare(needed)?;
    let weighed = |chosen| {
        Some(Weighed {
            chosen,
            machine: yearly,
            step: None,
            least: terms.least_yearly_return_bps,
            size_before: size,
        })
    };
    if pays && sold && spared >= installed {
        // What it added before must stand before it adds more, so orders its makers cannot send do not pile up.
        let grown = if installed >= size {
            installed
                .checked_add(share_of(installed, terms.most_added_bps, process, period)?)
                .ok_or(MaterialCircuitError::Arithmetic)?
        } else {
            size
        }
        .min(most);
        return Ok(Aim {
            target: grown.max(needed.min(most)),
            replacement: size,
            size: grown,
            step: None,
            weighed: weighed(MoneyUse::Grow),
        });
    }
    let kept = size.saturating_sub(share_of(size, terms.most_let_go_bps, process, period)?);
    if pays {
        // Only what stands idle goes.
        let left = kept.max(spared.min(size));
        return Ok(Aim {
            target: left.max(needed.min(most)),
            replacement: left,
            size: left,
            step: None,
            weighed: weighed(if left < size {
                MoneyUse::LetIdleGo
            } else {
                MoneyUse::Keep
            }),
        });
    }
    if yearly < 0 {
        // It would lose money: none is bought, and the business runs down with those it has.
        return Ok(Aim {
            target: 0,
            replacement: 0,
            size: installed.min(size),
            step: None,
            weighed: weighed(MoneyUse::LetGo),
        });
    }
    Ok(Aim {
        target: kept,
        replacement: kept,
        size: kept,
        step: None,
        weighed: weighed(MoneyUse::LetGo),
    })
}

/// The size a business means to have of a process from now on.
pub(super) fn record(position: &mut EquipmentPosition, process: ProcessId, units: u64) {
    match position
        .sizes
        .binary_search_by_key(&process, |row| row.process_id)
    {
        Ok(index) => position.sizes[index].units = units,
        Err(index) => position.sizes.insert(
            index,
            MachineSize {
                process_id: process,
                units,
            },
        ),
    }
}

/// The installation decisions of the businesses that mean to have more machines than their plans and their policies
/// ask: each aims at its size.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn install_to_size(
    content: &ProductiveEquipment,
    position: &EquipmentPosition,
    decisions: &mut [InstallationDecisionReceipt],
) -> Result<()> {
    for (policy, decision) in content.installation_policies.iter().zip(decisions) {
        let Ok(index) = position
            .sizes
            .binary_search_by_key(&decision.process_id, |row| row.process_id)
        else {
            continue;
        };
        let held = decision
            .installed_units
            .checked_add(decision.pending_units)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let room = super::choice::room(content, position, policy)?;
        let size = super::site::held_for(room, position.sizes[index].units)?;
        decision.target_units = decision.target_units.max(size);
        decision.requested_units = decision.target_units.saturating_sub(held);
    }
    Ok(())
}

/// Whether the sizes stand on the catalog: none without the rule, each process that buys machines at most once and in
/// order.
///
/// # Errors
/// `EquipmentInvariant` for sizes that do not.
pub(crate) fn validate_sizes(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<()> {
    let sizes = &super::position(state).sizes;
    if sizes.is_empty() {
        return Ok(());
    }
    let buys: BTreeSet<ProcessId> = catalog
        .equipment_content()
        .iter()
        .flat_map(|content| content.investment_policies.iter())
        .map(|policy| policy.process_id)
        .collect();
    if terms(catalog).is_none()
        || sizes
            .windows(2)
            .any(|pair| pair[0].process_id >= pair[1].process_id)
        || sizes.iter().any(|row| !buys.contains(&row.process_id))
    {
        return Err(MaterialCircuitError::EquipmentInvariant);
    }
    Ok(())
}

/// What the rule reads of the closed period beside a process's own machines.
pub(super) struct Prospects {
    pub(super) terms: GrowthTerms,
    /// What a batch of each process costs in wages and inputs.
    costs: BTreeMap<ProcessId, i128>,
    /// The turns the money of each site is out, in ten-thousandths.
    turnover: BTreeMap<SiteId, i128>,
    /// The workplaces a public grant carries.
    granted: BTreeSet<SiteId>,
    /// The turns a new site takes for each process one more machine of which is a big thing.
    big: BTreeMap<ProcessId, u64>,
}

/// What one more machine of a process is reckoned from.
#[derive(Clone, Copy)]
pub(super) struct Next<'a> {
    pub(super) process: ProcessId,
    pub(super) site: SiteId,
    /// The machines it has, at the step they stand at, and the service of one.
    pub(super) rate: &'a MachineRate,
    pub(super) service: u64,
    /// What a batch sells for and what the machine costs, where each has a price.
    pub(super) sales: Option<i128>,
    pub(super) price: Option<i128>,
}

impl Prospects {
    /// Reads them, where the market policy asks for the rule.
    ///
    /// # Errors
    /// What the reading of the plans' costs refuses; `Arithmetic` on overflow.
    pub(super) fn read(
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
        offers: &BTreeMap<(SiteId, GoodId, UnitId), Currency>,
        sold_for: &SoldFor,
    ) -> Result<Option<Self>> {
        let Some(terms) = terms(catalog) else {
            return Ok(None);
        };
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            return Ok(None);
        };
        let prices = super::need::input_prices(catalog, state)?;
        let mut out: BTreeMap<SiteId, i128> = BTreeMap::new();
        let mut add = |site: SiteId, value: i128| -> Result<()> {
            let row = out.entry(site).or_insert(0);
            *row = row
                .checked_add(value)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            Ok(())
        };
        for row in &state.inventory {
            let key = (row.site_id, row.good_id, row.unit_id);
            let price = prices
                .get(&key)
                .copied()
                .or_else(|| offers.get(&key).map(|price| price.micro_units()))
                .unwrap_or(0);
            add(
                row.site_id,
                i128::from(row.quantity)
                    .checked_mul(price)
                    .ok_or(MaterialCircuitError::Arithmetic)?,
            )?;
        }
        for bill in &economy.financial.bills {
            add(bill.creditor, bill.due.micro_units())?;
            add(bill.creditor, bill.overdue.micro_units())?;
        }
        let period = super::need::of_sites(catalog, state)?;
        let turnover = period
            .into_iter()
            .map(|(site, cost)| {
                let held = out.get(&site).copied().unwrap_or(0);
                Ok((site, turns_out(held, cost)?))
            })
            .collect::<Result<_>>()?;
        Ok(Some(Self {
            terms,
            costs: super::need::batch_costs(catalog, state, sold_for)?,
            turnover,
            granted: crate::financial::follow::granted(catalog, state),
            big: catalog
                .equipment_content()
                .iter()
                .flat_map(|content| content.site_turns.iter())
                .map(|row| (row.process_id, u64::from(row.turns)))
                .collect(),
        }))
    }

    /// The turns the money of a site is out, in ten-thousandths.
    pub(super) fn turnover(&self, site: SiteId) -> i128 {
        self.turnover.get(&site).copied().unwrap_or(WHOLE)
    }

    /// Whether one more machine of a process is reckoned over the plans of its last year.
    pub(super) fn over_a_year(&self, process: ProcessId) -> bool {
        self.big.contains_key(&process)
    }

    /// One more machine of a process, with work for all it can do: `None` where the workplace is not judged by profit,
    /// posts no price for its product or has no price for the machine, or where the machine runs nothing.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    fn machine(&self, next: &Next<'_>) -> Result<Option<Machine>> {
        let (Some(sales), Some(price)) = (next.sales, next.price) else {
            return Ok(None);
        };
        if self.granted.contains(&next.site) || price <= 0 {
            return Ok(None);
        }
        let nameplate = i128::from(next.rate.capacity(&[(MANY, u64::MAX)])?);
        if nameplate == 0 {
            return Ok(None);
        }
        Ok(Some(Machine {
            price: price
                .checked_mul(i128::from(MANY))
                .ok_or(MaterialCircuitError::Arithmetic)?,
            life: i128::from(next.service)
                .checked_mul(i128::from(MANY))
                .ok_or(MaterialCircuitError::Arithmetic)?
                / nameplate,
            batches: nameplate,
            sales,
            cost: self.costs.get(&next.process).copied().unwrap_or(0),
            turnover: self.turnover(next.site),
        }))
    }

    /// What one more machine of a process would earn a year, in basis points, where the plan runs `planned` batches of
    /// the `capacity` its machines have: `None` as for `machine`.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(super) fn yearly_return_bps(
        &self,
        next: &Next<'_>,
        (planned, capacity): (u64, u64),
    ) -> Result<Option<i128>> {
        let Some(machine) = self.machine(next)? else {
            return Ok(None);
        };
        let batches = if capacity == 0 {
            machine.batches
        } else {
            machine
                .batches
                .checked_mul(i128::from(planned.min(capacity)))
                .ok_or(MaterialCircuitError::Arithmetic)?
                / i128::from(capacity)
        };
        Machine { batches, ..machine }.yearly_return_bps()
    }

    /// The most machines the work of a process's last year pays for, `units_for` telling the machines a plan runs: each
    /// had work in enough of the turns to earn the least return, and one past the room in enough to earn it over the
    /// turns of its site as well. `None` for a process whose machines are not reckoned so.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(super) fn pays_for(
        &self,
        next: &Next<'_>,
        year: &YearOfPlans,
        room: Option<Room>,
        units_for: impl Fn(u64) -> Result<u64>,
    ) -> Result<Option<u64>> {
        let (Some(&site), Some(machine)) = (self.big.get(&next.process), self.machine(next)?)
        else {
            return Ok(None);
        };
        let worked = |site: u64| -> Result<u64> {
            machine
                .turns_to_earn(self.terms.least_yearly_return_bps, site)?
                .map_or(Ok(0), |turns| units_for(year.planned_in(turns)))
        };
        let here = worked(0)?;
        Ok(Some(match room {
            Some(room) => here.min(room.whole()).max(worked(site)?),
            None => here,
        }))
    }
}

/// What a machine of `life` turns that would earn `yearly` earns a year where it waits `turns` for a new site first:
/// what it earns over its life, over the turns of its life and of its site together, because its money is out for all of
/// them.
///
/// # Errors
/// `Arithmetic` on overflow.
fn after_a_site(yearly: i128, life: i128, turns: u64) -> Result<i128> {
    let whole = life
        .checked_add(i128::from(turns))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    if whole <= 0 {
        return Ok(yearly);
    }
    Ok(yearly
        .checked_mul(life)
        .ok_or(MaterialCircuitError::Arithmetic)?
        .div_euclid(whole))
}

/// The turns the money of a workplace is out, in ten-thousandths: the turn it is spent in and as many more as its
/// stocks and what its buyers owe it hold of a turn's wages and inputs.
fn turns_out(held: i128, cost: i128) -> Result<i128> {
    if cost <= 0 {
        return Ok(WHOLE);
    }
    let more = held
        .max(0)
        .checked_mul(WHOLE)
        .ok_or(MaterialCircuitError::Arithmetic)?
        / cost;
    Ok((WHOLE.saturating_add(more)).min(LONGEST_TURNOVER * WHOLE))
}

#[cfg(test)]
mod tests {
    use super::{share_of, turns_out, Aim, GrowthTerms, Machine, MoneyUse, Standing, Weighed};
    use crate::ProcessId;

    const TERMS: GrowthTerms = GrowthTerms {
        least_yearly_return_bps: 500,
        most_let_go_bps: 25,
        most_added_bps: 100,
        usual_use_bps: 8_000,
    };

    fn machine() -> Machine {
        Machine {
            price: 1_300,
            life: 130,
            batches: 10,
            sales: 14,
            cost: 12,
            turnover: 20_000,
        }
    }

    fn standing(size: u64, installed: u64, needed: u64, sold: bool) -> Standing {
        Standing {
            process: ProcessId::from_bytes([0; 32]),
            period: 0,
            size,
            installed,
            needed,
            sold,
            pays_for: None,
        }
    }

    fn aim(target: u64, replacement: u64, size: u64) -> Aim {
        Aim {
            target,
            replacement,
            size,
            step: None,
            weighed: None,
        }
    }

    /// What the rule steers to, and the use it names.
    fn steer(yearly: i128, standing: &Standing) -> (Aim, MoneyUse) {
        let steered = super::steer(TERMS, yearly, standing).expect("whole");
        let weighed = steered.weighed.expect("the rule judged it");
        assert_eq!(
            weighed,
            Weighed {
                chosen: weighed.chosen,
                machine: yearly,
                step: None,
                least: TERMS.least_yearly_return_bps,
                size_before: standing.size,
            }
        );
        let plain = Aim {
            weighed: None,
            ..steered
        };
        (plain, weighed.chosen)
    }

    #[test]
    fn a_machine_earns_its_margin_less_its_wear_on_all_the_money_it_ties_up() {
        // 20 a turn less 10 of wear is 130 a year, on 1,300 of machine and 240 of wages and inputs.
        assert_eq!(machine().yearly_return_bps(), Ok(Some(844)));
        // Turning the 240 over twice as fast frees 120 of it.
        let faster = Machine {
            turnover: 10_000,
            ..machine()
        };
        assert_eq!(faster.yearly_return_bps(), Ok(Some(915)));
    }

    #[test]
    fn a_machine_that_does_not_cover_its_wear_loses() {
        let dear = Machine {
            cost: 14,
            ..machine()
        };
        assert!(dear.yearly_return_bps().expect("whole").expect("tied") < 0);
    }

    #[test]
    fn the_money_is_out_a_turn_and_what_the_stocks_hold() {
        assert_eq!(turns_out(50, 100), Ok(15_000));
        assert_eq!(turns_out(0, 100), Ok(10_000));
        assert_eq!(turns_out(50, 0), Ok(10_000));
        assert_eq!(turns_out(1_000_000, 1), Ok(260_000));
    }

    #[test]
    fn a_business_that_sold_out_adds_its_share_where_a_machine_pays() {
        for needed in [800, 1_000] {
            let full = standing(1_000, 1_000, needed, true);
            assert_eq!(
                steer(500, &full),
                (aim(1_010, 1_000, 1_010), MoneyUse::Grow)
            );
        }
        // Not before the machines it added stand.
        let waiting = standing(1_010, 1_000, 1_000, true);
        assert_eq!(
            steer(500, &waiting),
            (aim(1_010, 1_010, 1_010), MoneyUse::Grow)
        );
    }

    #[test]
    fn a_business_whose_machines_do_not_pay_lets_a_share_go_and_no_more() {
        for sold in [false, true] {
            let full = standing(10_000, 9_000, 9_000, sold);
            // The size falls by the share, whatever wore out or did not come.
            assert_eq!(
                steer(499, &full),
                (aim(9_975, 9_975, 9_975), MoneyUse::LetGo)
            );
        }
    }

    #[test]
    fn a_business_whose_next_machine_would_lose_money_buys_none_and_runs_down() {
        for sold in [false, true] {
            let losing = standing(10_000, 9_900, 9_900, sold);
            assert_eq!(steer(-1, &losing), (aim(0, 0, 9_900), MoneyUse::LetGo));
            // One that covers its wear and no more still replaces all but its share.
            assert_eq!(
                steer(0, &losing),
                (aim(9_975, 9_975, 9_975), MoneyUse::LetGo)
            );
        }
        // Machines ordered before that came past its size do not raise it.
        let more = standing(9_000, 9_100, 9_000, true);
        assert_eq!(steer(-1, &more), (aim(0, 0, 9_000), MoneyUse::LetGo));
    }

    #[test]
    fn idle_machines_go_where_a_machine_pays_and_the_ones_a_plan_runs_stay() {
        let idle = standing(10_000, 10_000, 6_000, false);
        assert_eq!(
            steer(900, &idle),
            (aim(9_975, 9_975, 9_975), MoneyUse::LetIdleGo)
        );
        let nearly_all = standing(10_000, 10_000, 7_992, false);
        assert_eq!(
            steer(900, &nearly_all),
            (aim(9_990, 9_990, 9_990), MoneyUse::LetIdleGo)
        );
        // A plan past the size asks for its machines as before, and the size stays.
        let more = standing(10_000, 10_000, 10_500, false);
        assert_eq!(
            steer(900, &more),
            (aim(10_500, 10_000, 10_000), MoneyUse::Keep)
        );
    }

    #[test]
    fn a_share_under_one_machine_falls_to_that_part_of_the_turns() {
        // 40 machines at a quarter of a per cent is a tenth of a machine a turn.
        let gone: u64 = (0..1_000)
            .map(|period| share_of(40, 25, ProcessId::from_bytes([7; 32]), period).expect("whole"))
            .sum();
        assert!((99..=101).contains(&gone), "{gone}");
    }
}
