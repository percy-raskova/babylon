//! The public accounts of the rebuilt country (PER-380), read after each close and never asserted: the cash
//! they hold, what they received in the period, what they spent in it, and the budget the close leaves them.
//! Accounts are grouped by where they sit and how they spend: the counties' capped accounts, the capped
//! accounts abroad, those of the dependencies, and the accounts that spend in proportion (the national fund).
//! Every figure is a sum over the engine's own state and receipts. Whole numbers; ordered sets only.
use super::country_bench::BenchPeriod;
use super::economy_health;
use super::money_circuit;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, MaterialCircuitState, PublicAccountId, PublicSpendingRule,
};
use std::collections::BTreeMap;

/// The sums of one group of public accounts at one close, in micros.
#[derive(Default)]
struct Group {
    accounts: usize,
    cash: i128,
    received: i128,
    spent: i128,
    /// The sum of the caps the close leaves (the next period's budgets under the flag of PER-380).
    caps: i128,
    /// The sum of the standing rows' amounts.
    rows: i128,
    /// Accounts whose cap is under the sum of their standing rows' amounts, and accounts without cash.
    under_rows: usize,
    without_cash: usize,
}

const NAMES: [&str; 4] = [
    "the counties",
    "abroad",
    "the dependencies",
    "the national fund",
];

/// One line for the close just stepped: for each group that has an account, its accounts, their cash, what
/// they received (taxes collected for them and payouts to them), what they spent (standing rows and programs
/// paid), the standing rows' amounts and the caps the close leaves, in thousand millions of dollars, then the
/// accounts whose cap is under their rows' amounts and the accounts without cash.
pub fn line(state: &MaterialCircuitState, stepped: &BenchPeriod) -> String {
    let economy = economy_health::economy(state);
    let financial = &economy.financial;
    let places: BTreeMap<AccountId, EconomicLocation> = financial
        .locations
        .iter()
        .map(|row| (row.account, row.location))
        .collect();
    let mut rows_of = BTreeMap::<PublicAccountId, i128>::new();
    for row in &financial.public_allocations {
        *rows_of.entry(row.public_account).or_default() += row.amount_per_period.micro_units();
    }
    let mut group_of = BTreeMap::<PublicAccountId, usize>::new();
    let mut groups: [Group; 4] = std::array::from_fn(|_| Group::default());
    for budget in &financial.public_budgets {
        let account = AccountId::Public(budget.public_account);
        let index = match (budget.rule, places.get(&account)) {
            (PublicSpendingRule::CashInProportion, _) => 3,
            (_, Some(EconomicLocation::Foreign(_))) => 1,
            (_, Some(EconomicLocation::Dependency(_))) => 2,
            (_, Some(EconomicLocation::County(_)) | None) => 0,
        };
        group_of.insert(budget.public_account, index);
        let group = &mut groups[index];
        group.accounts += 1;
        let cash = economy
            .book
            .cash(account)
            .expect("a public account has cash")
            .micro_units();
        let rows = rows_of.get(&budget.public_account).copied().unwrap_or(0);
        group.cash += cash;
        group.rows += rows;
        group.without_cash += usize::from(cash == 0);
        group.under_rows += usize::from(budget.period_cap.micro_units() < rows);
        group.caps += budget.period_cap.micro_units();
    }
    let mut add = |account: PublicAccountId, field: fn(&mut Group) -> &mut i128, micros: i128| {
        if let Some(&index) = group_of.get(&account) {
            *field(&mut groups[index]) += micros;
        }
    };
    let receipts = &stepped.receipts;
    for row in &receipts.taxes {
        add(
            row.public_recipient,
            |g| &mut g.received,
            row.collected.micro_units(),
        );
    }
    let payouts = receipts
        .distributions
        .iter()
        .map(|row| (row.beneficiary, row.paid))
        .chain(
            receipts
                .company_distributions
                .iter()
                .map(|row| (row.beneficiary, row.paid)),
        );
    for (beneficiary, paid) in payouts {
        if let AccountId::Public(account) = beneficiary {
            add(account, |g| &mut g.received, paid.micro_units());
        }
    }
    for row in &receipts.public_budgets {
        add(row.public_account, |g| &mut g.spent, row.paid.micro_units());
    }
    for row in &stepped.public_programs {
        add(row.public_account, |g| &mut g.spent, row.paid.micro_units());
    }
    let parts: Vec<String> = NAMES
        .iter()
        .zip(&groups)
        .filter(|(_, group)| group.accounts > 0)
        .map(|(name, group)| {
            format!(
                "{name} ({} accounts) cash {} received {} spent {} standing rows {} caps left {} with {} accounts' caps under their rows and {} accounts without cash",
                group.accounts,
                money_circuit::bn(group.cash),
                money_circuit::bn(group.received),
                money_circuit::bn(group.spent),
                money_circuit::bn(group.rows),
                money_circuit::bn(group.caps),
                group.under_rows,
                group.without_cash,
            )
        })
        .collect();
    format!(
        "public accounts (thousand millions of dollars): {}",
        parts.join("; ")
    )
}
