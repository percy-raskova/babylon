//! One period of the county review: the session after the organizer's practice, the roster rolled
//! forward, and the lines and hours written into the closed state.

use babylon_graph::stable_element::StableElementResolver;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, HouseholdTimeAccounting, MaterialCatalog,
    MaterialCircuitState, PublicAccountId, PublicTransferTreatment,
};
use babylon_practice_contract::{
    CountyGovernment, CountyGovernmentTerms, CountyPeriodFacts, CountyReviewConfig,
    CountyReviewState, GroupPeriodFacts, OrganizerChoice, OrganizerOutcome,
    OrganizerPeriodJournalEntries, PositionKey, Roster, SessionOutcome, SessionRecord,
};

use super::county_government;
use super::county_review::{CountyLaborFacts, CountyReviewRegisterError};
use super::{MaterialWorldError, PreparedMaterialWorld};

/// What one period of the county leaves: the state to keep and the session, if one was held.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct HeldPeriod {
    pub(super) next: CountyReviewState,
    pub(super) session: Option<SessionOutcome>,
}

/// Runs the county's period on the closed, detached world: the session, then the county's
/// government where the campaign captured the Commission's `government` terms (ADR364), then its
/// law on the body as the government's step left it, and last the seats the organization holds,
/// written into its election book after the county's state.
///
/// It starts from the section as the period opened, so a second call on the same candidate reads
/// the same facts and writes the same bytes: the hours it charged, a session's and the votes', are
/// left out of the free hours it reads.
pub(crate) fn resolve(
    candidate: &mut PreparedMaterialWorld,
    catalog: &MaterialCatalog,
    resolver: &StableElementResolver,
    government: Option<&CountyGovernmentTerms>,
) -> Result<(), MaterialWorldError> {
    let opening = candidate
        .county_review_opening()
        .cloned()
        .ok_or(CountyReviewRegisterError::Economy)?;
    let labor = candidate
        .county_labor_facts()
        .cloned()
        .ok_or(CountyReviewRegisterError::Economy)?;
    let register = candidate.register();
    let period = register.completed_tick();
    let facts = period_facts(opening.config(), &labor, register.state(), period)?;
    // The county's relief pays each unit at the price its law holds in force this period, where
    // that is above the unit price (ADR364; the Director's ruling of 19 December 2026). Without
    // such a row this is the configuration as captured.
    let config = super::county_law::relief_config(
        opening.config(),
        opening.state().government.as_ref(),
        period,
    )?;
    let contact = review_contact(
        register
            .organizer_journal()
            .and_then(|journal| journal.latest()),
        period,
    )?;
    let held = hold_period(&config, opening.state(), &facts, contact)?;
    let session = held
        .session
        .as_ref()
        .map_or(&[][..], |outcome| outcome.hour_charges.as_slice());
    let organizer = register.organizer_config().zip(register.organizer_state());
    let governed = county_government::hold_government(
        government,
        &config,
        opening.state(),
        &facts,
        session,
        &county_government::campaign_filings(government, organizer, period),
        &county_government::campaign_slates(
            government,
            opening.config(),
            &opening.state().roster,
            organizer,
            period,
        )?,
        || county_government::county_pay(opening.config(), &labor, register.state()),
    )?;
    // The county's law follows its seats: a bill moved last period is voted on the body as it now
    // stands, after any seating, and the one this period moved waits for the next (ADR364, design
    // D.3).
    let kept = super::county_law::hold_law(
        government,
        governed.government,
        super::county_law::period_motion(
            register.organizer_config(),
            register
                .organizer_journal()
                .and_then(|journal| journal.latest()),
            period,
        ),
        period,
    )?;
    // The seats the organization holds after the period are its election book's (F.3 step 13),
    // read from the government the county keeps.
    let seated = county_government::held_seats(government, kept.as_ref(), organizer)
        .zip(register.organizer_config().cloned())
        .zip(register.organizer_journal().cloned());
    let next = CountyReviewState {
        government: kept,
        ..held.next
    };
    candidate.set_county_review(
        catalog,
        next,
        held.session.as_ref(),
        &governed.votes,
        resolver,
    )?;
    if let Some(((state, config), journal)) = seated {
        candidate.set_organizer(catalog, config, state, journal, resolver)?;
    }
    Ok(())
}

