//! Transfer classification retains exact postings without inventing reserve counterparties.
use super::{model, JournalError, MoneyLocationKind, MoneyPurpose};
use crate::current_schema::CURRENT_SCHEMA_SQL;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, FinalDemandPrincipalId, MoneyLocation, MoneyPosting,
    MoneyTransferPurpose, MoneyTransferReceipt, OrderId, OrganizationAccountId, OutboundOrderId,
    PublicAccountId, ShiftId, SiteId,
};
use std::collections::BTreeSet;

fn transfer(
    purpose: MoneyTransferPurpose,
    debit: MoneyLocation,
    credit: MoneyLocation,
    amount: i128,
) -> MoneyTransferReceipt {
    MoneyTransferReceipt {
        purpose,
        debit: MoneyPosting {
            location: debit,
            delta: Currency::from_micro_units(-amount),
        },
        credit: MoneyPosting {
            location: credit,
            delta: Currency::from_micro_units(amount),
        },
    }
}
/// The cash purpose after this one in wire order. The match is exhaustive, so a purpose added to the
/// circuit is a compile error here until this fixture and the stored journal's checks name it.
fn next_cash_purpose(purpose: CashTransferPurpose) -> Option<CashTransferPurpose> {
    use CashTransferPurpose as C;
    Some(match purpose {
        C::Tax => C::PublicTransfer,
        C::PublicTransfer => C::HouseholdTransfer,
        C::HouseholdTransfer => C::OwnershipDistribution,
        C::OwnershipDistribution => C::CapitalContribution,
        C::CapitalContribution => C::TransportService,
        C::TransportService => C::MutualAid,
        C::MutualAid => C::TradeCredit,
        C::TradeCredit => C::TradeCreditPayment,
        C::TradeCreditPayment => C::OrganizationPayment,
        C::OrganizationPayment => C::PublicDebtSale,
        C::PublicDebtSale => C::PublicDebtInterest,
        C::PublicDebtInterest => C::PublicDebtRepayment,
        C::PublicDebtRepayment => C::Rent,
        C::Rent => C::RentWithheld,
        C::RentWithheld => C::RentReleased,
        C::RentReleased => C::RentReturned,
        C::RentReturned => C::MortgagePayment,
        C::MortgagePayment => C::RentTake,
        C::RentTake => C::StreetSale,
        C::StreetSale => C::Theft,
        C::Theft => C::HomeLoanInterest,
        C::HomeLoanInterest => C::HomeLoanPrincipal,
        C::HomeLoanPrincipal => C::HomePurchase,
        C::HomePurchase => return None,
    })
}
fn every_cash_purpose() -> Vec<CashTransferPurpose> {
    std::iter::successors(Some(CashTransferPurpose::Tax), |purpose| {
        next_cash_purpose(*purpose)
    })
    .collect()
}
fn purpose_and_namespace_transfers() -> Vec<MoneyTransferReceipt> {
    let site = MoneyLocation::Cash(AccountId::Site(SiteId::from_bytes([1; 32])));
    let household = MoneyLocation::Cash(AccountId::Household(FinalDemandPrincipalId::from_bytes(
        [1; 32],
    )));
    let organization = MoneyLocation::Cash(AccountId::Organization(
        OrganizationAccountId::from_bytes([1; 32]),
    ));
    let public = MoneyLocation::Cash(AccountId::Public(PublicAccountId::from_bytes([1; 32])));
    let shift = ShiftId::from_bytes([2; 32]);
    let mut source = Vec::new();
    for order in [
        OutboundOrderId::Delivery(OrderId::from_bytes([3; 32])),
        OutboundOrderId::LocalFinalDemand(OrderId::from_bytes([3; 32])),
        OutboundOrderId::Service(OrderId::from_bytes([3; 32])),
    ] {
        let reserve = MoneyLocation::PurchaseReserve(order);
        source.push(transfer(
            MoneyTransferPurpose::PurchaseReservation(order),
            household,
            reserve,
            i128::MAX,
        ));
        source.push(transfer(
            MoneyTransferPurpose::DeliverySettlement(order),
            reserve,
            site,
            i128::MAX,
        ));
        source.push(transfer(
            MoneyTransferPurpose::PurchaseRefund(order),
            reserve,
            household,
            i128::MAX,
        ));
    }
    source.push(transfer(
        MoneyTransferPurpose::ShiftReservation(shift),
        site,
        MoneyLocation::PayrollReserve(shift),
        7,
    ));
    source.push(transfer(
        MoneyTransferPurpose::WagePayment(shift),
        MoneyLocation::PayrollReserve(shift),
        household,
        7,
    ));
    source.push(transfer(
        MoneyTransferPurpose::ShiftCancellation(shift),
        MoneyLocation::PayrollReserve(shift),
        site,
        7,
    ));
    for purpose in every_cash_purpose() {
        source.push(transfer(
            MoneyTransferPurpose::Cash(purpose),
            organization,
            public,
            9,
        ));
    }
    source
}

