//! The county's events of public debt in one period (ADR362 R8): its payment at a short opening, with a skipped
//! payment and an unpaid force as that payment's outcomes, and its choice of order at the end of the period.
//! Each is read from the county's debt book in the register the period opened from and the one it closed in.

use babylon_material_circuit::{
    CircuitAccounting, DebtBook, DebtClaim, DebtMemory, DebtOrder, MaterialCircuitState,
    PublicDebtTerms,
};
use babylon_practice_contract::{
    CausalEvent, CountyDebtChoiceBody, CountyDebtFundingBody, CountyDebtOrder, CountyDebtReadings,
    DecisionKind, EventDecision, EventError, PerceivedThreat, PeriodEventsError,
};

use crate::material_world::state_tree_turn;
use crate::material_world::{CityPdRegister, MaterialWorldRegister};

/// The county's events of the period and the bodies they name.
#[derive(Debug, Default)]
pub struct CountyDebtPeriodEvents {
    pub events: Vec<CausalEvent>,
    pub decisions: Vec<EventDecision>,
}

fn book_of(state: &MaterialCircuitState, account: [u8; 32]) -> Option<&DebtBook> {
    let CircuitAccounting::Monetary(money) = &state.accounting else {
        return None;
    };
    money
        .financial
        .debt_books
        .iter()
        .find(|book| book.account.as_bytes() == account)
}

const fn order(order: DebtOrder) -> CountyDebtOrder {
    match order {
        DebtOrder::Creditors => CountyDebtOrder::Creditors,
        DebtOrder::Force => CountyDebtOrder::Force,
    }
}

fn sum(book: &DebtBook, part: impl Fn(&DebtClaim) -> i128) -> i128 {
    book.claims.iter().map(part).sum()
}

/// The county's events of the period `next` closed, from `ordinal`, under the debt `terms`. Nothing where the
/// world keeps no county book.
///
/// # Errors
/// The event schema's refusal, or `InputMismatch` where City PD's force cannot be budgeted.
pub fn county_debt_period_events(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    terms: &PublicDebtTerms,
    ordinal: u32,
) -> Result<CountyDebtPeriodEvents, PeriodEventsError> {
    let mut filed = CountyDebtPeriodEvents::default();
    let (Some(county), Some(pd)) = (next.county_review(), next.city_pd()) else {
        return Ok(filed);
    };
    let config = county.config();
    let account = config.public_account_id;
    let (Some(before), Some(after)) = (
        book_of(opening.state(), account),
        book_of(next.state(), account),
    ) else {
        return Ok(filed);
    };
    let actor = config.actor_id;
    let funding = funding_body(opening, next, pd, (before, after), terms)?;
    let paid_events =
        babylon_practice_contract::county_debt_funding_events(&funding, actor, ordinal)?;
    if !paid_events.is_empty() {
        filed.decisions.push(EventDecision::from_body(
            funding.digest(),
            DecisionKind::CountyDebtDecision,
            &funding,
        )?);
        filed.events.extend(paid_events);
    }
    // Where a row of the county's law set the order at the session, the county made no choice of its own
    // (ADR364, design D.6): the row's own event says so.
    let opens = next
        .completed_tick()
        .checked_add(1)
        .ok_or(EventError::Arithmetic)?;
    let ordered = crate::material_world::county_law::order_in_force(
        county.state().government.as_ref(),
        opens,
    )
    .map_err(|_| EventError::InputMismatch)?;
    if ordered.is_some() {
        return Ok(filed);
    }
    let Some(choice) = choice_body(next, pd, before, after)? else {
        return Ok(filed);
    };
    let next_ordinal = u32::try_from(filed.events.len())
        .ok()
        .and_then(|count| ordinal.checked_add(count))
        .ok_or(EventError::Arithmetic)?;
    filed
        .events
        .push(babylon_practice_contract::county_debt_choice_event(
            &choice,
            actor,
            next_ordinal,
        )?);
    filed.decisions.push(EventDecision::from_body(
        choice.digest(),
        DecisionKind::CountyDebtDecision,
        &choice,
    )?);
    Ok(filed)
}

