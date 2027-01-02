//! The county's debt ledger as the county screen and the closing report read it (ADR362 R8), from the county's
//! debt book, the captured terms and the payments in the committed receipts.

use babylon_material_circuit::{
    AccountId, CircuitAccounting, DebtClaim, DebtOrder, MaterialCatalog, PublicAccountId,
    PublicBudgetReceipt, PublicTransferTreatment,
};
use babylon_practice_contract::{
    CountyDebtLedger, CountyDebtOrder, CountyDebtReadings, CountyForceHours, CountyPayments,
    CountyReviewConfig, PerceivedThreat,
};
use babylon_tick::material_world::{
    state_tree_turn, CityPdRegisterError, MaterialTickReceipts, MaterialWorldError,
    MaterialWorldRegister,
};

use crate::national_economy::government::{CountyGovernmentPage, CountySpending, Known};

use crate::runtime_session::RuntimeSessionErrorCode;

/// The ledger of the county's account, or nothing where it keeps no debt book.
///
/// # Errors
/// `StorageRefused` for a sum that leaves its range.
pub(crate) fn ledger(
    catalog: &MaterialCatalog,
    register: &MaterialWorldRegister,
    config: &CountyReviewConfig,
) -> Result<Option<CountyDebtLedger>, RuntimeSessionErrorCode> {
    let refused = RuntimeSessionErrorCode::StorageRefused;
    let Some(terms) = catalog
        .market_clearing
        .as_ref()
        .and_then(|policy| policy.public_debt.as_ref())
    else {
        return Ok(None);
    };
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        return Ok(None);
    };
    let Some(book) = economy
        .financial
        .debt_books
        .iter()
        .find(|book| book.account.as_bytes() == config.public_account_id)
    else {
        return Ok(None);
    };
    let total = |part: fn(&DebtClaim) -> i128| -> i128 { book.claims.iter().map(part).sum() };
    let principal = total(|c| c.principal.micro_units());
    let arrears = total(|c| c.arrears.micro_units());
    let bound = babylon_material_circuit::debt_bound(terms, book)
        .map_err(|_| refused)?
        .micro_units();
    let room = babylon_material_circuit::debt_room(terms, book)
        .map_err(|_| refused)?
        .micro_units();
    let now = register.city_pd().map(|pd| {
        let threat = PerceivedThreat::from_city_pd(
            &pd.state.cases,
            pd.known_members(),
            register.completed_tick(),
        );
        CountyDebtReadings {
            threat: [
                threat.open_cases,
                threat.known_members,
                threat.public_acts_last_13,
            ],
            skips: book.skips_in_year(),
            arrears_micros: arrears,
        }
    });
    let then = book.memory.map(|m| CountyDebtReadings {
        threat: m.threat,
        skips: m.skips,
        arrears_micros: m.arrears.micro_units(),
    });
    let reasons = now.map_or_else(
        || "City PD keeps no file, so the county reads no threat".to_owned(),
        |now| babylon_practice_contract::county_debt_reasons(then.as_ref(), &now),
    );
    Ok(Some(CountyDebtLedger {
        receipts_micros: book.receipts().micro_units(),
        principal_micros: principal,
        arrears_micros: arrears,
        interest_charged_micros: total(|c| c.due.micro_units()),
        sold_micros: book.last.sold.micro_units(),
        lenders: book.last.lenders,
        service_due_micros: book.last.service_due.micro_units(),
        service_paid_micros: book.last.service_paid.micro_units(),
        repaid_micros: book.last.repaid.micro_units(),
        rate_bps: book.rate_bps,
        skips_in_year: book.skips_in_year(),
        bound_periods: terms.bound_periods,
        bound_micros: bound,
        room_micros: room,
        payments: None,
        protects_next: match book.protects {
            DebtOrder::Creditors => CountyDebtOrder::Creditors,
            DebtOrder::Force => CountyDebtOrder::Force,
        },
        reasons,
    }))
}

/// The account whose ledger can carry payments in this campaign.
fn account(register: &MaterialWorldRegister) -> Option<PublicAccountId> {
    let county = register.county_review()?.config();
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        return None;
    };
    economy
        .financial
        .debt_books
        .iter()
        .find(|book| book.account.as_bytes() == county.public_account_id)
        .map(|book| book.account)
}