#[test]
fn every_purpose_and_location_namespace_preserves_source_identity_and_amount() {
    let source = purpose_and_namespace_transfers();
    let rows = model::movements(&source).expect("balanced exact transfers derive facts");
    assert_eq!(rows.len(), 36, "every source movement has one journal row");
    assert_eq!(
        rows[0].purpose,
        MoneyPurpose::PurchaseReservation,
        "reservation remains distinct from settlement"
    );
    assert_eq!(
        rows[1].purpose,
        MoneyPurpose::DeliverySettlement,
        "only settlement is a sale payment"
    );
    assert_eq!(
        rows[2].purpose,
        MoneyPurpose::PurchaseRefund,
        "refund remains distinct from settlement"
    );
    assert_eq!(
        rows[0].amount_micros,
        i128::MAX.to_string(),
        "maximum positive i128 stays exact"
    );
    assert_eq!(
        rows[0].credit.kind,
        MoneyLocationKind::DeliveryReserve,
        "reserve namespace survives"
    );
    assert_eq!(
        rows[3].credit.kind,
        MoneyLocationKind::LocalFinalDemandReserve,
        "equal bytes in a different order namespace remain different"
    );
    assert_eq!(
        rows[6].credit.kind,
        MoneyLocationKind::ServiceReserve,
        "service reserve remains distinct"
    );
    assert_eq!(
        rows[9].credit.kind,
        MoneyLocationKind::PayrollReserve,
        "payroll reserve is never inferred as an employer"
    );
    for (ordinal, row) in rows.iter().enumerate() {
        assert_eq!(
            row.ordinal,
            u64::try_from(ordinal).expect("small fixture"),
            "source ordinal remains stable"
        );
        assert_eq!(
            MoneyPurpose::parse(row.purpose.as_str()),
            Ok(row.purpose),
            "closed purpose round trip"
        );
        assert_eq!(
            MoneyLocationKind::parse(row.debit.kind.as_str()),
            Ok(row.debit.kind),
            "closed debit namespace round trip"
        );
        assert_eq!(
            MoneyLocationKind::parse(row.credit.kind.as_str()),
            Ok(row.credit.kind),
            "closed credit namespace round trip"
        );
    }
}
#[test]
fn nonpositive_or_unbalanced_postings_refuse_projection() {
    let from = MoneyLocation::Cash(AccountId::Site(SiteId::from_bytes([1; 32])));
    let to = MoneyLocation::Cash(AccountId::Public(PublicAccountId::from_bytes([2; 32])));
    let purpose = MoneyTransferPurpose::Cash(CashTransferPurpose::Tax);
    for amount in [0, -1] {
        assert_eq!(
            model::movements(&[transfer(purpose, from, to, amount)]),
            Err(JournalError::Projection),
            "nonpositive transfer is refused"
        );
    }
    let mut broken = transfer(purpose, from, to, 2);
    broken.debit.delta = Currency::from_micro_units(-1);
    assert_eq!(
        model::movements(&[broken]),
        Err(JournalError::Projection),
        "a mismatched debit cannot produce a fact"
    );
}

/// The text between single quotes: the names a SQL fragment lists.
fn quoted_names(sql: &str) -> BTreeSet<&str> {
    sql.split('\'').skip(1).step_by(2).collect()
}
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    text.split_once(start)
        .expect("the schema holds the start of the fragment")
        .1
        .split_once(end)
        .expect("the schema holds the end of the fragment")
        .0
}

/// The stored journal is checked twice by name: each movement by `money_movement_values_v1`, each
/// period total by the CHECK on `money_movement_total_v1.purpose`. A purpose the journal writes and
/// either check does not name is refused by PostgreSQL when its first period is published.
#[test]
fn the_stored_journal_admits_every_purpose_the_journal_writes() {
    let rows = model::movements(&purpose_and_namespace_transfers())
        .expect("balanced exact transfers derive facts");
    let purposes: BTreeSet<&str> = rows.iter().map(|row| row.purpose.as_str()).collect();
    let cash: BTreeSet<&str> = rows
        .iter()
        .filter(|row| row.reference.is_none())
        .map(|row| row.purpose.as_str())
        .collect();
    let references: BTreeSet<&str> = rows
        .iter()
        .filter_map(|row| row.reference.as_ref())
        .map(|reference| reference.kind.as_str())
        .collect();
    assert_eq!((purposes.len(), cash.len(), references.len()), (30, 24, 4));

    let values = between(
        CURRENT_SCHEMA_SQL,
        "CREATE FUNCTION babylon_state.money_movement_values_v1(",
        "$$;",
    );
    // The first CASE admits a purpose with the reference it must carry; the second its endpoints.
    let shapes = between(values, "AND CASE", "AND CASE");
    let (referenced_arms, cash_arm) = shapes
        .rsplit_once("WHEN r.purpose IN (")
        .expect("the cash purposes are the last arm");
    let (cash_names, cash_shape) = cash_arm
        .split_once(") THEN")
        .expect("the cash arm states its reference shape");
    assert_eq!(
        cash_shape.split_whitespace().collect::<Vec<_>>().join(" "),
        "r.reference_kind IS NULL AND r.reference_id IS NULL ELSE false END",
        "a cash movement carries no reference"
    );
    assert_eq!(
        quoted_names(cash_names),
        cash,
        "money_movement_values_v1 admits exactly the cash purposes"
    );
    assert_eq!(
        quoted_names(referenced_arms),
        purposes
            .difference(&cash)
            .chain(&references)
            .copied()
            .collect(),
        "money_movement_values_v1 admits exactly the purposes that carry a reference"
    );

    let totals = between(
        CURRENT_SCHEMA_SQL,
        "CREATE TABLE babylon_state.money_movement_total_v1 (",
        "movement_count bigint",
    );
    assert_eq!(
        quoted_names(totals),
        purposes,
        "money_movement_total_v1 admits exactly the purposes"
    );
}
