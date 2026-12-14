//! The county's debt ledger as the county screen and the closing report read it (ADR362 R8), from the county's
//! debt book in the committed register and the debt terms of the catalog.

use babylon_material_circuit::{CircuitAccounting, DebtOrder, MaterialCatalog};
use babylon_practice_contract::{
    CountyDebtLedger, CountyDebtOrder, CountyDebtReadings, CountyReviewConfig, PerceivedThreat,
};
use babylon_tick::material_world::MaterialWorldRegister;

use crate::runtime_session::RuntimeSessionErrorCode;

/// The ledger of the county's account, or nothing where it keeps no debt book.
///
/// # Errors
/// `StorageRefused` for a sum that leaves its range.
pub(super) fn ledger(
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
    let total = |part: fn(&babylon_material_circuit::DebtClaim) -> i128| -> i128 {
        book.claims.iter().map(part).sum()
    };
    let principal = total(|c| c.principal.micro_units());
    let arrears = total(|c| c.arrears.micro_units());
    let bound = book
        .receipts
        .micro_units()
        .checked_mul(i128::from(terms.bound_periods))
        .ok_or(refused)?;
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
        receipts_micros: book.receipts.micro_units(),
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
        force_asked_micros: book.force_asked.micro_units(),
        force_paid_micros: book.force_paid.micro_units(),
        protects_next: match book.protects {
            DebtOrder::Creditors => CountyDebtOrder::Creditors,
            DebtOrder::Force => CountyDebtOrder::Force,
        },
        reasons,
    }))
}
