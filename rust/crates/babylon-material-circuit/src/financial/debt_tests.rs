use super::{DebtBook, DebtOrder, PublicDebtTerms};
use crate::financial::debt;
use crate::{
    AccountId, FinalDemandPrincipalId, MaterialCircuitError, OrganizationAccountId,
    PublicAccountId, PublicAllocation, PublicTransferTreatment, SiteId,
};
use babylon_kernel::currency::Currency;

fn terms() -> PublicDebtTerms {
    PublicDebtTerms {
        base_rate_bps: 400,
        step_bps: 200,
        highest_rate_bps: 1_800,
        bound_periods: 2,
        opening_debt: Currency::from_micro_units(0),
        borrowers: vec![],
    }
}

#[test]
fn each_skip_of_the_year_adds_a_step_and_the_rate_never_passes_the_cap() {
    assert_eq!(debt::rate_after(&terms(), 0), 400);
    assert_eq!(debt::rate_after(&terms(), 0b101), 800);
    assert_eq!(
        debt::rate_after(&terms(), 0b111_1111),
        1_800,
        "seven skips reach 18 per cent"
    );
    assert_eq!(debt::rate_after(&terms(), 0x1FFF), 1_800);
}

#[test]
fn thirteen_periods_after_its_last_skip_the_rate_is_back_at_the_base() {
    let mut skips = 1_u16;
    for _ in 0..12 {
        skips = (skips << 1) & super::SKIP_WINDOW;
        assert_eq!(debt::rate_after(&terms(), skips), 600);
    }
    skips = (skips << 1) & super::SKIP_WINDOW;
    assert_eq!(debt::rate_after(&terms(), skips), 400);
}

#[test]
fn a_period_s_interest_is_a_thirteenth_of_a_year_s_rounded_down() {
    let owed = Currency::from_micro_units(1_303_000_000);
    assert_eq!(
        debt::period_interest(owed, 600),
        Ok(Currency::from_micro_units(6_013_846))
    );
    assert!(debt::period_interest(Currency::from_micro_units(-1), 600).is_err());
}

#[test]
fn a_split_is_exact_and_gives_the_micro_units_left_in_order() {
    assert_eq!(debt::split(5, &[3, 3, 3]), Ok(vec![2, 2, 1]));
    assert_eq!(debt::split(7, &[0, 5, 5]), Ok(vec![0, 4, 3]));
    assert_eq!(debt::split(0, &[2, 3]), Ok(vec![0, 0]));
    assert!(
        debt::split(6, &[2, 3]).is_err(),
        "never more than the weights"
    );
}

fn row(
    recipient: AccountId,
    treatment: PublicTransferTreatment,
    priority: u32,
) -> PublicAllocation {
    PublicAllocation {
        public_account: PublicAccountId::from_bytes([1; 32]),
        recipient,
        treatment,
        priority,
        amount_per_period: Currency::from_micro_units(10),
    }
}

#[test]
fn the_visit_stays_first_and_the_force_shares_a_shortfall_after_creditors() {
    let site = AccountId::Site(SiteId::from_bytes([2; 32]));
    let rows = [
        row(site, PublicTransferTreatment::ProviderOperatingGrant, 0),
        row(site, PublicTransferTreatment::AgencyPayroll, 0),
        row(
            AccountId::Organization(OrganizationAccountId::from_bytes([3; 32])),
            PublicTransferTreatment::AgencyAppropriation,
            0,
        ),
    ];
    let offers = [Currency::from_micro_units(10); 3];
    // 25 for 30 of rows and 5 of service.
    assert_eq!(
        debt::ordered_payments(&rows, &offers, 5, 25, DebtOrder::Creditors),
        Ok((vec![5, 5, 10], 5))
    );
    assert_eq!(
        debt::ordered_payments(&rows, &offers, 5, 25, DebtOrder::Force),
        Ok((vec![5, 10, 10], 0))
    );
    // Enough for everything: the order changes nothing.
    assert_eq!(
        debt::ordered_payments(&rows, &offers, 5, 35, DebtOrder::Force),
        Ok((vec![10, 10, 10], 5))
    );
}

fn owing(protects: DebtOrder) -> DebtBook {
    let mut book = DebtBook::opening(PublicAccountId::from_bytes([1; 32]), &terms());
    book.protects = protects;
    book.claims = vec![super::DebtClaim {
        holder: SiteId::from_bytes([2; 32]),
        principal: Currency::from_micro_units(100),
        arrears: Currency::from_micro_units(0),
        due: Currency::from_micro_units(1),
    }];
    book
}

#[test]
fn the_county_first_remembers_its_readings_and_waits() {
    let mut book = owing(DebtOrder::Creditors);
    book.choose([1, 0, 2]).expect("a choice");
    assert_eq!(book.protects, DebtOrder::Creditors);
    assert_eq!(book.memory.map(|m| m.threat), Some([1, 0, 2]));
}

