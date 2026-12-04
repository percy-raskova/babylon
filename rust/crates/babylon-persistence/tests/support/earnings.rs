//! Why the earnings budget of an equipment decision is what it is, and where a workplace's surplus goes
//! (PER-370), read after each close and never asserted.
//!
//! The equipment decision (`equipment/investment.rs::decision`) expands from `min(available, fraction)`, where
//! both are read of `valuation/equipment.rs::investment_earnings`: the site's retained earnings and net income
//! of the period, never under zero, less what it paid its owners at this close, never under zero. The close pays
//! the owners (`financial/close.rs::distribute`) before it decides on equipment. So the lines read, for every
//! process with an equipment decision, the site's income receipt of the same close: its net income, what it
//! paid its owners and what it retains; and they put a budget of nothing to the first of these that holds: no
//! income receipt; net income not above zero with nothing retained; net income above zero under the losses
//! carried; the owners paid all of it; an earlier process of the site spent it; under a hundredth of a dollar.
//! Whole numbers: money is summed as `i128` micros and printed in thousand millions of dollars with three
//! decimals, rounded toward zero; ordered maps only.
use super::country_bench::BenchPeriod;
use super::economy_health;
use super::money_by_holder::{self, HolderFacts, HOLDERS};
use super::money_circuit;
use babylon_material_circuit::{
    AccountId, IncomeReceipt, InvestmentReceipt, MaterialCatalog, MaterialCircuitState, ProcessId,
    SiteId,
};
use std::collections::{BTreeMap, BTreeSet};

const TAG: &str = "EARNINGS";

const SCOPES: [&str; 2] = ["the counties", "every region"];

/// The decisions counted: all, those whose plan asks more machines than are held and replaced, and of those the
/// ones whose free cash is a machine's price or more.
const SETS: [&str; 3] = [
    "every process with an equipment decision",
    "those whose plan asks for more machines than it holds and replaces",
    "of those, the ones with free cash of a machine's price or more",
];

/// What is read of the catalog once: each process's batches a period of one machine, its replacement target and
/// its most machines, and whether the most machines is read.
pub struct EarningsFacts {
    instruments: BTreeMap<ProcessId, (u64, u64, u64)>,
    without_ceiling: bool,
}

impl EarningsFacts {
    pub fn read(catalog: &MaterialCatalog) -> Self {
        let mut instruments = BTreeMap::new();
        if let Some(content) = catalog.equipment_content() {
            let definitions: BTreeMap<_, _> =
                content.definitions.iter().map(|d| (d.id, d)).collect();
            let bindings: BTreeMap<_, _> = content
                .bindings
                .iter()
                .map(|b| (b.process_id, b.definition_id))
                .collect();
            for policy in &content.investment_policies {
                let per_period = bindings
                    .get(&policy.process_id)
                    .and_then(|id| definitions.get(id))
                    .map_or(1, |d| d.batches_per_unit_per_period.max(1));
                instruments.insert(
                    policy.process_id,
                    (
                        per_period,
                        policy.replacement_target_units,
                        policy.maximum_installed_units,
                    ),
                );
            }
        }
        Self {
            instruments,
            without_ceiling: catalog
                .market_clearing
                .as_ref()
                .is_some_and(|policy| policy.equipment_without_opening_ceiling),
        }
    }

    /// The machines the rule's own target asks beyond what is held and what replacement asks
    /// (`equipment/investment.rs::aim` and `asked`), before the earnings budget.
    fn wanted(&self, row: &InvestmentReceipt) -> u64 {
        let Some(&(per_period, replacement, most)) = self.instruments.get(&row.process_id) else {
            return 0;
        };
        let mut target = row
            .captured_plan_batches
            .div_ceil(per_period)
            .max(replacement);
        if !self.without_ceiling {
            target = target.min(most);
        }
        let held = row.installed_units
            + row.pending_units
            + row.on_hand_units
            + row.outstanding_inbound_units;
        target.saturating_sub(held + row.replacement_requested_units)
    }
}

