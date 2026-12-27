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
    AccountId, MaterialCircuitState, PublicAccountId, PublicBudgetReceipt, PublicSpendingRule,
    PublicTransferTreatment,
};
use std::collections::BTreeMap;

/// The sums of one group of public accounts at one close, in micros.
#[derive(Default)]
struct Group {
    accounts: usize,
    cash: i128,
    received: i128,
    spent: i128,
    returns_in: i128,
    returns_out: i128,
    /// The sum of the caps the close leaves (the next period's budgets under the flag of PER-380).
    caps: i128,
    /// The sum of the standing rows' amounts.
    rows: i128,
    /// Accounts whose cap is under the sum of their standing rows' amounts, and accounts without cash.
    under_rows: usize,
    without_cash: usize,
}

impl Group {
    fn grant_returns(&self) -> String {
        if self.returns_in == 0 && self.returns_out == 0 {
            return String::new();
        }
        format!(
            " grant returns in {} out {}",
            money_circuit::bn(self.returns_in),
            money_circuit::bn(self.returns_out),
        )
    }
}

/// A place grant is fund spending and local revenue. Keep both legs of
/// grant returns separate, even when two counties share a group.
fn budget_payments(
    rows: &[PublicBudgetReceipt],
    group_of: &BTreeMap<PublicAccountId, usize>,
    groups: &mut [Group; 4],
) {
    for row in rows {
        let paid = row.paid.micro_units();
        if let AccountId::Public(recipient) = row.recipient {
            if matches!(
                row.treatment,
                PublicTransferTreatment::PlaceGrant | PublicTransferTreatment::CityOfficeGrant
            ) {
                groups[group_of[&row.public_account]].spent += paid;
                groups[group_of[&recipient]].received += paid;
            } else {
                groups[group_of[&row.public_account]].returns_out += paid;
                groups[group_of[&recipient]].returns_in += paid;
            }
        } else if let Some(&index) = group_of.get(&row.public_account) {
            groups[index].spent += paid;
        }
    }
}

const NAMES: [&str; 4] = [
    "the counties",
    "abroad",
    "the dependencies",
    "the national fund",
];

/// One line for the close just stepped: for each group that has an account, its accounts, their cash, what
/// they received (taxes, payouts and place grants), what they spent (standing rows and programs
/// paid), any grant returns in and out, the standing rows and caps in thousand millions of dollars, then the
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
    for row in &stepped.public_programs {
        add(row.public_account, |g| &mut g.spent, row.paid.micro_units());
    }
    budget_payments(&receipts.public_budgets, &group_of, &mut groups);
    let parts: Vec<String> = NAMES
        .iter()
        .zip(&groups)
        .filter(|(_, group)| group.accounts > 0)
        .map(|(name, group)| {
            format!(
                "{name} ({} accounts) cash {} received {} spent {}{} standing rows {} caps left {} with {} accounts' caps under their rows and {} accounts without cash",
                group.accounts,
                money_circuit::bn(group.cash),
                money_circuit::bn(group.received),
                money_circuit::bn(group.spent),
                group.grant_returns(),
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

#[test]
fn grant_returns_are_two_sided_and_separate_from_spending_and_revenue() {
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::PublicTransferTreatment::{
        FederalGrantReturn, PlaceGrant, ProviderOperatingGrant, StateGrantReturn,
    };
    use babylon_material_circuit::SiteId;

    let county = PublicAccountId::from_bytes([1; 32]);
    let neighbor = PublicAccountId::from_bytes([2; 32]);
    let fund = PublicAccountId::from_bytes([3; 32]);
    let group_of = BTreeMap::from([(county, 0), (neighbor, 0), (fund, 3)]);
    let mut groups: [Group; 4] = std::array::from_fn(|_| Group::default());
    let payment = |treatment, recipient, priority, micros| PublicBudgetReceipt {
        period: 1,
        public_account: county,
        recipient,
        treatment,
        priority,
        requested: Currency::from_micro_units(micros),
        paid: Currency::from_micro_units(micros),
        unfunded: Currency::from_micro_units(0),
    };
    let rows = [
        payment(
            ProviderOperatingGrant,
            AccountId::Site(SiteId::from_bytes([4; 32])),
            0,
            5,
        ),
        PublicBudgetReceipt {
            public_account: fund,
            requested: Currency::from_micro_units(19),
            unfunded: Currency::from_micro_units(6),
            ..payment(PlaceGrant, AccountId::Public(county), 256, 13)
        },
        payment(StateGrantReturn, AccountId::Public(neighbor), u32::MAX, 7),
        payment(FederalGrantReturn, AccountId::Public(fund), u32::MAX, 11),
    ];
    for row in &rows {
        row.validate().expect("valid payment");
    }
    budget_payments(&rows, &group_of, &mut groups);
    let counties = &groups[0];
    assert_eq!((counties.spent, counties.received), (5, 13));
    assert_eq!((counties.returns_in, counties.returns_out), (7, 18));
    let national = &groups[3];
    assert_eq!((national.spent, national.received), (13, 0));
    assert_eq!((national.returns_in, national.returns_out), (11, 0));
    assert_eq!(groups[1].grant_returns(), "");
    let visible = Group {
        returns_in: 7_000_000_000_000_000,
        returns_out: 18_000_000_000_000_000,
        ..Group::default()
    };
    assert_eq!(
        visible.grant_returns(),
        " grant returns in 7.000 out 18.000"
    );
}
