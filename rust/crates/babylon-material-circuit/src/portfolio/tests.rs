use super::{CompanyPortfolioEvidence, CompanyProcessEvidence, CompanyProcessPlan};
use crate::{CompanyId, ProcessId, SiteId};
use babylon_kernel::currency::Currency;

fn micro(n: i128) -> Currency {
    Currency::from_micro_units(n)
}

/// A workplace that earned `income` on a capital of 100, asks for `replacement` and `expansion` machines at 3
/// each, and may add from its earnings what `earnings` pays for.
fn workplace(
    site: u8,
    income: i128,
    (replacement, expansion): (u64, u64),
    earnings: i128,
) -> CompanyProcessEvidence {
    CompanyProcessEvidence {
        site: SiteId::from_bytes([site; 32]),
        process: ProcessId::from_bytes([site; 32]),
        produced_batches: 10,
        capacity_batches: 10,
        unmet_accepted_units: 1,
        used_service_batches: 10,
        replacement,
        expansion,
        unit_price: micro(3),
        free_cash: micro(0),
        earnings_budget: micro(earnings),
        income: micro(income),
        capital: micro(100),
    }
}

fn company(treasury: i128, workplaces: Vec<CompanyProcessEvidence>) -> CompanyPortfolioEvidence {
    CompanyPortfolioEvidence::from_close(
        CompanyId::from_bytes([1; 32]),
        1,
        micro(treasury),
        workplaces,
    )
    .expect("one row for each use")
}

fn bought(company: &CompanyPortfolioEvidence, least_rate_ppm: u64) -> Vec<(u8, u64, u64, i128)> {
    company
        .plan(least_rate_ppm)
        .expect("small amounts")
        .iter()
        .map(|r: &CompanyProcessPlan| {
            (
                r.site.as_bytes()[0],
                r.replacement,
                r.expansion,
                r.funding.micro_units(),
            )
        })
        .collect()
}

#[test]
fn money_goes_to_the_highest_rate_of_profit_first_until_it_is_gone() {
    // Three workplaces earn 4, 9 and 6 per cent, and the treasury pays for five machines.
    let row = company(
        15,
        vec![
            workplace(2, 4, (1, 0), 0),
            workplace(3, 9, (1, 2), 100),
            workplace(4, 6, (1, 2), 100),
        ],
    );
    let ranked: Vec<_> = row
        .ranked()
        .iter()
        .map(|r| (r.site.as_bytes()[0], r.rate_ppm()))
        .collect();
    assert_eq!(
        ranked,
        [(3, Some(90_000)), (4, Some(60_000)), (2, Some(40_000))]
    );
    // The first replaces and adds, the second replaces and adds one, the last runs down.
    assert_eq!(bought(&row, 0), [(3, 1, 2, 9), (4, 1, 1, 6)]);
}

#[test]
fn a_use_that_earns_less_than_the_least_rate_gets_nothing() {
    let row = company(
        100,
        vec![
            workplace(2, -1, (3, 0), 0),
            workplace(3, 0, (1, 0), 0),
            workplace(4, 5, (1, 0), 0),
        ],
    );
    assert_eq!(bought(&row, 0), [(4, 1, 0, 3), (3, 1, 0, 3)]);
    assert_eq!(bought(&row, 1), [(4, 1, 0, 3)]);
    assert_eq!(bought(&row, 50_000), [(4, 1, 0, 3)]);
    assert_eq!(bought(&row, 50_001), []);
}

#[test]
fn a_workplace_spends_its_own_cash_before_the_treasury() {
    let row = company(
        6,
        vec![CompanyProcessEvidence {
            free_cash: micro(7),
            ..workplace(2, 5, (1, 9), 100)
        }],
    );
    // Thirteen pays for four machines at 3: seven from the workplace and five from the treasury.
    assert_eq!(bought(&row, 0), [(2, 1, 3, 5)]);
}

#[test]
fn a_workplace_adds_no_more_than_its_earnings_budget() {
    let row = company(100, vec![workplace(2, 5, (1, 9), 7)]);
    assert_eq!(bought(&row, 0), [(2, 1, 2, 9)]);
}

#[test]
fn a_rate_is_the_income_over_the_capital_rounded_down_and_none_without_capital() {
    let rate = |income, capital| {
        CompanyProcessEvidence {
            capital: micro(capital),
            ..workplace(2, income, (0, 0), 0)
        }
        .rate_ppm()
    };
    assert_eq!(rate(1, 3), Some(333_333));
    assert_eq!(rate(-1, 3), Some(-333_334));
    assert_eq!(rate(0, 3), Some(0));
    assert_eq!(rate(5, 0), None);
    let row = company(
        9,
        vec![CompanyProcessEvidence {
            capital: micro(0),
            ..workplace(2, 5, (1, 0), 0)
        }],
    );
    assert_eq!(bought(&row, 0), []);
}

#[test]
fn uses_of_one_workplace_share_its_money_or_are_refused() {
    let first = workplace(2, 5, (1, 0), 0);
    let second = CompanyProcessEvidence {
        process: ProcessId::from_bytes([9; 32]),
        income: micro(4),
        ..first.clone()
    };
    assert_eq!(
        CompanyPortfolioEvidence::from_close(
            CompanyId::from_bytes([1; 32]),
            1,
            micro(0),
            vec![first, second],
        ),
        Err(crate::MaterialCircuitError::FinancialInvariant)
    );
}

#[test]
fn a_workplace_replaces_the_worn_machines_of_every_use_before_it_adds_to_any() {
    let first = workplace(2, 5, (0, 1), 100);
    let second = CompanyProcessEvidence {
        process: ProcessId::from_bytes([9; 32]),
        replacement: 1,
        expansion: 0,
        ..first.clone()
    };
    // Three pays for one machine: the second use's worn one, though the first use comes first.
    let short = company(3, vec![first.clone(), second.clone()]);
    assert_eq!(bought(&short, 0), [(2, 1, 0, 3)]);
    let enough = company(6, vec![first, second]);
    assert_eq!(bought(&enough, 0), [(2, 0, 1, 3), (2, 1, 0, 3)]);
}
