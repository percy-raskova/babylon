//! Cash-limited ordinary purchases; replacement and expansion are decision evidence.
use super::growth::{Aim, MoneyUse, MoneyUseReceipt, Next, Prospects, Standing, Weighed};
use super::makers::Makers;
use super::mechanize::{Candidate, Step};
use super::need::SoldFor;
use super::InvestmentPolicy;
use super::InvestmentReceipt;
use super::MaterialCircuitError;
use super::MaterialCircuitState;
use super::ProcessId;
use super::ProductiveEquipment;
use super::Result;
use super::Room;
use super::YearOfPlans;
use crate::financial::credit::Owing;
use crate::inventory::InventoryLedger;
use crate::portfolio::CompanyInvestment;
use crate::technique::MachineRate;
use crate::transition::SupplierKey;
use crate::valuation::CostClose;
use crate::{
    AccountId, CircuitAccounting, EquipmentPosition, MaterialCatalog, MonetaryBook,
    MoneyTransferReceipt, OrderAccessMode, OrderId, OrderRow, OutboundOrderId, ProcessOutput,
    ProductionDemandPolicy, PurchaseEscrow,
};
use babylon_kernel::currency::Currency;

use super::InstalledEquipmentCohort;
use crate::GoodId;
use crate::SiteId;
use crate::UnitId;
use babylon_kernel::content_digest;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
/// Stable ordinary equipment-purchase principal for one process and period.
#[must_use]
pub fn equipment_purchase_order_id(period: u64, process: ProcessId) -> OrderId {
    let mut b = b"babylon.equipment-purchase.v1\0".to_vec();
    b.extend_from_slice(&period.to_be_bytes());
    b.extend_from_slice(&process.as_bytes());
    OrderId::from_bytes(content_digest::sha256_of(&b))
}
fn sum(mut rows: impl Iterator<Item = u64>) -> Result<u64> {
    rows.try_fold(0_u64, |n, v| {
        n.checked_add(v).ok_or(MaterialCircuitError::Arithmetic)
    })
}
fn add<K: Ord>(map: &mut BTreeMap<K, u64>, key: K, value: u64) -> Result<()> {
    let n = map.entry(key).or_default();
    *n = n
        .checked_add(value)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}
