//! The landlords' acts of one period for the record (ADR430): one act a landlord that filed, evicted, answered a
//! strike or lost its rents to its lender, read from the organization's reading of the county's landlords; and one
//! act of the county's home lenders, where they gave notice, foreclosed or put owners out (ADR431).

use babylon_practice_contract::{
    CausalEvent, DecisionKind, EventDecision, EventError, LandlordPeriodBody, LenderPeriodBody,
    PeriodEventsError,
};

use crate::material_world::MaterialWorldRegister;

/// The landlords' acts of the period and the bodies they name.
#[derive(Debug, Default)]
pub(crate) struct HomesPeriodEvents {
    pub(crate) events: Vec<CausalEvent>,
    pub(crate) decisions: Vec<EventDecision>,
}

/// The acts of the period `next` closed, from `ordinal`. Nothing where the campaign captured no landlords.
///
/// # Errors
/// The event schema's refusal, or an ordinal past its range.
pub fn homes_period_events(
    opening: &MaterialWorldRegister,
    next: &MaterialWorldRegister,
    ordinal: u32,
) -> Result<HomesPeriodEvents, PeriodEventsError> {
    let mut filed = HomesPeriodEvents::default();
    let (Some(config), Some(state)) = (next.organizer_config(), next.organizer_state()) else {
        return Ok(filed);
    };
    let mut ordinals = ordinal..;
    for landlord in &state.landlords {
        let held = opening.organizer_state().and_then(|before| {
            before
                .landlords
                .iter()
                .find(|row| row.landlord == landlord.landlord)
        });
        let body = LandlordPeriodBody {
            period: next.completed_tick(),
            label: config
                .county_landlords
                .iter()
                .find(|row| row.landlord == landlord.landlord)
                .map_or_else(String::new, |row| row.label.clone()),
            landlord: landlord.clone(),
            taken_by_lender: landlord.receiver && !held.is_some_and(|row| row.receiver),
        };
        if body.writes().is_empty() {
            continue;
        }
        let ordinal = ordinals.next().ok_or(EventError::Arithmetic)?;
        filed.events.extend(body.event(ordinal)?);
        filed.decisions.push(EventDecision::from_body(
            body.digest(),
            DecisionKind::LandlordDecision,
            &body,
        )?);
    }
    if let (Some(lender), Some(known)) = (&state.lender, &config.county_lender) {
        let body = LenderPeriodBody {
            period: next.completed_tick(),
            label: known.label.clone(),
            lender: lender.clone(),
        };
        if !body.writes().is_empty() {
            let ordinal = ordinals.next().ok_or(EventError::Arithmetic)?;
            filed.events.extend(body.event(ordinal)?);
            filed.decisions.push(EventDecision::from_body(
                body.digest(),
                DecisionKind::LandlordDecision,
                &body,
            )?);
        }
    }
    Ok(filed)
}