#[test]
fn grown_threat_without_creditors_pressure_turns_the_county_to_city_pd() {
    let mut book = owing(DebtOrder::Creditors);
    book.choose([1, 0, 2]).expect("a choice");
    book.choose([1, 0, 3]).expect("a choice");
    assert_eq!(
        book.protects,
        DebtOrder::Force,
        "threat grew: public acts 2 to 3"
    );
    assert_eq!(
        book.memory.map(|m| m.threat),
        Some([1, 0, 3]),
        "remembered at the change"
    );
    // It skips: the creditors' pressure grows while the threat holds, and it turns back.
    book.skips = 1;
    book.claims[0].arrears = Currency::from_micro_units(1);
    book.choose([1, 0, 3]).expect("a choice");
    assert_eq!(book.protects, DebtOrder::Creditors);
}

#[test]
fn both_grown_or_neither_and_the_county_waits() {
    let mut book = owing(DebtOrder::Creditors);
    book.choose([0, 0, 0]).expect("a choice");
    book.skips = 1;
    book.choose([0, 0, 1]).expect("a choice");
    assert_eq!(book.protects, DebtOrder::Creditors, "both grew: it waits");
    let mut quiet = owing(DebtOrder::Force);
    quiet.choose([0, 0, 1]).expect("a choice");
    quiet.choose([0, 0, 0]).expect("a choice");
    assert_eq!(
        quiet.protects,
        DebtOrder::Force,
        "the threat fell; nothing grew"
    );
}

#[test]
fn a_county_that_owes_nothing_makes_no_choice() {
    let mut book = owing(DebtOrder::Creditors);
    book.claims.clear();
    book.choose([5, 5, 5]).expect("a choice");
    assert_eq!(book.memory, None);
}

#[test]
fn an_opening_debt_is_split_over_the_lenders_idle_cash_exactly() {
    let lenders = [1_u8, 2, 3].map(|tag| SiteId::from_bytes([tag; 32]));
    let account = PublicAccountId::from_bytes([9; 32]);
    let owed = |book: &DebtBook| -> Vec<(SiteId, i128)> {
        book.claims
            .iter()
            .map(|c| (c.holder, c.principal.micro_units()))
            .collect()
    };
    // Idle cash 3, nothing and 3: the second lends nothing, and the micro-unit left goes to the first.
    let book = DebtBook::seeded(
        account,
        &terms(),
        Currency::from_micro_units(1_001),
        &lenders,
        &[3, 0, 3],
    )
    .expect("a seeded book");
    assert_eq!(owed(&book), vec![(lenders[0], 501), (lenders[2], 500)]);
    assert!(book
        .claims
        .iter()
        .all(|c| c.arrears.micro_units() == 0 && c.due.micro_units() == 0));
    assert_eq!(
        (book.rate_bps, book.skips, book.protects),
        (400, 0, DebtOrder::Creditors)
    );
    // A claim is not money: a debt may pass the lenders' idle cash, still in proportion to it.
    let large = DebtBook::seeded(
        account,
        &terms(),
        Currency::from_micro_units(10),
        &lenders[..2],
        &[1, 3],
    )
    .expect("a seeded book");
    assert_eq!(owed(&large), vec![(lenders[0], 3), (lenders[1], 7)]);
    let none = DebtBook::seeded(
        account,
        &terms(),
        super::super::zero(),
        &lenders,
        &[0, 0, 0],
    )
    .expect("a book owing nothing");
    assert_eq!(none.claims, vec![]);
    assert!(
        DebtBook::seeded(
            account,
            &terms(),
            Currency::from_micro_units(1),
            &lenders,
            &[0, 0, 0]
        )
        .is_err(),
        "a debt with no lender with idle cash"
    );
}

#[test]
fn an_opening_debt_is_its_holders_capital_and_the_account_s_charge() {
    use crate::{CashAccount, HistoricalCostBook, MonetaryBook};
    let site = SiteId::from_bytes([2; 32]);
    let account = PublicAccountId::from_bytes([9; 32]);
    let money = MonetaryBook::open(vec![
        CashAccount {
            id: AccountId::Site(site),
            cash: Currency::from_micro_units(10),
        },
        CashAccount {
            id: AccountId::Public(account),
            cash: Currency::from_micro_units(1_000),
        },
    ])
    .expect("a book");
    let book = DebtBook::seeded(
        account,
        &terms(),
        Currency::from_micro_units(400),
        &[site],
        &[10],
    )
    .expect("a seeded book");
    let mut costs =
        HistoricalCostBook::open(&money, vec![], vec![], vec![], vec![]).expect("costs");
    costs
        .open_public_debt(std::slice::from_ref(&book))
        .expect("the debt opens");
    let capital = |id: AccountId| {
        costs
            .capital_accounts()
            .find(|c| c.account == id)
            .map(|c| c.opening_capital.micro_units())
    };
    assert_eq!(capital(AccountId::Site(site)), Some(410));
    assert_eq!(capital(AccountId::Public(account)), Some(600));
    let mut deep = DebtBook::seeded(
        account,
        &terms(),
        Currency::from_micro_units(1_001),
        &[site],
        &[10],
    )
    .expect("a seeded book");
    deep.account = account;
    let mut costs =
        HistoricalCostBook::open(&money, vec![], vec![], vec![], vec![]).expect("costs");
    assert!(
        costs.open_public_debt(&[deep]).is_err(),
        "an account cannot open owing more than it holds"
    );
}