/// Why a budget is nothing, in the order they are tried.
const REASONS: [&str; 7] = [
    "no income receipt of the site",
    "no profit (net income not above zero, nothing retained to cover it)",
    "net income above zero, under the losses carried",
    "all paid to the owners",
    "spent by an earlier process of the site",
    "under a hundredth of a dollar left",
    "not explained",
];

/// What held a distribution under the whole of the earnings, at a site that keeps some.
const HELD: [&str; 3] = ["the cap of a period", "the cash above the floor", "neither"];

/// What is kept from one close to the next: what each household was paid as an owner at the close before.
#[derive(Default)]
pub struct EarningsCarried {
    owners: BTreeMap<AccountId, i128>,
}

/// What the lines read of the period beside the receipts.
pub struct EarningsPeriod<'a> {
    pub period: u64,
    /// Each account's cash at the open.
    pub cash: &'a BTreeMap<AccountId, i128>,
    /// What each account's cash paid out in the period, to another account or into a reserve.
    pub outlays: &'a BTreeMap<AccountId, i128>,
    /// What each workplace paid for equipment in the period, advances with it and returns taken off.
    pub equipment: &'a BTreeMap<SiteId, i128>,
}

/// The scopes an account is counted in: every region, and the counties where it is of them.
fn scopes(facts: &HolderFacts, account: AccountId) -> &'static [usize] {
    if money_by_holder::region(facts.holder(account)) == 0 {
        &[0, 1]
    } else {
        &[1]
    }
}

/// The decisions of one scope.
#[derive(Default)]
struct Decisions {
    processes: u64,
    with_income: u64,
    with_retained: u64,
    with_budget: u64,
    buys_a_machine: u64,
    asked: u64,
    admitted: u64,
    reasons: [u64; REASONS.len()],
    sites: BTreeSet<SiteId>,
    earnings: i128,
    paid_out: i128,
    kept: i128,
    budget: i128,
    kept_with_budget: i128,
    held: [(u64, i128); HELD.len()],
}

/// The earnings a site's distribution and its equipment budget are read from: retained and net income.
fn earnings(receipt: &IncomeReceipt) -> i128 {
    receipt.opening_retained_earnings.micro_units() + receipt.net_income.micro_units()
}

fn reason(receipt: Option<&IncomeReceipt>, spent_before: i128) -> usize {
    let Some(receipt) = receipt else {
        return 0;
    };
    let kept = receipt.closing_retained_earnings.micro_units();
    if earnings(receipt) <= 0 {
        if receipt.net_income.micro_units() <= 0 {
            1
        } else {
            2
        }
    } else if kept <= 0 {
        3
    } else if spent_before >= kept {
        4
    } else if kept < 10_000 {
        5
    } else {
        6
    }
}

/// What held a site's distribution under its earnings: `(declared, cap)` of its policy and receipt.
fn held(
    declared: Option<&(i128, i128)>,
    state_caps: &BTreeMap<SiteId, i128>,
    site: SiteId,
) -> usize {
    match (declared, state_caps.get(&site)) {
        (Some((declared, _)), Some(cap)) if declared == cap => 0,
        (Some((declared, eligible)), _) if declared < eligible => 1,
        _ => 2,
    }
}

impl Decisions {
    /// Counts one decision: `before` is what the site's earlier decisions of this close spent on expansion,
    /// `which` what held its owners' pay under its earnings.
    fn count(
        &mut self,
        row: &InvestmentReceipt,
        receipt: Option<&IncomeReceipt>,
        before: i128,
        which: usize,
    ) {
        let budget = row.earnings_budget.micro_units();
        self.processes += 1;
        self.with_income += u64::from(receipt.is_some_and(|r| r.net_income.micro_units() > 0));
        self.with_retained +=
            u64::from(receipt.is_some_and(|r| r.closing_retained_earnings.micro_units() > 0));
        self.asked += u64::from(row.expansion_requested_units > 0);
        self.admitted += u64::from(row.admitted_units > 0);
        if budget > 0 {
            self.with_budget += 1;
            self.buys_a_machine += u64::from(budget >= row.unit_price.micro_units());
        } else {
            self.reasons[reason(receipt, before)] += 1;
        }
        let (Some(receipt), true) = (receipt, self.sites.insert(row.site_id)) else {
            return;
        };
        let kept = receipt.closing_retained_earnings.micro_units().max(0);
        self.earnings += earnings(receipt).max(0);
        self.paid_out += receipt.distributions_paid.micro_units();
        self.kept += kept;
        if budget > 0 {
            self.budget += budget;
            self.kept_with_budget += kept;
        }
        if kept > 0 {
            self.held[which].0 += 1;
            self.held[which].1 += kept;
        }
    }
}