/// The period's facts: the labor facts of the close, and the county's money and its households'
/// free hours from the closed state.
///
/// Free hours are a group's contribution hours of the period less the hours already given to
/// anyone but the county, so the county's own charge is never counted against itself. A group with
/// no time receipt has none.
pub(super) fn period_facts(
    config: &CountyReviewConfig,
    labor: &CountyLaborFacts,
    state: &MaterialCircuitState,
    period: u64,
) -> Result<CountyPeriodFacts, MaterialWorldError> {
    use CountyReviewRegisterError as E;
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(E::Economy.into());
    };
    let HouseholdTimeAccounting::Modeled(time) = &economy.household_time else {
        return Err(E::Economy.into());
    };
    let account = PublicAccountId::from_bytes(config.public_account_id);
    let budget = economy
        .financial
        .public_budgets
        .iter()
        .find(|budget| budget.public_account == account)
        .ok_or(E::PublicAccount)?;
    let cash = economy
        .book
        .cash(AccountId::Public(account))
        .map_err(|_| E::PublicAccount)?;
    let mut first_class = 0_i128;
    for row in &economy.financial.public_allocations {
        if row.public_account == account
            && row.treatment != PublicTransferTreatment::HouseholdIncomeSupport
        {
            first_class = first_class
                .checked_add(row.amount_per_period.micro_units())
                .ok_or(E::Arithmetic)?;
        }
    }
    let mut groups = Vec::with_capacity(labor.groups.len());
    for (group, configured) in labor.groups.iter().zip(&config.groups) {
        let principal = FinalDemandPrincipalId::from_bytes(configured.group_id);
        let available = time
            .receipts
            .iter()
            .filter(|row| row.principal_id == principal && row.period == period)
            .try_fold(0_u64, |total, row| {
                total.checked_add(row.contribution_available_hours)
            })
            .ok_or(E::Arithmetic)?;
        let given = time
            .contributions
            .iter()
            .filter(|row| {
                row.contribution.principal_id == principal
                    && row.period == period
                    && row.contribution.actor_id != config.actor_id
            })
            .try_fold(0_u64, |total, row| {
                total.checked_add(row.contribution.hours)
            })
            .ok_or(E::Arithmetic)?;
        groups.push(GroupPeriodFacts {
            group: group.group,
            taxed_wages_micros: group.taxed_wages_micros,
            wage_tax_collected_micros: group.wage_tax_collected_micros,
            ownership_income_micros: group.ownership_income_micros,
            support_income_micros: group.support_income_micros,
            aid_income_micros: group.aid_income_micros,
            free_hours: available.checked_sub(given).ok_or(E::Arithmetic)?,
            closing_households: group.closing_households,
        });
    }
    Ok(CountyPeriodFacts {
        period,
        crews: labor.crews.clone(),
        groups,
        moves: labor.moves.clone(),
        cash_micros: cash.micro_units(),
        cash_floor_micros: budget.cash_floor.micro_units(),
        spending_limit_micros: labor.spending_limit_micros,
        first_class_micros: first_class,
    })
}

/// The position the organizer reached this period, if the journal holds a review contact.
pub(super) fn review_contact(
    entries: Option<&OrganizerPeriodJournalEntries>,
    period: u64,
) -> Result<Option<PositionKey>, MaterialWorldError> {
    let entries = entries.ok_or(CountyReviewRegisterError::Contact)?;
    if entries.period != period {
        return Err(CountyReviewRegisterError::Contact.into());
    }
    let mut contacts = entries
        .receipts
        .iter()
        .filter(|receipt| receipt.outcome == OrganizerOutcome::ReviewContactMade);
    let contact = match contacts.next() {
        None => None,
        Some(receipt) => match receipt.choice {
            OrganizerChoice::ReviewContact(key) => Some(key),
            _ => return Err(CountyReviewRegisterError::Contact.into()),
        },
    };
    if contacts.next().is_some() {
        return Err(CountyReviewRegisterError::Contact.into());
    }
    Ok(contact)
}

/// The state to keep after a close, under the schema its roster and facts ask for: the moves schema
/// when people work away or the close moved some, else the schema whose bytes never changed.
fn kept(
    roster: Roster,
    facts: &CountyPeriodFacts,
    last_session: Option<SessionRecord>,
    government: Option<CountyGovernment>,
) -> CountyReviewState {
    CountyReviewState {
        schema_version: babylon_practice_contract::county_review_state_schema(&roster, Some(facts)),
        roster,
        last_facts: Some(facts.clone()),
        last_session,
        government,
    }
}

/// The county's period on its own: before the first session only the roster moves; from the first
/// session on the session is held on the roster as it stood, and the roster it leaves moves.
/// Both keep the facts. A period with no session keeps the last session as it was, and every
/// period keeps the government as it was: the government's own step follows.
pub(super) fn hold_period(
    config: &CountyReviewConfig,
    state: &CountyReviewState,
    facts: &CountyPeriodFacts,
    contact: Option<PositionKey>,
) -> Result<HeldPeriod, MaterialWorldError> {
    if facts.period < config.first_session_period {
        if contact.is_some() {
            return Err(CountyReviewRegisterError::Contact.into());
        }
        return Ok(HeldPeriod {
            next: kept(
                babylon_practice_contract::roll_forward(config, &state.roster, facts)?,
                facts,
                state.last_session.clone(),
                state.government.clone(),
            ),
            session: None,
        });
    }
    let outcome = babylon_practice_contract::hold_session(config, &state.roster, facts, contact)?;
    let roster = babylon_practice_contract::roll_forward(config, &outcome.roster, facts)?;
    Ok(HeldPeriod {
        next: kept(
            roster,
            facts,
            Some(outcome.record.clone()),
            state.government.clone(),
        ),
        session: Some(outcome),
    })
}