/// The room of a book that owes 100 after its account received `periods`, in micro-units.
fn room_after(periods: &[i128]) -> i128 {
    let mut book = owing(DebtOrder::Creditors);
    for &received in periods {
        book.close_period(Currency::from_micro_units(received));
    }
    debt::room(&terms(), &book).expect("the room").micro_units()
}

#[test]
fn the_bound_reads_a_year_of_receipts_so_one_poor_period_leaves_the_account_its_credit() {
    assert_eq!(room_after(&[]), 0, "nothing before a period closes");
    assert_eq!(
        room_after(&[100]),
        100,
        "two periods of 100 less the 100 owed"
    );
    assert_eq!(room_after(&[100, 100, 10]), 40, "420 over 3 less 100");
    assert_eq!(room_after(&[100; 13]), 100);
    // The first period of the 14 is forgotten.
    let mut year = [100; 14];
    year[0] = 1_000_000;
    assert_eq!(room_after(&year), 100);
    let mut book = owing(DebtOrder::Creditors);
    for received in 1..=20 {
        book.close_period(Currency::from_micro_units(received));
    }
    assert_eq!(book.year.len(), 13);
    assert_eq!(book.receipts().micro_units(), 20, "the last period's");
}

#[test]
fn a_short_city_shares_each_cut_between_the_force_and_its_other_offices_after_debt() {
    let site = |n| AccountId::Site(SiteId::from_bytes([n; 32]));
    let rows = [
        row(site(2), PublicTransferTreatment::ProviderOperatingGrant, 0),
        row(site(2), PublicTransferTreatment::AgencyPayroll, 0),
        row(site(3), PublicTransferTreatment::ProviderOperatingGrant, 0),
        row(site(4), PublicTransferTreatment::ProviderOperatingGrant, 0),
        row(
            AccountId::Household(FinalDemandPrincipalId::from_bytes([5; 32])),
            PublicTransferTreatment::HouseholdIncomeSupport,
            1,
        ),
    ];
    let offers = [6, 9, 3, 0, 4].map(Currency::from_micro_units);
    // At the credit limit, service consumes the first five. The funded fraction
    // falls from full to zero. No money goes to the capped-out office.
    for (cash, paid, service) in [
        (27, [6, 9, 3, 0, 4], 5),
        (24, [6, 9, 3, 0, 1], 5),
        (23, [6, 9, 3, 0, 0], 5),
        (17, [4, 6, 2, 0, 0], 5),
        (11, [2, 3, 1, 0, 0], 5),
        (5, [0, 0, 0, 0, 0], 5),
        (3, [0, 0, 0, 0, 0], 3),
    ] {
        assert_eq!(
            debt::ordered_payments(&rows, &offers, 5, cash, DebtOrder::Creditors),
            Ok((paid.into(), service)),
            "cash {cash}"
        );
    }
    for cash in 0..=30 {
        let (paid, debt) = debt::ordered_payments(&rows, &offers, 5, cash, DebtOrder::Creditors)
            .expect("all rows fit");
        assert_eq!(paid.iter().sum::<i128>() + debt, cash.min(27));
        assert!(paid
            .iter()
            .zip(offers)
            .all(|(&amount, offer)| (0..=offer.micro_units()).contains(&amount)));
    }
}

#[test]
fn an_account_without_a_force_cuts_its_offices_together_too() {
    let rows = [2, 3].map(|tag| {
        row(
            AccountId::Site(SiteId::from_bytes([tag; 32])),
            PublicTransferTreatment::ProviderOperatingGrant,
            0,
        )
    });
    let offers = [Currency::from_micro_units(10); 2];
    assert_eq!(
        debt::ordered_payments(&rows, &offers, 5, 17, DebtOrder::Creditors),
        Ok((vec![6, 6], 5)),
        "neither is closed for coming last"
    );
    assert_eq!(
        debt::ordered_payments(&rows, &offers, 5, 17, DebtOrder::Force),
        Ok((vec![9, 8], 0)),
        "and so where the service waits"
    );
    assert_eq!(
        debt::ordered_payments(&rows, &offers, 5, 25, DebtOrder::Creditors),
        Ok((vec![10, 10], 5)),
        "enough for both cuts neither"
    );
    assert_eq!(
        debt::ordered_payments(&rows, &offers[..1], 5, 17, DebtOrder::Creditors),
        Err(MaterialCircuitError::FinancialInvariant)
    );
}