fn decisions(
    facts: &HolderFacts,
    made: &EarningsFacts,
    stepped: &BenchPeriod,
    state: &MaterialCircuitState,
) -> Vec<Decisions> {
    let receipts = &stepped.receipts;
    let income: BTreeMap<SiteId, &IncomeReceipt> = receipts
        .income
        .iter()
        .filter_map(|row| match row.account {
            AccountId::Site(site) => Some((site, row)),
            _ => None,
        })
        .collect();
    let declared: BTreeMap<SiteId, (i128, i128)> = receipts
        .distributions
        .iter()
        .map(|row| {
            (
                row.issuer_site_id,
                (
                    row.declared_total.micro_units(),
                    row.eligible_earnings.micro_units(),
                ),
            )
        })
        .collect();
    let caps: BTreeMap<SiteId, i128> = economy_health::economy(state)
        .financial
        .distributions
        .iter()
        .map(|row| (row.issuer_site_id, row.period_cap.micro_units()))
        .collect();
    let mut sums: Vec<Decisions> = (0..SCOPES.len() * SETS.len())
        .map(|_| Decisions::default())
        .collect();
    let mut spent: BTreeMap<SiteId, i128> = BTreeMap::new();
    for row in &receipts.investment {
        let site = row.site_id;
        let receipt = income.get(&site).copied();
        let before = spent.get(&site).copied().unwrap_or(0);
        let price = row.unit_price.micro_units();
        let which = held(declared.get(&site), &caps, site);
        let wants = made.wanted(row) > 0;
        let sets = [true, wants, wants && row.free_cash.micro_units() >= price];
        for &scope in scopes(facts, AccountId::Site(site)) {
            for (set, counted) in sets.iter().enumerate() {
                if *counted {
                    sums[scope * SETS.len() + set].count(row, receipt, before, which);
                }
            }
        }
        *spent.entry(site).or_default() += i128::from(
            row.admitted_units
                .saturating_sub(row.replacement_requested_units),
        ) * price;
    }
    sums
}

fn decision_lines(period: u64, sums: &[Decisions]) -> Vec<String> {
    let mut lines = Vec::new();
    for (index, sum) in sums.iter().enumerate() {
        let name = SCOPES[index / SETS.len()];
        let set = SETS[index % SETS.len()];
        lines.push(format!(
            "{TAG} {period} 1 {name}, {set}: {} processes at {} sites; site's net income above zero {}; retained above zero after the owners were paid {}; a budget above nothing {} (of them {} with a budget of a machine's price or more); processes whose budget expands {}; processes admitted any unit {}",
            sum.processes,
            sum.sites.len(),
            sum.with_income,
            sum.with_retained,
            sum.with_budget,
            sum.buys_a_machine,
            sum.asked,
            sum.admitted,
        ));
        let reasons: Vec<String> = REASONS
            .iter()
            .zip(sum.reasons)
            .map(|(reason, count)| format!("{reason} {count}"))
            .collect();
        lines.push(format!(
            "{TAG} {period} 1-NOTHING {name}, {set}: a budget of nothing at {} processes: {}",
            sum.processes - sum.with_budget,
            reasons.join("; "),
        ));
        let held: Vec<String> = HELD
            .iter()
            .zip(sum.held)
            .map(|(what, (sites, kept))| {
                format!("{what} {sites} sites keeping {}", money_circuit::bn(kept))
            })
            .collect();
        lines.push(format!(
            "{TAG} {period} 1-MONEY {name}, {set}, their sites: retained and net income above zero {}; paid to the owners {}; kept {}; the first budget of the sites with one {} of {} kept there; what held the owners' pay under the earnings: {}",
            money_circuit::bn(sum.earnings),
            money_circuit::bn(sum.paid_out),
            money_circuit::bn(sum.kept),
            money_circuit::bn(sum.budget),
            money_circuit::bn(sum.kept_with_budget),
            held.join("; "),
        ));
    }
    lines
}