/// The machines a plan aims to hold: the least that run it at `rate` (at step 0, `ceil(planned / batches_per_unit)`),
/// or the replacement target where that is more; capped at the policy's most machines unless `without_ceiling`. A
/// reach past the plan is added to it.
fn aim(
    without_ceiling: bool,
    planned: u64,
    rate: &MachineRate,
    p: &InvestmentPolicy,
) -> Result<u64> {
    let wanted = rate.units_for(planned)?.max(p.replacement_target_units);
    Ok(if without_ceiling {
        wanted
    } else {
        wanted.min(p.maximum_installed_units)
    })
}
/// Whether a process may aim past its plan (PER-379, accumulation): its plan is some batches and no fewer than
/// its installed equipment runs, and its output on hand above its accepted orders is within its buffer.
fn at_its_bound_and_sold(planned: u64, capacity: u64, unsold: u64, buffer: u64) -> bool {
    super::surplus::at_bound(planned, capacity) && unsold <= buffer
}
/// The machines a process has installed with service left.
fn standing_units(position: &EquipmentPosition, process: ProcessId) -> Result<u64> {
    sum(
        position.cohorts[super::cohorts_for(&position.cohorts, process)]
            .iter()
            .filter(|cohort| cohort.remaining_service_batches > 0)
            .map(|cohort| cohort.units),
    )
}
/// The room of the process an investment policy is of, where it builds sites.
fn room(
    catalog: &MaterialCatalog,
    position: &EquipmentPosition,
    p: &InvestmentPolicy,
) -> Result<Option<Room>> {
    let Some(content) = catalog.equipment_content() else {
        return Ok(None);
    };
    Room::of(content, position, p.process_id, p.replacement_target_units)
}
/// The whole machines a surplus pays for at a price; none at no price or no surplus.
fn machines_paid_for(surplus: i128, price: Currency) -> Result<u64> {
    if surplus <= 0 || price.micro_units() <= 0 {
        return Ok(0);
    }
    u64::try_from(surplus / price.micro_units()).map_err(|_| MaterialCircuitError::Arithmetic)
}
/// What one process's reach past its plan is read from.
struct Reach {
    site: SiteId,
    planned: u64,
    capacity: u64,
    output: (SiteId, GoodId, UnitId),
    buffer: u64,
    price: Option<Currency>,
    /// The plans of its last year, where one more of its machines is reckoned over them.
    year: Option<YearOfPlans>,
}
struct Evidence {
    period: u64,
    stock: InventoryLedger,
    observed_stock: InventoryLedger,
    inbound: InventoryLedger,
    accepted: InventoryLedger,
    pending: BTreeMap<ProcessId, u64>,
    outputs: BTreeMap<ProcessId, ProcessOutput>,
    plans: BTreeMap<ProcessId, ProductionDemandPolicy>,
    offers: BTreeMap<(SiteId, GoodId, UnitId), Currency>,
    /// What a unit of each product really sold for in the period.
    sold_for: SoldFor,
    earnings: BTreeMap<SiteId, i128>,
    /// Each site's need of a period, where the policy buys equipment from free cash (PER-379); else empty.
    need: BTreeMap<SiteId, i128>,
    /// What each site owes on bills, which is no money to buy machines with (ADR398).
    owing: Owing,
    /// The makers a buyer may choose, where any maker with stock may fill an order (PER-379); else none, and
    /// the order goes to the maker of the policy.
    makers: Option<Makers>,
    /// The processes whose last order its maker did not send whole: they ask again.
    unsent: BTreeSet<ProcessId>,
    /// Whether the policy's most machines is not read (PER-379): the plan and the replacement target set the aim.
    without_ceiling: bool,
    /// Whether a process at its equipment's bound that sold what it made aims past its plan (PER-379).
    from_surplus: bool,
    /// Each site's net income of the closed period not yet aimed at machines, where `from_surplus`.
    surplus: BTreeMap<SiteId, i128>,
    /// Whether the expansion is paid from the fund set aside before the owners were paid (PER-370).
    from_fund: bool,
    /// Where the market policy orders machines ahead (PER-370), the periods within which a machine that ages out
    /// counts as not held (ADR371).
    ahead: Option<u64>,
    /// Where the market policy lets a business mechanize (PER-388), each site's wage of an hour of each labour.
    wages: Option<BTreeMap<(SiteId, UnitId), i128>>,
    /// What growth out of surplus reads, where the market policy asks for it (ADR463).
    prospects: Option<Prospects>,
    /// What each business did with its money, in the order the purchase decisions read them (ADR463).
    uses: Vec<MoneyUseReceipt>,
}
impl Evidence {
    /// The price a machine is reckoned at before a maker is chosen: the one posted by the first maker the buyer
    /// turns to, or its dealt maker's where the order goes to that one.
    fn reckoning_price(
        &self,
        p: &InvestmentPolicy,
        want: (SiteId, GoodId, UnitId),
    ) -> Option<Currency> {
        match &self.makers {
            Some(makers) => makers.first_price(want),
            None => self
                .offers
                .get(&(p.supplier_site_id, want.1, want.2))
                .copied(),
        }
    }
    /// What a process's plan, its machines and its product say of how far it may reach.
    fn reach(
        &self,
        position: &EquipmentPosition,
        p: &InvestmentPolicy,
        (site, d): (SiteId, &super::EquipmentDefinition),
        rate: &MachineRate,
    ) -> Result<Reach> {
        let plan = self.plans.get(&p.process_id);
        let output = self
            .outputs
            .get(&p.process_id)
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        let planned = plan.map_or(0, |r| r.planned_batches);
        Ok(Reach {
            site,
            planned,
            capacity: super::surplus::runs(&position.cohorts, p.process_id, rate)?,
            output: (site, output.good_id, output.unit_id),
            buffer: plan.map_or(0, |r| r.output_buffer),
            price: self.reckoning_price(p, (site, d.equipment_good_id, d.equipment_unit_id)),
            year: self
                .prospects
                .as_ref()
                .filter(|prospects| prospects.over_a_year(p.process_id))
                .map(|_| YearOfPlans::after(&position.years, p.process_id, planned)),
        })
    }
    /// The machines a process aims at beyond its plan's: as many as its site's net income of the period pays
    /// for at `price`, after the site's processes before it, where the process stands at its bound and sold
    /// what it made; else none.
    fn rise(&mut self, costs: &CostClose, reach: &Reach) -> Result<u64> {
        let Some(price) = reach.price else {
            return Ok(0);
        };
        if !self.from_surplus || !self.sold_at_bound(reach) {
            return Ok(0);
        }
        let left = self.surplus_left(costs, reach.site)?;
        let units = machines_paid_for(*left, price)?;
        *left -= i128::from(units)
            .checked_mul(price.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok(units)
    }
    /// Whether a process stands at its equipment's bound and its output on hand above its accepted orders is
    /// within its buffer.
    fn sold_at_bound(&self, reach: &Reach) -> bool {
        at_its_bound_and_sold(
            reach.planned,
            reach.capacity,
            self.unsold(reach),
            reach.buffer,
        )
    }
    /// A process's output on hand above its accepted orders.
    fn unsold(&self, reach: &Reach) -> u64 {
        self.observed_stock
            .get(&reach.output)
            .copied()
            .unwrap_or(0)
            .saturating_sub(self.accepted.get(&reach.output).copied().unwrap_or(0))
    }
    /// A site's net income of the closed period not yet spent on machines: what a step (PER-388) and then the
    /// reach past the plan (PER-379) draw on.
    fn surplus_left(&mut self, costs: &CostClose, site: SiteId) -> Result<&mut i128> {
        Ok(match self.surplus.entry(site) {
            std::collections::btree_map::Entry::Occupied(row) => row.into_mut(),
            std::collections::btree_map::Entry::Vacant(row) => {
                row.insert(costs.period_surplus(site)?.micro_units())
            }
        })
    }
    /// Considers a step along a process's range where the market policy lets a business mechanize (PER-388):
    /// where it pays and the site's surplus left covers its machines, the surplus pays them and the step is
    /// recorded pending in `position`. Where the policy also asks for growth out of surplus (ADR463), `aim` weighs the
    /// step against the business's other uses of its money instead.
    fn mechanize(
        &mut self,
        (catalog, costs): (&MaterialCatalog, &CostClose),
        position: &mut EquipmentPosition,
        (process, definition): (ProcessId, &super::EquipmentDefinition),
        reach: &Reach,
    ) -> Result<()> {
        if self.prospects.is_some() {
            return Ok(());
        }
        if let Some(step) = self.step(catalog, position, (process, definition), reach, 0)? {
            let left = self.surplus_left(costs, reach.site)?;
            if step.cost <= *left {
                *left -= step.cost;
                super::mechanize::record(position, process, step.factor_ppb);
            }
        }
        Ok(())
    }
    /// The step a process may take along its range, where the market policy lets a business mechanize and it pays; the
    /// money of its batches is out `turnover` turns, in ten-thousandths.
    fn step(
        &self,
        catalog: &MaterialCatalog,
        position: &EquipmentPosition,
        (process, definition): (ProcessId, &super::EquipmentDefinition),
        reach: &Reach,
        turnover: i128,
    ) -> Result<Option<Step>> {
        let Some(wages) = &self.wages else {
            return Ok(None);
        };
        let candidate = Candidate {
            process,
            definition,
            planned: reach.planned,
            installed: standing_units(position, process)?,
            wage: catalog
                .labor_coefficients
                .binary_search_by_key(&process, |row| row.process_id)
                .ok()
                .and_then(|index| {
                    wages
                        .get(&(reach.site, catalog.labor_coefficients[index].unit_id))
                        .copied()
                }),
            price: reach.price,
            turnover,
        };
        super::mechanize::step_of(catalog, position, &candidate)
    }
    /// A site's cash above what it owes on bills, its equipment policy's floor and its need of a period: what it may
    /// buy machines with.
    fn free_cash(&self, book: &MonetaryBook, site: SiteId, p: &InvestmentPolicy) -> Result<i128> {
        let cash = book.cash(AccountId::Site(site))?.micro_units();
        Ok(self
            .owing
            .after_bills(site, cash)
            .saturating_sub(p.cash_floor.micro_units())
            .saturating_sub(self.need.get(&site).copied().unwrap_or(0))
            .max(0))
    }
    /// The machines a process aims to hold: those its plan needs, or its replacement target where that is more,
    /// and no more than the policy's most machines unless the market policy sets that ceiling aside.
    fn target(&self, planned: u64, rate: &MachineRate, p: &InvestmentPolicy) -> Result<u64> {
        aim(self.without_ceiling, planned, rate, p)
    }
    /// The machines a process aims to hold and the most of them it replaces: `target`'s, and where the market policy
    /// asks for growth out of surplus (ADR463), what the best use of its money of a year makes of them: more of the same
    /// machines, a step of machines that save labour, or fewer.
    fn aim(
        &self,
        catalog: &MaterialCatalog,
        (position, definition): (&EquipmentPosition, &super::EquipmentDefinition),
        p: &InvestmentPolicy,
        reach: &Reach,
        book: &MonetaryBook,
    ) -> Result<Aim> {
        let aim = crate::technique::aim(catalog, position, p.process_id, definition)?;
        let rate = crate::technique::rate(catalog, position, p.process_id, definition)?;
        let usual = Aim {
            target: self.target(reach.planned, &aim, p)?,
            replacement: p.replacement_target_units,
            size: p.replacement_target_units,
            step: None,
            weighed: None,
        };
        let Some(prospects) = &self.prospects else {
            return Ok(usual);
        };
        let sales = match (
            self.offers.get(&reach.output),
            self.outputs.get(&p.process_id),
        ) {
            (Some(price), Some(output)) => Some(
                super::need::real_price(&self.sold_for, &reach.output, price.micro_units())
                    .checked_mul(i128::from(output.quantity_per_batch))
                    .ok_or(MaterialCircuitError::Arithmetic)?,
            ),
            _ => None,
        };
        let next = Next {
            process: p.process_id,
            site: reach.site,
            rate: &rate,
            service: definition.service_batches_per_unit,
            sales,
            price: reach.price.map(Currency::micro_units),
        };
        let run = (reach.planned, reach.capacity);
        let Some(yearly) = prospects.yearly_return_bps(&next, run)? else {
            return Ok(usual);
        };
        let room = room(catalog, position, p)?;
        let pays_for = match &reach.year {
            Some(year) => prospects.pays_for(&next, year, room, |plan| aim.units_for(plan))?,
            None => None,
        };
        let standing = Standing {
            process: p.process_id,
            period: self.period,
            size: position
                .sizes
                .binary_search_by_key(&p.process_id, |row| row.process_id)
                .map_or(p.replacement_target_units, |index| {
                    position.sizes[index].units
                }),
            // What waits on a site was added before: it counts, or a business could add but once a site.
            installed: standing_units(position, p.process_id)?
                .checked_add(room.map_or(0, |room| room.building))
                .ok_or(MaterialCircuitError::Arithmetic)?,
            needed: aim.units_for(reach.planned)?,
            sold: self.unsold(reach) <= reach.buffer,
            pays_for,
        };
        let steered = super::growth::steer(prospects.terms, yearly, &standing)?;
        let process = (p.process_id, definition);
        let turnover = prospects.turnover(reach.site);
        let Some(step) = self.step(catalog, position, process, reach, turnover)? else {
            return Ok(steered);
        };
        let rival = if steered.size > standing.size {
            yearly
        } else {
            i128::from(prospects.terms.least_yearly_return_bps)
        };
        let weighed = |chosen| {
            steered.weighed.map(|weighed| Weighed {
                chosen,
                step: Some(step.yearly_bps),
                ..weighed
            })
        };
        if step.yearly_bps < rival || step.cost > self.free_cash(book, reach.site, p)? {
            let chosen = steered
                .weighed
                .map_or(MoneyUse::Keep, |weighed| weighed.chosen);
            return Ok(Aim {
                weighed: weighed(chosen),
                ..steered
            });
        }
        // The step's machines run what those it means to have run now.
        let then = MachineRate::new(definition, step.factor_ppb)?;
        let size = then.units_for(rate.capacity(&[(standing.size, u64::MAX)])?)?;
        Ok(Aim {
            target: size.max(then.units_for(reach.planned)?),
            replacement: standing.size,
            size,
            step: Some(step.factor_ppb),
            weighed: weighed(MoneyUse::SaveLabor),
        })
    }
    fn new(
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
        content: &ProductiveEquipment,
        position: &EquipmentPosition,
        withdrawn: &BTreeSet<OrderId>,
        (shut, sold_for): (&BTreeSet<SupplierKey>, &SoldFor),
    ) -> Result<Self> {
        let stock: InventoryLedger = state
            .inventory
            .iter()
            .map(|r| ((r.site_id, r.good_id, r.unit_id), r.quantity))
            .collect();
        let CircuitAccounting::Monetary(m) = &state.accounting else {
            return Err(MaterialCircuitError::EquipmentInvariant);
        };
        let mut result = Self {
            period: state.period,
            observed_stock: stock.clone(),
            stock,
            inbound: BTreeMap::new(),
            accepted: crate::clearing::sale_commitments(state)?,
            pending: BTreeMap::new(),
            outputs: catalog
                .process_outputs
                .iter()
                .map(|r| (r.process_id, r.clone()))
                .collect(),
            plans: m
                .recurring
                .iter()
                .flat_map(|r| r.production.iter())
                .map(|r| (r.process_id, r.clone()))
                .collect(),
            offers: m
                .recurring
                .iter()
                .flat_map(|r| r.offers.iter())
                .map(|r| ((r.site_id, r.good_id, r.unit_id), r.unit_price))
                .collect(),
            sold_for: sold_for.clone(),
            earnings: BTreeMap::new(),
            need: if super::need::asked_for(catalog) {
                super::need::kept_back(catalog, state)?
            } else {
                BTreeMap::new()
            },
            owing: Owing::of(&m.financial.bills)?,
            makers: None,
            unsent: BTreeSet::new(),
            without_ceiling: catalog
                .market_clearing
                .as_ref()
                .is_some_and(|policy| policy.equipment_without_opening_ceiling),
            from_surplus: super::surplus::asked_for(catalog),
            surplus: BTreeMap::new(),
            from_fund: super::fund::asked_for(catalog),
            ahead: super::ahead::asked_for(catalog).then_some(super::ahead::AHEAD_PERIODS),
            wages: if super::mechanize::asked_for(catalog) {
                Some(crate::recurring::spare_money::wages(m, state.period)?)
            } else {
                None
            },
            prospects: None,
            uses: Vec::new(),
        };
        result.prospects = Prospects::read(catalog, state, &result.offers, sold_for)?;
        if super::makers::asked_for(catalog) {
            result.makers = Some(Makers::read(catalog, state, content, &result.offers, shut)?);
        }
        for pending in &position.pending {
            add(&mut result.pending, pending.process_id, pending.units)?;
        }
        for o in &state.orders {
            // An order whose unsent units are about to be withdrawn counts for what was sent of it.
            let standing = if withdrawn.contains(&o.order_id) {
                o.shipped
            } else {
                o.ordered
            };
            let pending = standing
                .checked_sub(o.delivered)
                .and_then(|n| n.checked_sub(o.lost))
                .ok_or(MaterialCircuitError::EquipmentInvariant)?;
            add(
                &mut result.inbound,
                (o.buyer_site_id, o.good_id, o.unit_id),
                pending,
            )?;
        }
        let mut pledges = result.accepted.clone();
        super::choice::protect_sales(&mut result.stock, &mut pledges);
        super::choice::protect_sales(&mut result.inbound, &mut pledges);
        Ok(result)
    }
    /// What a process holds towards `target`, its cohorts running at `rate`, the step it stands at.
    fn position(
        &mut self,
        content: &ProductiveEquipment,
        (installed_units, rate): (&[InstalledEquipmentCohort], &MachineRate),
        p: &InvestmentPolicy,
        target: u64,
    ) -> Result<Position> {
        let (b, d) = content.definition(p.process_id)?;
        let key = (b.site_id, d.equipment_good_id, d.equipment_unit_id);
        let mine = &installed_units[super::cohorts_for(installed_units, p.process_id)];
        let installed = sum(mine.iter().map(|c| c.units))?;
        // Ordered ahead (PER-370): the machines that age out within the next periods are not held (ADR371).
        let ending = if let Some(periods) = self.ahead {
            super::ahead::ending_within(mine, self.period, periods, rate)?
        } else {
            0
        };
        let pending = self.pending.get(&p.process_id).copied().unwrap_or(0);
        let used = installed
            .saturating_sub(ending)
            .checked_add(pending)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let need = target.saturating_sub(used);
        let stock = self.stock.entry(key).or_default();
        let on_hand = (*stock).min(need);
        *stock -= on_hand;
        let inbound = self.inbound.entry(key).or_default();
        let incoming = (*inbound).min(need - on_hand);
        *inbound -= incoming;
        let total = used
            .checked_add(on_hand)
            .and_then(|n| n.checked_add(incoming))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok(Position {
            installed,
            pending,
            on_hand,
            incoming,
            total,
        })
    }
}
/// The units asked to replace and then to expand, of a target and what is held towards it. One period's
/// order is of no more than the policy's units a period, unless the opening's ceilings are set aside.
fn asked(
    without_ceiling: bool,
    p: &InvestmentPolicy,
    (target, replaced): (u64, u64),
    held: u64,
) -> Result<(u64, u64)> {
    let most = if without_ceiling {
        u64::MAX
    } else {
        p.maximum_purchase_per_period
    };
    let replacement = replaced.saturating_sub(held).min(most);
    let expansion = target
        .saturating_sub(
            held.checked_add(replacement)
                .ok_or(MaterialCircuitError::Arithmetic)?,
        )
        .min(most - replacement);
    Ok((replacement, expansion))
}
/// What a site's expansion may spend and the part of it one process may: its earnings after its owners were
/// paid and the policy's fraction of them, or, where the market policy asks for the fund (PER-370), whole, the
/// fund the site set aside before its owners were paid or its retained earnings after they were paid where
/// those are more: what earlier closes kept and no loss has taken since.
fn earnings(
    from_fund: bool,
    p: &InvestmentPolicy,
    costs: &CostClose,
    site: SiteId,
) -> Result<(i128, i128)> {
    if from_fund {
        let saved = costs
            .fund(AccountId::Site(site))
            .max(costs.investment_earnings(site)?)
            .micro_units();
        return Ok((saved, saved));
    }
    let eligible = costs.investment_earnings(site)?.micro_units();
    // Bounded bps and positive eligible make each term and their sum <= eligible.
    let fraction = eligible / 10000 * i128::from(p.expansion_earnings_fraction_bps)
        + (eligible % 10000) * i128::from(p.expansion_earnings_fraction_bps) / 10000;
    Ok((eligible, fraction))
}
/// What a workplace's plans ask of machines, at the price each is reckoned at.
pub(crate) struct PlanNeed {
    /// The price of the machines asked beyond those held, on order and replaced.
    pub expansion: i128,
    /// The price of every machine the plans run and the workplace does not hold (ADR382), those that wore out or
    /// are about to with those it wants more.
    pub lacked: i128,
    /// The price of the machines the workplace lets go at this close and will not replace (ADR463).
    pub let_go: i128,
    /// The price of the machines that wear out in a year where the workplace runs all it has (ADR463).
    pub year: i128,
    /// The most of its equipment policies' cash floors.
    pub floor: Currency,
}
/// The machines a plan runs and its process does not hold, no more than it asks to replace and to expand by. A
/// machine the process would replace though its plan leaves it idle is not among them. A plan that runs every
/// machine installed is cut to them, and shrinks with them as they wear out: such a process (`bound`) lacks all
/// that it asks.
fn lacked_by_plan((runs, bound): (u64, bool), held: u64, replacement: u64, expansion: u64) -> u64 {
    let asked = replacement.saturating_add(expansion);
    if bound {
        asked
    } else {
        runs.saturating_sub(held).min(asked)
    }
}
/// What each site's standing plans ask of machines beyond those it holds, has on order and replaces, at the
/// price the decision reckons a machine at, and the highest cash floor of its equipment policies (PER-370).
/// It is read as the equipment decision of this close will read it: the units of last close's orders that
/// their makers did not send are not on order where any maker may fill an order, for the decision withdraws
/// them first.
///
/// # Errors
/// `EquipmentInvariant` for a process without a definition; `Arithmetic` on overflow.
pub(crate) fn plan_needs(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    sold_for: &SoldFor,
) -> Result<BTreeMap<SiteId, PlanNeed>> {
    let mut needs = BTreeMap::new();
    let (Some(content), CircuitAccounting::Monetary(economy)) =
        (catalog.equipment_content(), &state.accounting)
    else {
        return Ok(needs);
    };
    let withdrawn: BTreeSet<OrderId> = match state.period.checked_sub(1) {
        Some(last) if super::makers::asked_for(catalog) => content
            .investment_policies
            .iter()
            .map(|p| equipment_purchase_order_id(last, p.process_id))
            .collect(),
        _ => BTreeSet::new(),
    };
    let position = super::position(state);
    let mut evidence = Evidence::new(
        catalog,
        state,
        content,
        position,
        &withdrawn,
        (&BTreeSet::new(), sold_for),
    )?;
    for p in &content.investment_policies {
        let (b, d) = content.definition(p.process_id)?;
        let aim = crate::technique::aim(catalog, position, p.process_id, d)?;
        let rate = crate::technique::rate(catalog, position, p.process_id, d)?;
        let reach = evidence.reach(position, p, (b.site_id, d), &rate)?;
        let planned = reach.planned;
        let Aim {
            target,
            replacement: replaced,
            size,
            weighed,
            ..
        } = evidence.aim(catalog, (position, d), p, &reach, &economy.book)?;
        let room = room(catalog, position, p)?;
        let held_for = |units: u64| super::site::held_for(room, units);
        let target = held_for(target)?;
        let held = evidence.position(content, (&position.cohorts, &rate), p, target)?;
        let (replacement, expansion) = asked(
            evidence.without_ceiling,
            p,
            (target, held_for(replaced)?),
            held.total,
        )?;
        let bound = super::surplus::at_bound(planned, reach.capacity);
        let runs = held_for(aim.units_for(planned)?)?;
        // What it adds past what it replaces is saved for as well, whatever its plan runs (ADR463).
        let added = size.saturating_sub(replaced).min(expansion);
        let lacked = lacked_by_plan((runs, bound), held.total, replacement, expansion).max(added);
        let price = reach.price.map_or(0, |price| price.micro_units().max(0));
        let cost = |units: u64| {
            i128::from(units)
                .checked_mul(price)
                .ok_or(MaterialCircuitError::Arithmetic)
        };
        let row = needs.entry(b.site_id).or_insert(PlanNeed {
            expansion: 0,
            lacked: 0,
            let_go: 0,
            year: 0,
            floor: p.cash_floor,
        });
        row.expansion = row
            .expansion
            .checked_add(cost(expansion)?)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        row.lacked = row
            .lacked
            .checked_add(cost(lacked)?)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let let_go = weighed.map_or(0, |weighed| weighed.size_before.saturating_sub(size));
        row.let_go = row
            .let_go
            .checked_add(cost(let_go)?)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        // Batches in a year over the batches a machine lasts, each machine at its price.
        let year = cost(reach.capacity)?
            .checked_mul(super::growth::PERIODS_PER_YEAR)
            .ok_or(MaterialCircuitError::Arithmetic)?
            / i128::from(d.service_batches_per_unit).max(1);
        row.year = row
            .year
            .checked_add(year)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        row.floor = row.floor.max(p.cash_floor);
    }
    Ok(needs)
}
struct Position {
    installed: u64,
    pending: u64,
    on_hand: u64,
    incoming: u64,
    total: u64,
}
fn decision(
    (catalog, content): (&MaterialCatalog, &ProductiveEquipment),
    position: &mut EquipmentPosition,
    p: &InvestmentPolicy,
    evidence: &mut Evidence,
    book: &MonetaryBook,
    costs: &CostClose,
    portfolios: &CompanyInvestment,
) -> Result<InvestmentReceipt> {
    let (b, d) = content.definition(p.process_id)?;
    let machine = (d.equipment_good_id, d.equipment_unit_id);
    let rate = crate::technique::rate(catalog, position, p.process_id, d)?;
    let reach = evidence.reach(position, p, (b.site_id, d), &rate)?;
    let (planned, buffer, key) = (reach.planned, reach.buffer, reach.output);
    // A step along the process's range is paid from the surplus first (PER-388); the target then aims at its
    // machines.
    evidence.mechanize((catalog, costs), position, (p.process_id, d), &reach)?;
    let Aim {
        target,
        replacement: replaced,
        size,
        step,
        weighed,
    } = evidence.aim(catalog, (position, d), p, &reach, book)?;
    let used = weighed.map(|w| w.receipt(evidence.period, (p.process_id, b.site_id), size));
    evidence.uses.extend(used);
    if let Some(factor) = step {
        super::mechanize::record(position, p.process_id, factor);
    }
    if evidence.prospects.is_some() {
        super::growth::record(position, p.process_id, size);
    }
    if let Some(year) = reach.year {
        year.keep(&mut position.years);
    }
    let target = target
        .checked_add(evidence.rise(costs, &reach)?)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let room = room(catalog, position, p)?;
    let target = super::site::held_for(room, target)?;
    let replaced = super::site::held_for(room, replaced)?;
    let position = evidence.position(content, (&position.cohorts, &rate), p, target)?;
    let (replacement, requested) = asked(
        evidence.without_ceiling,
        p,
        (target, replaced),
        position.total,
    )?;
    let cash = evidence.free_cash(book, b.site_id, p)?;
    let (eligible, fraction) = if evidence.prospects.is_some() {
        // Idle money is there to grow with, whatever it was earned as (ADR463).
        (cash, cash)
    } else {
        earnings(evidence.from_fund, p, costs, b.site_id)?
    };
    let available = *evidence.earnings.entry(b.site_id).or_insert(eligible);
    let budget = available.min(fraction);
    // The units of a price: what the budget expands by, and what the cash admits of what is wanted.
    let reckon = |price: Currency| -> Result<(u64, (u64, u64))> {
        let expansion = u64::try_from((budget / price.micro_units()).min(i128::from(requested)))
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        let desired = portfolios.desired(b.site_id, p.process_id, replacement, expansion, price)?;
        let admitted = u64::try_from((cash / price.micro_units()).min(i128::from(desired)))
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        Ok((admitted, (expansion, admitted)))
    };
    let (supplier, price, (expansion, admitted)) = if let Some(makers) = &mut evidence.makers {
        let again = evidence.unsent.contains(&p.process_id);
        let chosen = makers.choose((b.site_id, machine.0, machine.1), again, reckon)?;
        makers.take((chosen.0, machine.0, machine.1), chosen.2 .1)?;
        chosen
    } else {
        let price = *evidence
            .offers
            .get(&(p.supplier_site_id, machine.0, machine.1))
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        (p.supplier_site_id, price, reckon(price)?.1)
    };
    let spent = i128::from(admitted.saturating_sub(replacement))
        .checked_mul(price.micro_units())
        .ok_or(MaterialCircuitError::Arithmetic)?;
    evidence.earnings.insert(
        b.site_id,
        available
            .checked_sub(spent)
            .ok_or(MaterialCircuitError::Arithmetic)?,
    );
    let row = InvestmentReceipt {
        period: evidence.period,
        order_id: equipment_purchase_order_id(evidence.period, p.process_id),
        process_id: p.process_id,
        site_id: b.site_id,
        supplier_site_id: supplier,
        installed_units: position.installed,
        pending_units: position.pending,
        on_hand_units: position.on_hand,
        outstanding_inbound_units: position.incoming,
        captured_plan_batches: planned,
        accepted_output_orders: evidence.accepted.get(&key).copied().unwrap_or(0),
        output_stock: evidence.observed_stock.get(&key).copied().unwrap_or(0),
        output_buffer: buffer,
        replacement_requested_units: replacement,
        expansion_requested_units: expansion,
        admitted_units: admitted,
        unit_price: price,
        free_cash: Currency::from_micro_units(cash),
        earnings_budget: Currency::from_micro_units(budget),
    };
    row.validate()?;
    Ok(row)
}
/// What the purchase decisions of a close did.
#[derive(Debug, Default)]
pub(crate) struct Invested {
    pub(crate) receipts: Vec<InvestmentReceipt>,
    /// What each business did with its money and what it weighed (ADR463).
    pub(crate) uses: Vec<MoneyUseReceipt>,
}
pub(crate) fn invest(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    costs: &CostClose,
    transfers: &mut Vec<MoneyTransferReceipt>,
    portfolios: &CompanyInvestment,
    shut: &BTreeSet<SupplierKey>,
) -> Result<Invested> {
    // A step decided at an earlier close takes effect before any decision reads the process (PER-388).
    super::mechanize::take_effect(catalog, state)?;
    let Some(content) = catalog.equipment_content() else {
        return Ok(Invested::default());
    };
    if content.investment_policies.is_empty() {
        return Ok(Invested::default());
    }
    let unsent = if super::makers::asked_for(catalog) {
        super::makers::withdraw_unsent(content, state, transfers)?
    } else {
        BTreeSet::new()
    };
    let mut position = super::position(state).clone();
    let ways = (shut, &costs.sold_for);
    let mut evidence = Evidence::new(catalog, state, content, &position, &BTreeSet::new(), ways)?;
    evidence.unsent = unsent;
    let CircuitAccounting::Monetary(m) = &mut state.accounting else {
        return Err(MaterialCircuitError::EquipmentInvariant);
    };
    let at_delivery = super::delivery::asked_for(catalog);
    let advanced = super::advance::asked_for(catalog);
    let mut receipts = Vec::with_capacity(content.investment_policies.len());
    let mut named: BTreeSet<_> = state.orders.iter().map(|order| order.order_id).collect();
    for p in &content.investment_policies {
        let row = decision(
            (catalog, content),
            &mut position,
            p,
            &mut evidence,
            &m.book,
            costs,
            portfolios,
        )?;
        if row.admitted_units > 0 {
            crate::transition::check_order_principal_limits(
                state
                    .orders
                    .len()
                    .checked_add(1)
                    .ok_or(MaterialCircuitError::Arithmetic)?,
                state.final_demand_orders.len(),
                state.service_orders.len(),
            )?;
            let (_, d) = content.definition(p.process_id)?;
            // An order paid at delivery reserves nothing: its money leaves when the maker sends (PER-379).
            if !at_delivery {
                transfers.push(m.book.reserve_purchase(PurchaseEscrow::new(
                    OutboundOrderId::Delivery(row.order_id),
                    AccountId::Site(row.site_id),
                    AccountId::Site(row.supplier_site_id),
                    row.admitted_units,
                    row.unit_price,
                )?)?);
            }
            let order = OrderRow {
                order_id: row.order_id,
                access_mode: OrderAccessMode::CommoditySale,
                buyer_site_id: row.site_id,
                supplier_site_id: row.supplier_site_id,
                good_id: d.equipment_good_id,
                unit_id: d.equipment_unit_id,
                ordered: row.admitted_units,
                shipped: 0,
                lost: 0,
                delivered: 0,
                realized: 0,
            };
            // Where the policy asks, the buyer advances a part of the price to the maker now (PER-379).
            if advanced {
                super::advance::pay(&named, &mut m.book, &order, row.unit_price, transfers)?;
            }
            named.insert(order.order_id);
            state.orders.push(order);
        }
        receipts.push(row);
    }
    state.orders.sort_by_key(|o| o.order_id);
    // The steps the decisions recorded (PER-388).
    if evidence.wages.is_some() {
        super::position_mut(state).techniques = position.techniques;
    }
    // The sizes the businesses mean to have from now on (ADR463).
    if evidence.prospects.is_some() {
        super::position_mut(state).sizes = position.sizes;
        super::position_mut(state).years = position.years;
    }
    Ok(Invested {
        receipts,
        uses: evidence.uses,
    })
}

#[cfg(test)]
mod tests {
    use super::{aim, asked, at_its_bound_and_sold, lacked_by_plan, machines_paid_for};
    use crate::technique::MachineRate;
    use crate::{
        EquipmentDefinition, EquipmentDefinitionId, GoodId, InvestmentPolicy, ProcessId, SiteId,
        UnitId,
    };
    use babylon_kernel::currency::Currency;