/// The county's payment at this period's opening, from its book before and after.
fn funding_body(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    pd: &CityPdRegister,
    (before, after): (&DebtBook, &DebtBook),
    terms: &PublicDebtTerms,
) -> Result<CountyDebtFundingBody, PeriodEventsError> {
    let period = next.completed_tick();
    let due = sum(before, |c| c.due.micro_units() + c.arrears.micro_units());
    let arrears_after = sum(after, |c| c.arrears.micro_units());
    let paid = (sum(before, |c| c.arrears.micro_units()) + sum(before, |c| c.due.micro_units())
        - arrears_after)
        .clamp(0, due);
    let share = after.force_share();
    let budget = state_tree_turn::force_budget_paid(&pd.config, pd.paid_share(next.state()))
        .map_err(|_| EventError::InputMismatch)?;
    let full = state_tree_turn::force_budget_paid(&pd.config, None)
        .map_err(|_| EventError::InputMismatch)?;
    let held_before = opening
        .city_pd()
        .and_then(|register| register.state_tree.as_ref());
    let lapsed = held_before.map_or_else(Vec::new, |record| {
        record
            .holding
            .iter()
            .filter(|node| {
                !pd.state_tree
                    .as_ref()
                    .is_some_and(|now| now.holding.contains(node))
            })
            .map(|node| node.as_str().to_owned())
            .collect()
    });
    let (force_paid, force_asked) = share.unwrap_or((0, 0));
    Ok(CountyDebtFundingBody {
        period,
        protects: order(before.protects),
        service_due_micros: due,
        service_paid_micros: paid,
        arrears_micros: arrears_after,
        rate_before_bps: before.rate_bps,
        rate_after_bps: after.rate_bps,
        base_rate_bps: terms.base_rate_bps,
        step_bps: terms.step_bps,
        highest_rate_bps: terms.highest_rate_bps,
        skips_in_year: after.skips_in_year(),
        force_asked_micros: force_asked,
        force_paid_micros: force_paid,
        force_hours_asked: full.hours,
        force_hours_paid: budget.hours,
        lapsed_nodes: lapsed,
    })
}

/// The county's choice at the session that closed the period, where it owed then.
fn choice_body(
    next: &MaterialWorldRegister,
    pd: &CityPdRegister,
    before: &DebtBook,
    after: &DebtBook,
) -> Result<Option<CountyDebtChoiceBody>, PeriodEventsError> {
    let period = next.completed_tick();
    let arrears_after = sum(after, |c| c.arrears.micro_units());
    // The choice: the county chose at the session of this period's end wherever it owed then.
    let Some(memory) = after.memory else {
        return Ok(None);
    };
    let owed = after
        .owed()
        .map_err(|_| EventError::Arithmetic)?
        .micro_units();
    if owed == 0 {
        return Ok(None);
    }
    let threat = PerceivedThreat::from_city_pd(&pd.state.cases, pd.known_members(), period);
    let readings = |m: &DebtMemory| CountyDebtReadings {
        threat: m.threat,
        skips: m.skips,
        arrears_micros: m.arrears.micro_units(),
    };
    let now = CountyDebtReadings {
        threat: [
            threat.open_cases,
            threat.known_members,
            threat.public_acts_last_13,
        ],
        skips: after.skips_in_year(),
        arrears_micros: arrears_after,
    };
    // The memory before this session; a change of order wrote `now` into it.
    let then = before.memory.as_ref().map(readings);
    debug_assert!(then.is_some() || readings(&memory) == now);
    Ok(Some(CountyDebtChoiceBody::new(
        period,
        owed,
        then,
        now,
        order(before.protects),
        order(after.protects),
    )))
}
