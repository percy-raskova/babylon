//! The county's yearly vote of its budget as one period's news (ADR331 G8, G15), read from its account's rows in the
//! register the period opened from and the one it closed in.

use babylon_material_circuit::{
    AccountId, CircuitAccounting, MaterialCircuitState, PublicAccountId, PublicAllocation,
    PublicTransferTreatment as Treatment, SiteId, DEBT_YEAR_PERIODS,
};
use babylon_practice_contract::{
    CausalEvent, CountyBudgetRow, CountyBudgetVote, CountyReviewConfig, DecisionKind,
    EventDecision, EventError, PeriodEventsError,
};

use crate::material_world::MaterialWorldRegister;

/// The county account's rows but household support, which its session writes each period, in the order it pays them.
fn first_class(state: &MaterialCircuitState, account: PublicAccountId) -> Vec<&PublicAllocation> {
    let CircuitAccounting::Monetary(money) = &state.accounting else {
        return Vec::new();
    };
    let rows = &money.financial.public_allocations;
    rows.iter()
        .filter(|row| {
            row.public_account == account && row.treatment != Treatment::HouseholdIncomeSupport
        })
        .collect()
}

/// What the player calls a row of the county's budget.
fn label(config: &CountyReviewConfig, row: &PublicAllocation) -> String {
    let named = |site: SiteId| {
        let crews = &config.crews;
        crews.iter().find(|crew| crew.site_id == site.as_bytes())
    };
    match (row.treatment, row.recipient) {
        (Treatment::CityOfficeGrant, _) => "Municipal offices".into(),
        (Treatment::AgencyPayroll, _) => "City PD's force".into(),
        (Treatment::AgencyAppropriation, _) => "City PD's visits".into(),
        (_, AccountId::Site(site)) => named(site).map_or_else(
            || "A public workplace".into(),
            |crew| crew.workplace_label.clone(),
        ),
        _ => "A public workplace".into(),
    }
}

/// The vote that a close of `period` took of the budget of the county of `config`, from its rows as the period opened
/// (`before`) and as it closed (`after`). None where the period is not a budget period, or no row changed.
///
/// # Errors
/// `Arithmetic` for a year that does not fit.
pub(crate) fn vote_of(
    config: &CountyReviewConfig,
    period: u64,
    before: &MaterialCircuitState,
    after: &MaterialCircuitState,
) -> Result<Option<CountyBudgetVote>, EventError> {
    if !babylon_material_circuit::is_budget_period(period) {
        return Ok(None);
    }
    let account = PublicAccountId::from_bytes(config.public_account_id);
    let before = first_class(before, account);
    let rows: Vec<CountyBudgetRow> = first_class(after, account)
        .into_iter()
        .map(|row| CountyBudgetRow {
            label: label(config, row),
            before_micros: before
                .iter()
                .find(|was| (was.recipient, was.treatment) == (row.recipient, row.treatment))
                .map_or(0, |was| was.amount_per_period.micro_units()),
            after_micros: row.amount_per_period.micro_units(),
        })
        .collect();
    if rows.iter().all(|row| row.before_micros == row.after_micros) {
        return Ok(None);
    }
    Ok(Some(CountyBudgetVote {
        period,
        next_vote: period
            .checked_add(u64::from(DEBT_YEAR_PERIODS))
            .ok_or(EventError::Arithmetic)?,
        rows,
    }))
}

/// The county's vote at the close of `next`'s period, as the act that is its news at `ordinal` and the body it cites.
///
/// # Errors
/// `Arithmetic` for a year that does not fit; the event schema's refusal.
pub fn county_budget_period_event(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    ordinal: u32,
) -> Result<Option<(CausalEvent, EventDecision)>, PeriodEventsError> {
    let Some(county) = next.county_review() else {
        return Ok(None);
    };
    let config = county.config();
    let vote = vote_of(config, next.completed_tick(), opening.state(), next.state())?;
    let Some(vote) = vote else {
        return Ok(None);
    };
    let event = babylon_practice_contract::county_budget_event(&vote, config.actor_id, ordinal)?;
    let decision = EventDecision::from_body(vote.digest(), DecisionKind::CountyBudgetVote, &vote)?;
    Ok(Some((event, decision)))
}