    /// The rate at step 0 of a machine of `batches` a period.
    fn rate(batches: u64) -> MachineRate {
        let definition = EquipmentDefinition {
            id: EquipmentDefinitionId::from_bytes([1; 32]),
            equipment_good_id: GoodId::from_bytes([1; 32]),
            equipment_unit_id: UnitId::from_bytes([1; 32]),
            batches_per_unit_per_period: batches,
            service_batches_per_unit: 300,
            installation_labor_unit_id: UnitId::from_bytes([2; 32]),
            installation_hours_per_unit: 1,
        };
        MachineRate::catalog(&definition)
    }

    /// A policy that replaces up to two machines and was written with two as the most.
    fn policy() -> InvestmentPolicy {
        InvestmentPolicy {
            process_id: ProcessId::from_bytes([1; 32]),
            supplier_site_id: SiteId::from_bytes([2; 32]),
            replacement_target_units: 2,
            maximum_installed_units: 2,
            maximum_purchase_per_period: 1,
            expansion_earnings_fraction_bps: 10_000,
            cash_floor: Currency::from_micro_units(0),
            others_only_while_shut: false,
        }
    }

    #[test]
    fn a_process_reaches_past_its_plan_only_at_its_bound_with_its_output_sold() {
        // Ten batches planned of ten the machines run, three units unsold of a buffer of three.
        assert!(at_its_bound_and_sold(10, 10, 3, 3));
        assert!(
            !at_its_bound_and_sold(9, 10, 3, 3),
            "a plan under the bound"
        );
        assert!(
            !at_its_bound_and_sold(10, 10, 4, 3),
            "output past the buffer"
        );
        assert!(!at_its_bound_and_sold(0, 0, 0, 0), "no plan");
    }

