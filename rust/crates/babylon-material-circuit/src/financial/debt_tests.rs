use super::{DebtBook, DebtOrder, PublicDebtTerms};
use crate::financial::debt;
use crate::{
    AccountId, OrganizationAccountId, PublicAccountId, PublicAllocation, PublicTransferTreatment,
    SiteId,
};
use babylon_kernel::currency::Currency;

fn terms() -> PublicDebtTerms {
    PublicDebtTerms {
        base_rate_bps: 400,
        step_bps: 200,
        highest_rate_bps: 1_800,
        bound_periods: 2,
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
fn the_order_puts_the_visit_first_and_the_claim_not_protected_after_the_grants() {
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
        Ok((vec![10, 0, 10], 5))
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
