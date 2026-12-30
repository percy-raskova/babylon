//! A business moving pay by a step, as a causal event (PF4, PER-385, ADR340).
//!
//! When `employers_move_pay` is on, a business that lost money cuts its rate
//! of an hour by one step if enough seekers would take its people's places,
//! and a business that could not fill its hours raises it by one step. Each
//! move is a business act. A cut is filed as the capital strike practice,
//! the business's own move against its workers' pay; a raise files no
//! practice. Like the State's acts, a business act files in no cell of the
//! player's grid.

use babylon_kernel::content_digest;
use babylon_material_circuit::{PayStepCause, PayStepReceipt};
use babylon_practice_contract::{
    ActEvents, CausalEvent, EventActor, EventCause, EventCost, EventError, EventKind,
    EventPractice, EventTarget, PracticeId, EMPLOYER_RAISED_PAY,
};

/// Domain of the content digest that names a pay step decision.
pub const PAY_STEP_DECISION_DOMAIN_BYTES: &[u8] = b"babylon.pay-step-decision.v1";

/// The digest of a pay step's decision: the closed period, the workplace, its
/// unit, the old and new rates in micros and the cause, under
/// [`PAY_STEP_DECISION_DOMAIN_BYTES`], all big-endian after a zero separator.
#[must_use]
pub fn pay_step_decision_digest(receipt: &PayStepReceipt) -> [u8; 32] {
    let mut bytes = Vec::from(PAY_STEP_DECISION_DOMAIN_BYTES);
    bytes.push(0);
    bytes.extend_from_slice(&receipt.period.to_be_bytes());
    bytes.extend_from_slice(&receipt.site_id.as_bytes());
    bytes.extend_from_slice(&receipt.unit_id.as_bytes());
    bytes.extend_from_slice(&receipt.old_rate.micro_units().to_be_bytes());
    bytes.extend_from_slice(&receipt.new_rate.micro_units().to_be_bytes());
    bytes.push(match receipt.cause {
        PayStepCause::Cut => 0,
        PayStepCause::Raise => 1,
    });
    content_digest::sha256_of(&bytes)
}

/// The business act a pay step records and the new rate it wrote.
///
/// The act's actor is `employer`, who answers for the workplace (ADR420 R1). It is
/// done to that workplace and unit, its one cause is the
/// [`pay_step_decision_digest`], and it spends nothing. It takes
/// `ordinal` in the closed period; the outcome takes the next ordinal in the
/// same period.
///
/// # Errors
///
/// Returns [`EventError::Arithmetic`] when `ordinal` is the last one.
pub fn pay_step_events(
    receipt: &PayStepReceipt,
    employer: EventActor,
    ordinal: u32,
) -> Result<ActEvents, EventError> {
    let (practice, writes) = match receipt.cause {
        PayStepCause::Cut => (
            Some(EventPractice::Practice(PracticeId::CapitalStrike)),
            vec![],
        ),
        PayStepCause::Raise => (None, vec![EMPLOYER_RAISED_PAY.to_owned()]),
    };
    let act = CausalEvent {
        kind: EventKind::Act,
        actor: Some(employer),
        cell: None,
        practice,
        target: Some(EventTarget::Workplace {
            site_id: receipt.site_id.as_bytes(),
            unit_id: receipt.unit_id.as_bytes(),
        }),
        site: None,
        causes: vec![EventCause::Decision(pay_step_decision_digest(receipt))],
        draws: vec![],
        writes,
        cost: EventCost::default(),
        period: receipt.period,
        ordinal,
    };
    let outcome = CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes: vec![EventCause::Event(act.event_id())],
        draws: vec![],
        writes: vec![format!(
            "business/pay-step/{:?}/{}->{}",
            receipt.cause,
            receipt.old_rate.micro_units(),
            receipt.new_rate.micro_units()
        )],
        cost: EventCost::default(),
        period: receipt.period,
        ordinal: ordinal.checked_add(1).ok_or(EventError::Arithmetic)?,
    };
    Ok(ActEvents {
        act,
        outcome: Some(outcome),
    })
}

#[cfg(test)]
mod tests {
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{SiteId, UnitId};
    use babylon_practice_contract::EventLog;

    use super::*;

    fn receipt(cause: PayStepCause) -> PayStepReceipt {
        PayStepReceipt {
            period: 4,
            site_id: SiteId::from_bytes([3; 32]),
            unit_id: UnitId::from_bytes([5; 32]),
            old_rate: Currency::from_micro_units(20_000_000),
            new_rate: Currency::from_micro_units(19_500_000),
            cause,
        }
    }

    const EMPLOYER: EventActor = EventActor::Organization(41);

    #[test]
    fn a_cut_is_a_capital_strike_act_and_a_raise_files_no_practice() {
        let cut = pay_step_events(&receipt(PayStepCause::Cut), EMPLOYER, 0).expect("ordinals fit");
        assert_eq!(
            cut.act.practice,
            Some(EventPractice::Practice(PracticeId::CapitalStrike))
        );
        assert_eq!(cut.act.actor, Some(EMPLOYER));
        let raise =
            pay_step_events(&receipt(PayStepCause::Raise), EMPLOYER, 0).expect("ordinals fit");
        assert_eq!(raise.act.practice, None);
        assert_eq!(raise.act.writes, ["business/raised-pay"]);
        assert_eq!(cut.act.writes, [""; 0]);
        assert_ne!(
            cut.act.causes, raise.act.causes,
            "the cause is part of the decision"
        );
    }

    #[test]
    fn a_pay_step_joins_the_record_act_then_outcome() {
        let events =
            pay_step_events(&receipt(PayStepCause::Cut), EMPLOYER, 6).expect("ordinals fit");
        let outcome = events.outcome.expect("a pay step writes a rate");
        assert_eq!(
            outcome.writes,
            vec!["business/pay-step/Cut/20000000->19500000"]
        );
        let mut log = EventLog::new();
        log.append(events.act).expect("the act is valid");
        log.append(outcome).expect("the outcome follows its act");
        assert_eq!(
            pay_step_events(&receipt(PayStepCause::Cut), EMPLOYER, u32::MAX).err(),
            Some(EventError::Arithmetic)
        );
    }
}
