//! Project the signed custody tape into once-only economic settlements.
use super::accounts::FoundingAccounts;
use super::model::FlowResult;
use super::principals::{Parties, Principals};
use super::{EconomicFlowError, EconomicPaymentPeriod, FlowAccount, Settlement};
use crate::economic_content::EconomicContentAdmission;
use crate::observer_reader::CommittedMaterialReceipts;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, MoneyLocation, MoneyTransferPurpose, MoneyTransferReceipt,
};
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};

pub(crate) fn project(
    source: CommittedMaterialReceipts,
    foundation: &EconomicContentAdmission,
    previous: &MaterialWorldRegister,
    current: &MaterialWorldRegister,
) -> FlowResult<EconomicPaymentPeriod> {
    let founding = FoundingAccounts::of(foundation)?;
    let (accounts, settlements) = settle(&source.receipts, &founding, previous, current)?;
    Ok(EconomicPaymentPeriod {
        source,
        accounts,
        settlements,
    })
}

/// Validate the same monetary evidence and keep every account's settlements.
pub(crate) fn settlements(
    receipts: &MaterialTickReceipts,
    foundation: &EconomicContentAdmission,
    previous: &MaterialWorldRegister,
    current: &MaterialWorldRegister,
) -> FlowResult<Vec<Settlement>> {
    let founding = FoundingAccounts::of(foundation)?;
    settle(receipts, &founding, previous, current).map(|(_, settlements)| settlements)
}

/// The accounts of the opening cash book and every payment between them, from what the records keep of the founding.
pub(crate) fn settle(
    receipts: &MaterialTickReceipts,
    founding: &FoundingAccounts,
    previous: &MaterialWorldRegister,
    current: &MaterialWorldRegister,
) -> FlowResult<(Vec<FlowAccount>, Vec<Settlement>)> {
    project_for(receipts, founding, previous, current, None)
}

/// Validate the same monetary evidence, retaining only the requested account's counterparties.
pub(crate) fn account_settlements(
    receipts: &MaterialTickReceipts,
    foundation: &EconomicContentAdmission,
    previous: &MaterialWorldRegister,
    current: &MaterialWorldRegister,
    account: AccountId,
) -> FlowResult<Vec<Settlement>> {
    let founding = FoundingAccounts::of(foundation)?;
    project_for(receipts, &founding, previous, current, Some(account))
        .map(|(_, settlements)| settlements)
}

fn project_for(
    receipts: &MaterialTickReceipts,
    founding: &FoundingAccounts,
    previous: &MaterialWorldRegister,
    current: &MaterialWorldRegister,
    account: Option<AccountId>,
) -> FlowResult<(Vec<FlowAccount>, Vec<Settlement>)> {
    let (before, after, opening) = match (
        &previous.state().accounting,
        &current.state().accounting,
        &founding.cash,
    ) {
        (
            CircuitAccounting::Monetary(before),
            CircuitAccounting::Monetary(after),
            Some(opening),
        ) => (before, after, opening),
        (CircuitAccounting::PhysicalControl, CircuitAccounting::PhysicalControl, None)
            if receipts.money_transfers.is_empty() =>
        {
            return Ok((Vec::new(), Vec::new()))
        }
        _ => return Err(EconomicFlowError::MonetaryBookMismatch),
    };
    let accounts = opening
        .iter()
        .filter(|&&id| account.is_none_or(|account| account == id))
        .map(|&id| founding.geography.account(id))
        .collect::<FlowResult<_>>()?;
    let agency = current
        .city_pd()
        .into_iter()
        .flat_map(|row| &row.attempts)
        .map(|attempt| &attempt.funding);
    let principals = Principals::for_period(&before.book, &after.book, receipts, agency)?;
    let mut settlements = Vec::new();
    for (ordinal, transfer) in receipts.money_transfers.iter().enumerate() {
        if let Some((payer, recipient)) = parties(transfer, &principals)? {
            if [payer, recipient].iter().any(|id| !opening.contains(id)) {
                return Err(EconomicFlowError::UnknownCashAccount);
            }
            let ordinal = u64::try_from(ordinal).map_err(|_| EconomicFlowError::ReceiptOrdinal)?;
            if account.is_some_and(|account| account != payer && account != recipient) {
                continue;
            }
            settlements.push(Settlement {
                ordinal,
                payer: payer.into(),
                recipient: recipient.into(),
            });
        }
    }
    Ok((accounts, settlements))
}

pub(super) fn parties(
    transfer: &MoneyTransferReceipt,
    principals: &Principals,
) -> FlowResult<Option<(AccountId, AccountId)>> {
    use MoneyTransferPurpose as Purpose;
    let amount = transfer.credit.delta.micro_units();
    if amount <= 0 || transfer.debit.delta.micro_units().checked_add(amount) != Some(0) {
        return Err(EconomicFlowError::InvalidPosting);
    }
    match transfer.purpose {
        Purpose::PurchaseReservation(id)
        | Purpose::PurchaseRefund(id)
        | Purpose::DeliverySettlement(id) => {
            let owner = principals
                .purchases
                .get(&id)
                .ok_or(EconomicFlowError::UnknownOrderPrincipal)?;
            if amount % owner.price.micro_units() != 0 {
                return Err(EconomicFlowError::InvalidPosting);
            }
            reserve_parties(transfer, *owner, MoneyLocation::PurchaseReserve(id))
        }
        Purpose::ShiftReservation(id)
        | Purpose::ShiftCancellation(id)
        | Purpose::WagePayment(id) => {
            let owner = principals
                .shifts
                .get(&id)
                .ok_or(EconomicFlowError::UnknownShiftPrincipal)?;
            if amount != owner.price.micro_units() {
                return Err(EconomicFlowError::InvalidPosting);
            }
            reserve_parties(transfer, *owner, MoneyLocation::PayrollReserve(id))
        }
        Purpose::Cash(_) => match (transfer.debit.location, transfer.credit.location) {
            (MoneyLocation::Cash(payer), MoneyLocation::Cash(recipient)) if payer != recipient => {
                Ok(Some((payer, recipient)))
            }
            _ => Err(EconomicFlowError::InvalidPosting),
        },
    }
}

fn reserve_parties(
    transfer: &MoneyTransferReceipt,
    owner: Parties,
    reserve: MoneyLocation,
) -> FlowResult<Option<(AccountId, AccountId)>> {
    use MoneyTransferPurpose as Purpose;
    let payer = MoneyLocation::Cash(owner.payer);
    let recipient = MoneyLocation::Cash(owner.recipient);
    let postings = (transfer.debit.location, transfer.credit.location);
    match transfer.purpose {
        Purpose::PurchaseReservation(_) | Purpose::ShiftReservation(_)
            if postings == (payer, reserve) =>
        {
            Ok(None)
        }
        Purpose::PurchaseRefund(_) | Purpose::ShiftCancellation(_)
            if postings == (reserve, payer) =>
        {
            Ok(None)
        }
        Purpose::DeliverySettlement(_) | Purpose::WagePayment(_)
            if postings == (reserve, recipient) =>
        {
            Ok(Some((owner.payer, owner.recipient)))
        }
        _ => Err(EconomicFlowError::InvalidPosting),
    }
}
