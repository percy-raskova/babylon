//! The money of the workplaces a run names, close by close (PER-370, the chain behind a starved buyer).
//!
//! `BABYLON_TICK_SITES` names workplaces by the first two bytes of their ids (`218.193,66.83`). For each, a
//! close prints its cash after the close and what moved into and out of that cash in the period, summed by the
//! purpose of the transfer, then what the adjustment rules wrote of it at the close (the bound on its hiring, a
//! resting price, the restart's test) and each price it posted for the next period.

use super::country_bench::BenchPeriod;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CashTransferPurpose, CircuitAccounting, MaterialCircuitState,
    MoneyLocation, MoneyTransferPurpose, SiteId,
};
use std::collections::BTreeMap;

const TAG: &str = "TICK-SITE-MONEY";

/// The first two bytes of each workplace asked for.
fn asked() -> Vec<[u8; 2]> {
    std::env::var("BABYLON_TICK_SITES")
        .unwrap_or_default()
        .split(',')
        .filter(|text| !text.trim().is_empty())
        .map(|text| {
            let mut bytes = text
                .trim()
                .split('.')
                .map(|byte| byte.parse::<u8>().expect("a byte of a workplace's id"));
            let first = bytes.next().expect("two bytes");
            [first, bytes.next().expect("two bytes")]
        })
        .collect()
}

fn purpose(purpose: MoneyTransferPurpose) -> &'static str {
    match purpose {
        MoneyTransferPurpose::PurchaseReservation(_) => "purchases reserved",
        MoneyTransferPurpose::DeliverySettlement(_) => "deliveries settled",
        MoneyTransferPurpose::PurchaseRefund(_) => "purchases refunded",
        MoneyTransferPurpose::ShiftReservation(_) => "payroll reserved",
        MoneyTransferPurpose::WagePayment(_) => "wages paid",
        MoneyTransferPurpose::ShiftCancellation(_) => "payroll returned",
        MoneyTransferPurpose::Cash(CashTransferPurpose::Tax) => "taxes",
        MoneyTransferPurpose::Cash(CashTransferPurpose::PublicTransfer) => "public transfers",
        MoneyTransferPurpose::Cash(CashTransferPurpose::HouseholdTransfer) => "household transfers",
        MoneyTransferPurpose::Cash(CashTransferPurpose::OwnershipDistribution) => "owners' pay",
        MoneyTransferPurpose::Cash(CashTransferPurpose::CapitalContribution) => "capital put in",
        MoneyTransferPurpose::Cash(CashTransferPurpose::TransportService) => "transport",
        MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid) => "mutual aid",
        MoneyTransferPurpose::Cash(CashTransferPurpose::TradeCredit) => "trade credit",
        MoneyTransferPurpose::Cash(CashTransferPurpose::TradeCreditPayment) => "bills paid",
        MoneyTransferPurpose::Cash(CashTransferPurpose::OrganizationPayment) => {
            "organization payments"
        }
        MoneyTransferPurpose::Cash(CashTransferPurpose::PublicDebtSale) => "bonds sold",
        MoneyTransferPurpose::Cash(CashTransferPurpose::PublicDebtInterest) => "bond interest",
        MoneyTransferPurpose::Cash(CashTransferPurpose::PublicDebtRepayment) => "bonds repaid",
        MoneyTransferPurpose::Cash(CashTransferPurpose::Rent) => "rent",
        MoneyTransferPurpose::Cash(CashTransferPurpose::RentWithheld) => "rent withheld",
        MoneyTransferPurpose::Cash(CashTransferPurpose::RentReleased) => "rent released",
        MoneyTransferPurpose::Cash(CashTransferPurpose::RentReturned) => "rent returned",
        MoneyTransferPurpose::Cash(CashTransferPurpose::MortgagePayment) => "mortgage payments",
        MoneyTransferPurpose::Cash(CashTransferPurpose::RentTake) => "rent to owners",
        MoneyTransferPurpose::Cash(CashTransferPurpose::StreetSale) => "street sales",
        MoneyTransferPurpose::Cash(CashTransferPurpose::Theft) => "thefts",
        MoneyTransferPurpose::Cash(CashTransferPurpose::HomeLoanInterest) => "home loan interest",
        MoneyTransferPurpose::Cash(CashTransferPurpose::HomeLoanPrincipal) => {
            "home loan repayments"
        }
        MoneyTransferPurpose::Cash(CashTransferPurpose::HomePurchase) => "homes bought",
    }
}

/// The lines of one close: one for each workplace asked for.
pub fn close(stepped: &BenchPeriod, state: &MaterialCircuitState) -> Vec<String> {
    let asked = asked();
    if asked.is_empty() {
        return Vec::new();
    }
    let reads = |site: SiteId| asked.iter().any(|two| site.as_bytes().starts_with(two));
    let mut moved = BTreeMap::<(SiteId, &'static str), [i128; 2]>::new();
    for transfer in &stepped.receipts.money_transfers {
        for posting in [&transfer.debit, &transfer.credit] {
            let MoneyLocation::Cash(AccountId::Site(site)) = posting.location else {
                continue;
            };
            if !reads(site) {
                continue;
            }
            let delta = posting.delta.micro_units();
            let sums = moved.entry((site, purpose(transfer.purpose))).or_default();
            sums[usize::from(delta < 0)] += delta;
        }
    }
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for account in &economy.book.snapshot().accounts {
        let AccountId::Site(site) = account.id else {
            continue;
        };
        if !reads(site) {
            continue;
        }
        let terms: Vec<String> = moved
            .range((site, "")..)
            .take_while(|((at, _), _)| *at == site)
            .map(|((_, name), [into, out])| format!("{name} in {into} out {out}"))
            .collect();
        lines.push(format!(
            "{TAG} {} {site:?}: cash after the close {} micros; in the period, in micros: {}; rules: {}",
            stepped.period,
            account.cash.micro_units(),
            terms.join("; "),
            rules(stepped, site).join("; ")
        ));
    }
    lines
}

/// What the adjustment rules and the price rule wrote of one workplace at the close.
fn rules(stepped: &BenchPeriod, site: SiteId) -> Vec<String> {
    let mut said = Vec::new();
    for row in &stepped.receipts.adjustments {
        match row {
            AdjustmentReceipt::HiringBound(row) if row.site_id == site => said.push(format!(
                "bound asked {} hours and allowed {}",
                row.asked_hours, row.bound_hours
            )),
            AdjustmentReceipt::RestingPrice(row) if row.site_id == site => {
                said.push(format!("price rests at {}", row.price.micro_units()));
            }
            AdjustmentReceipt::RestingPriceToCost(row) if row.site_id == site => {
                said.push(format!("resting price raised to cost: {row:?}"));
            }
            AdjustmentReceipt::Stop(row) if row.site_id == site => {
                said.push(format!("stop rule: {row:?}"));
            }
            AdjustmentReceipt::Restart(row) if row.site_id == site => said.push(format!(
                "restart {:?}, inputs short {}, a batch costs {} micros, turned away {} units",
                row.test,
                row.inputs_short,
                row.batch_cost.micro_units(),
                row.turned
            )),
            _ => {}
        }
    }
    for row in stepped.receipts.prices.iter().filter(|r| r.site_id == site) {
        said.push(format!(
            "price {} to {} ({:?}), unserved {}, stock {}",
            row.old_price.micro_units(),
            row.next_price.micro_units(),
            row.reason,
            row.unserved_quantity,
            row.closing_stock
        ));
    }
    said
}