/// The surplus of the workplaces of one scope and where it went.
#[derive(Default)]
struct Surplus {
    gaining: (u64, i128),
    losing: (u64, i128),
    own_trade: i128,
    taxes: i128,
    paid_by_gaining: i128,
    paid_by_losing: i128,
    retained_before: i128,
    retained_after: i128,
    equipment_paid: i128,
    equipment_ordered: i128,
    to: BTreeMap<usize, i128>,
    companies_to: BTreeMap<usize, i128>,
}

/// A workplace's surplus of its own trade, before the taxes it paid and without what it got or paid as an owner.
fn own_trade(receipt: &IncomeReceipt) -> i128 {
    let books = &receipt.statement;
    receipt.net_income.micro_units() + books.tax_expense.micro_units()
        - books.tax_income.micro_units()
        + books.public_transfer_expense.micro_units()
        - books.distribution_income.micro_units()
        - books.gift_income.micro_units()
        + books.gift_expense.micro_units()
}

fn surplus(facts: &HolderFacts, read: &EarningsPeriod<'_>, stepped: &BenchPeriod) -> [Surplus; 2] {
    let receipts = &stepped.receipts;
    let mut sums = [Surplus::default(), Surplus::default()];
    for receipt in &receipts.income {
        if !matches!(receipt.account, AccountId::Site(_)) {
            continue;
        }
        let net = receipt.net_income.micro_units();
        let paid = receipt.distributions_paid.micro_units();
        for &scope in scopes(facts, receipt.account) {
            let sum = &mut sums[scope];
            if net > 0 {
                sum.gaining.0 += 1;
                sum.gaining.1 += net;
                sum.paid_by_gaining += paid;
            } else {
                sum.losing.0 += 1;
                sum.losing.1 += net;
                sum.paid_by_losing += paid;
            }
            sum.own_trade += own_trade(receipt);
            sum.taxes += receipt.statement.tax_expense.micro_units();
            sum.retained_before += receipt.opening_retained_earnings.micro_units();
            sum.retained_after += receipt.closing_retained_earnings.micro_units();
        }
    }
    for (site, amount) in read.equipment {
        for &scope in scopes(facts, AccountId::Site(*site)) {
            sums[scope].equipment_paid += amount;
        }
    }
    for row in &receipts.investment {
        for &scope in scopes(facts, AccountId::Site(row.site_id)) {
            sums[scope].equipment_ordered +=
                i128::from(row.admitted_units) * row.unit_price.micro_units();
        }
    }
    for row in &receipts.distributions {
        for &scope in scopes(facts, AccountId::Site(row.issuer_site_id)) {
            *sums[scope]
                .to
                .entry(facts.holder(row.beneficiary))
                .or_default() += row.paid.micro_units();
        }
    }
    for row in &receipts.company_distributions {
        for &scope in scopes(facts, AccountId::Company(row.company)) {
            *sums[scope]
                .companies_to
                .entry(facts.holder(row.beneficiary))
                .or_default() += row.paid.micro_units();
        }
    }
    sums
}

fn by_holder(sums: &BTreeMap<usize, i128>) -> String {
    let parts: Vec<String> = sums
        .iter()
        .filter(|(_, amount)| **amount != 0)
        .map(|(holder, amount)| format!("{} {}", HOLDERS[*holder], money_circuit::bn(*amount)))
        .collect();
    if parts.is_empty() {
        "nothing".to_owned()
    } else {
        parts.join("; ")
    }
}