/// A grant capped at zero makes no request. A cut is the unfunded part
/// of an actual request. Returns to other budgets never count as relief.
fn settled(
    account: PublicAccountId,
    period: u64,
    rows: &[PublicBudgetReceipt],
) -> Result<CountyPayments, MaterialWorldError> {
    let mut sums = CountyPayments {
        period,
        first_paid_micros: 0,
        first_cut_micros: 0,
        relief_paid_micros: 0,
        federal_returned_micros: 0,
        state_returned_micros: 0,
        state_received_micros: 0,
        force_asked_micros: 0,
        force_paid_micros: 0,
        force_hours: None,
    };
    let add = |sum: &mut i128, amount: i128| -> Result<(), MaterialWorldError> {
        *sum = sum
            .checked_add(amount)
            .ok_or(MaterialWorldError::Arithmetic)?;
        Ok(())
    };
    for row in rows {
        let incoming = row.treatment == PublicTransferTreatment::StateGrantReturn
            && row.recipient == AccountId::Public(account);
        if row.public_account != account && !incoming {
            continue;
        }
        if row.period != period {
            return Err(MaterialWorldError::PeriodMismatch);
        }
        let paid = row.paid.micro_units();
        match row.treatment {
            PublicTransferTreatment::FederalGrantReturn => {
                add(&mut sums.federal_returned_micros, paid)?;
                continue;
            }
            PublicTransferTreatment::StateGrantReturn => {
                if incoming {
                    add(&mut sums.state_received_micros, paid)?;
                } else {
                    add(&mut sums.state_returned_micros, paid)?;
                }
                continue;
            }
            _ => {}
        }
        if row.priority == 0 {
            add(&mut sums.first_paid_micros, paid)?;
            add(&mut sums.first_cut_micros, row.unfunded.micro_units())?;
        }
        match (row.treatment, row.recipient) {
            (PublicTransferTreatment::AgencyPayroll, AccountId::Site(_)) => {
                add(&mut sums.force_asked_micros, row.requested.micro_units())?;
                add(&mut sums.force_paid_micros, paid)?;
            }
            (PublicTransferTreatment::HouseholdIncomeSupport, AccountId::Household(_)) => {
                add(&mut sums.relief_paid_micros, paid)?;
            }
            _ => {}
        }
    }
    Ok(sums)
}

/// Read the same force capacity as the State tree, including the office's
/// wage constraint. The first opening can pay rows before debt service begins.
///
/// # Errors
/// Refuses a different close, an overflowing sum or inconsistent payroll.
pub(crate) fn payments(
    register: &MaterialWorldRegister,
    receipts: &MaterialTickReceipts,
) -> Result<Option<CountyPayments>, MaterialWorldError> {
    let Some(account) = account(register) else {
        return Ok(None);
    };
    let period = register.completed_tick();
    if receipts.resolve_tick != period {
        return Err(MaterialWorldError::PeriodMismatch);
    }
    let mut sums = settled(account, period, &receipts.public_budgets)?;
    if let Some(pd) = register
        .city_pd()
        .filter(|pd| pd.config.public_account_id == account.as_bytes())
    {
        let grant = state_tree_turn::force_share(&pd.config, register.state());
        if grant.is_some_and(|share| share != (sums.force_paid_micros, sums.force_asked_micros)) {
            return Err(CityPdRegisterError::Payroll.into());
        }
        if sums.force_asked_micros > 0 {
            let funded = pd.paid_share(register.state());
            let hours = |share| {
                state_tree_turn::force_budget_paid(&pd.config, share).map(|budget| budget.hours)
            };
            sums.force_hours = Some(CountyForceHours {
                full: hours(None)?,
                paid: hours(funded)?,
                office_limited: funded != grant,
            });
        }
    }
    Ok(Some(sums))
}

/// Only readers who already hold the ledger can see its payment figures.
pub(crate) fn disclose_page(
    page: &mut CountyGovernmentPage,
    payments: Option<CountyPayments>,
    spending: Option<&CountySpending>,
) {
    let Known::Held(ledger) = &mut page.ledger else {
        return;
    };
    ledger.spending = spending.filter(|s| s.period == page.period).cloned();
    if let Some(debt) = &mut ledger.debt {
        debt.payments = payments.filter(|p| p.period == page.period);
    }
}

#[cfg(test)]
#[path = "county_debt_tests.rs"]
mod tests;