    #[test]
    fn one_periods_order_is_within_the_policys_units_unless_the_ceilings_are_set_aside() {
        // Five aimed at and none held: two to replace and three to expand, of which the policy lets one.
        assert_eq!(asked(false, &policy(), (5, 2), 0), Ok((1, 0)));
        assert_eq!(asked(true, &policy(), (5, 2), 0), Ok((2, 3)));
    }

    #[test]
    fn a_surplus_pays_for_whole_machines() {
        let price = Currency::from_micro_units(40);
        assert_eq!(machines_paid_for(119, price), Ok(2));
        assert_eq!(machines_paid_for(39, price), Ok(0));
        assert_eq!(machines_paid_for(-5, price), Ok(0));
        assert_eq!(machines_paid_for(119, Currency::from_micro_units(0)), Ok(0));
    }

    #[test]
    fn the_ceiling_caps_the_aim_of_a_plan_past_it() {
        // Seven batches at two a machine need four machines.
        assert_eq!(aim(false, 7, &rate(2), &policy()), Ok(2));
    }

    #[test]
    fn without_the_ceiling_the_plan_sets_the_aim() {
        assert_eq!(aim(true, 7, &rate(2), &policy()), Ok(4));
    }

    #[test]
    fn a_small_plan_aims_at_the_replacement_target_either_way() {
        assert_eq!(aim(false, 1, &rate(2), &policy()), Ok(2));
        assert_eq!(aim(true, 1, &rate(2), &policy()), Ok(2));
    }
    #[test]
    fn a_plan_lacks_what_it_runs_and_does_not_hold_and_no_more_than_is_asked() {
        // Ten machines run the plan and seven are held: three are lacking, replaced or new.
        assert_eq!(lacked_by_plan((10, false), 7, 3, 0), 3);
        assert_eq!(lacked_by_plan((10, false), 7, 1, 2), 3);
        // A machine that would be replaced though the plan leaves it idle is not lacking.
        assert_eq!(lacked_by_plan((5, false), 7, 3, 0), 0);
        // The policy's most units of a period hold.
        assert_eq!(lacked_by_plan((10, false), 7, 1, 0), 1);
        // A plan that runs every machine is cut to them: the three that wore out before are lacking still.
        assert_eq!(lacked_by_plan((7, true), 7, 3, 0), 3);
    }
}