fn surplus_lines(period: u64, sums: &[Surplus; 2]) -> Vec<String> {
    let mut lines = Vec::new();
    for (name, sum) in SCOPES.iter().zip(sums) {
        lines.push(format!(
            "{TAG} {period} 2 {name}, every workplace: net income above zero at {} workplaces {}; not above zero at {} workplaces {}; surplus of their own trade before tax {}; taxes they paid {}; paid to owners by those with net income above zero {} and by the others {}; retained earnings {} at the open and {} at the close; paid for equipment in the period {}; equipment ordered at the close {}",
            sum.gaining.0,
            money_circuit::bn(sum.gaining.1),
            sum.losing.0,
            money_circuit::bn(sum.losing.1),
            money_circuit::bn(sum.own_trade),
            money_circuit::bn(sum.taxes),
            money_circuit::bn(sum.paid_by_gaining),
            money_circuit::bn(sum.paid_by_losing),
            money_circuit::bn(sum.retained_before),
            money_circuit::bn(sum.retained_after),
            money_circuit::bn(sum.equipment_paid),
            money_circuit::bn(sum.equipment_ordered),
        ));
        lines.push(format!(
            "{TAG} {period} 2-TO {name}: the workplaces paid as owners: {}",
            by_holder(&sum.to)
        ));
        lines.push(format!(
            "{TAG} {period} 2-TO {name}: the companies paid as owners: {}",
            by_holder(&sum.companies_to)
        ));
    }
    lines
}

/// The households paid as owners at this close, by region.
fn owners(facts: &HolderFacts, stepped: &BenchPeriod) -> BTreeMap<AccountId, i128> {
    let receipts = &stepped.receipts;
    let mut paid: BTreeMap<AccountId, i128> = BTreeMap::new();
    let rows = receipts
        .distributions
        .iter()
        .map(|row| (row.beneficiary, row.paid))
        .chain(
            receipts
                .company_distributions
                .iter()
                .map(|row| (row.beneficiary, row.paid)),
        );
    for (beneficiary, amount) in rows {
        if matches!(beneficiary, AccountId::Household(_))
            && amount.micro_units() > 0
            && money_by_holder::region(facts.holder(beneficiary)) < 2
        {
            *paid.entry(beneficiary).or_default() += amount.micro_units();
        }
    }
    paid
}

fn owner_lines(
    facts: &HolderFacts,
    read: &EarningsPeriod<'_>,
    state: &MaterialCircuitState,
    before: &BTreeMap<AccountId, i128>,
    now: &BTreeMap<AccountId, i128>,
) -> Vec<String> {
    let closing: BTreeMap<AccountId, i128> = economy_health::economy(state)
        .book
        .snapshot()
        .accounts
        .iter()
        .map(|row| (row.id, row.cash.micro_units()))
        .collect();
    let mut lines = Vec::new();
    for (region, name) in ["the counties'", "abroad's"].iter().enumerate() {
        let of_region =
            |account: &AccountId| money_by_holder::region(facts.holder(*account)) == region;
        let sum = |map: &BTreeMap<AccountId, i128>, over: &BTreeMap<AccountId, i128>| -> i128 {
            over.keys()
                .filter(|account| of_region(account))
                .filter_map(|account| map.get(account))
                .sum()
        };
        let count = |over: &BTreeMap<AccountId, i128>| over.keys().filter(|a| of_region(a)).count();
        lines.push(format!(
            "{TAG} {} 3 {name} households paid as owners at the close before: {} households were paid {}; their cash at the open {}; their cash paid out in the period (into a reserve with it) {}; their cash at this close, what this close paid them with it, {}; at this close {} households were paid {} and those hold {} after it",
            read.period,
            count(before),
            money_circuit::bn(sum(before, before)),
            money_circuit::bn(sum(read.cash, before)),
            money_circuit::bn(sum(read.outlays, before)),
            money_circuit::bn(sum(&closing, before)),
            count(now),
            money_circuit::bn(sum(now, now)),
            money_circuit::bn(sum(&closing, now)),
        ));
    }
    lines
}

/// The lines of the close just stepped.
pub fn lines(
    facts: &HolderFacts,
    made: &EarningsFacts,
    read: &EarningsPeriod<'_>,
    stepped: &BenchPeriod,
    state: &MaterialCircuitState,
    carried: &mut EarningsCarried,
) -> Vec<String> {
    let mut lines = decision_lines(read.period, &decisions(facts, made, stepped, state));
    lines.extend(surplus_lines(read.period, &surplus(facts, read, stepped)));
    let now = owners(facts, stepped);
    lines.extend(owner_lines(facts, read, state, &carried.owners, &now));
    carried.owners = now;
    lines
}
