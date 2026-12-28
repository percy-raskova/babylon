//! The county's three events of public debt (ADR362 R8, ADR340): its choice of order when short, a payment it
//! skipped, and City PD's force it left unpaid.
//!
//! The choice is an act of the county administration at its session, caused by the decision body this module
//! writes: its menu, both readings then and now, the rule, the act it chose, and its odds (the ranking's top act
//! at 100 per cent while no pinned model answers, Amendment AN). A short opening is an act of the county, its
//! payment in its order, caused by a body with the service due and paid, the rate before and after with its
//! formula, and the force asked and paid with its paid hours and the nodes the State's tree let lapse; the skip
//! and the unpaid force are that act's outcomes.

use serde::{Deserialize, Serialize};

use crate::{CausalEvent, EventActor, EventCause, EventCost, EventError, EventKind, EventTarget};

/// What a skipped payment writes.
pub const PUBLIC_DEBT_SKIP: &str = "public_debt_skip";
/// What an underpaid force writes.
pub const FORCE_UNPAID: &str = "agency_payroll_unpaid";
/// What the county's choice writes.
pub const COUNTY_DEBT_ORDER: &str = "county_debt_order";
/// What the county's payment in its order writes.
pub const COUNTY_DEBT_PAYMENT: &str = "public_debt_service";

/// The rule of the county's choice (ADR362 R6), as the page shows it.
pub const COUNTY_DEBT_RULE: &str = "Protect City PD's force when City PD's documented threat has grown since the county's last change of order and its creditors' pressure has not; protect its creditors when their pressure has grown and the threat has not; otherwise wait. A set of readings has grown when none is lower and one is higher.";

/// Which claim a short county pays first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountyDebtOrder {
    Creditors,
    Force,
}

/// An act of the county's menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountyDebtAct {
    ProtectCreditors,
    ProtectForce,
    Wait,
}

/// The county's readings: City PD's documented threat (open cases, known members, public acts documented in the
/// last 13 periods) and its creditors' pressure (skips in the last 13 periods, arrears).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyDebtReadings {
    pub threat: [u64; 3],
    pub skips: u32,
    #[serde(with = "crate::state_opponent_decimal")]
    pub arrears_micros: i128,
}

impl CountyDebtReadings {
    fn pressure(&self) -> [i128; 2] {
        [i128::from(self.skips), self.arrears_micros]
    }
}

/// The chance of one act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyDebtOdds {
    pub act: CountyDebtAct,
    pub per_cent: u8,
}

/// What the county decided its order from at the end of `period`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyDebtChoiceBody {
    pub period: u64,
    /// What it owes, principal, arrears and interest charged.
    #[serde(with = "crate::state_opponent_decimal")]
    pub owed_micros: i128,
    pub menu: Vec<CountyDebtAct>,
    /// The readings at its last change of order, or none before its first session while owing.
    pub then: Option<CountyDebtReadings>,
    pub now: CountyDebtReadings,
    pub threat_grew: bool,
    pub pressure_grew: bool,
    pub rule: String,
    pub before: CountyDebtOrder,
    pub chosen: CountyDebtAct,
    /// The order of the next period.
    pub next: CountyDebtOrder,
    pub odds: Vec<CountyDebtOdds>,
}

fn grown<T: PartialOrd>(now: &[T], then: &[T]) -> bool {
    now.iter().zip(then).all(|(a, b)| a >= b) && now.iter().zip(then).any(|(a, b)| a > b)
}

impl CountyDebtChoiceBody {
    /// The body of a choice that kept or changed `before` to `next`.
    #[must_use]
    pub fn new(
        period: u64,
        owed_micros: i128,
        then: Option<CountyDebtReadings>,
        now: CountyDebtReadings,
        before: CountyDebtOrder,
        next: CountyDebtOrder,
    ) -> Self {
        let (threat_grew, pressure_grew) = then.map_or((false, false), |then| {
            (
                grown(&now.threat, &then.threat),
                grown(&now.pressure(), &then.pressure()),
            )
        });
        let chosen = match (before == next, next) {
            (true, _) => CountyDebtAct::Wait,
            (false, CountyDebtOrder::Force) => CountyDebtAct::ProtectForce,
            (false, CountyDebtOrder::Creditors) => CountyDebtAct::ProtectCreditors,
        };
        Self {
            period,
            owed_micros,
            menu: vec![
                CountyDebtAct::ProtectCreditors,
                CountyDebtAct::ProtectForce,
                CountyDebtAct::Wait,
            ],
            then,
            now,
            threat_grew,
            pressure_grew,
            rule: COUNTY_DEBT_RULE.to_owned(),
            before,
            chosen,
            next,
            odds: vec![CountyDebtOdds {
                act: chosen,
                per_cent: 100,
            }],
        }
    }

    /// The decision's digest: the body's JSON under its domain.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        digest_of(b"babylon.county-debt-choice.v1\0", self)
    }
}

/// What the county paid at a short opening of `period`, in its order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyDebtFundingBody {
    pub period: u64,
    pub protects: CountyDebtOrder,
    #[serde(with = "crate::state_opponent_decimal")]
    pub service_due_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub service_paid_micros: i128,
    /// The arrears after the payment.
    #[serde(with = "crate::state_opponent_decimal")]
    pub arrears_micros: i128,
    pub rate_before_bps: u32,
    pub rate_after_bps: u32,
    pub base_rate_bps: u32,
    pub step_bps: u32,
    pub highest_rate_bps: u32,
    /// Skips among the last 13 periods, this one included.
    pub skips_in_year: u32,
    #[serde(with = "crate::state_opponent_decimal")]
    pub force_asked_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub force_paid_micros: i128,
    pub force_hours_asked: u64,
    pub force_hours_paid: u64,
    /// The State's tree nodes that lapsed at the close, by slug.
    pub lapsed_nodes: Vec<String>,
}

impl CountyDebtFundingBody {
    /// Whether the service due was not paid in full.
    #[must_use]
    pub const fn skipped(&self) -> bool {
        self.service_paid_micros < self.service_due_micros
    }

    /// Whether the force was paid less than it asked.
    #[must_use]
    pub const fn force_unpaid(&self) -> bool {
        self.force_paid_micros < self.force_asked_micros
    }

    /// The rate's formula with its numbers.
    #[must_use]
    pub fn formula(&self) -> String {
        let raw = u64::from(self.base_rate_bps)
            + u64::from(self.step_bps) * u64::from(self.skips_in_year);
        format!(
            "rate = min(base + step x skips in the last 13 periods, highest) = min({} + {} x {} = {}, {}) = {} basis points a year (was {})",
            self.base_rate_bps,
            self.step_bps,
            self.skips_in_year,
            raw,
            self.highest_rate_bps,
            self.rate_after_bps,
            self.rate_before_bps
        )
    }

    /// The decision's digest: the body's JSON under its domain.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        digest_of(b"babylon.county-debt-funding.v1\0", self)
    }
}

fn digest_of<T: Serialize>(domain: &[u8], body: &T) -> [u8; 32] {
    let mut preimage = domain.to_vec();
    preimage.extend_from_slice(
        &serde_json::to_vec(body).expect("a county debt body has no map key and no fallible field"),
    );
    babylon_kernel::content_digest::sha256_of(&preimage)
}

fn act(actor: u64, period: u64, ordinal: u32, digest: [u8; 32], writes: &str) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::StateApparatus(actor)),
        cell: None,
        practice: None,
        target: Some(EventTarget::Actor(EventActor::StateApparatus(actor))),
        site: None,
        causes: vec![EventCause::Decision(digest)],
        draws: vec![],
        writes: vec![writes.to_owned()],
        cost: EventCost::default(),
        period,
        ordinal,
    }
}

/// The county's choice as an act of its administration `actor`, at `ordinal`.
///
/// # Errors
/// The event schema's refusal.
pub fn county_debt_choice_event(
    body: &CountyDebtChoiceBody,
    actor: u64,
    ordinal: u32,
) -> Result<CausalEvent, EventError> {
    let event = act(
        actor,
        body.period,
        ordinal,
        body.digest(),
        COUNTY_DEBT_ORDER,
    );
    crate::event::validate_shape(&event)?;
    Ok(event)
}

/// A short opening's events from `ordinal`: the county's payment in its order, then a skip and an unpaid force as
/// its outcomes, each where it happened. Nothing where the county paid both claims in full.
///
/// # Errors
/// The event schema's refusal; `Arithmetic` when the ordinals run out.
pub fn county_debt_funding_events(
    body: &CountyDebtFundingBody,
    actor: u64,
    ordinal: u32,
) -> Result<Vec<CausalEvent>, EventError> {
    if !body.skipped() && !body.force_unpaid() {
        return Ok(vec![]);
    }
    let paid = act(
        actor,
        body.period,
        ordinal,
        body.digest(),
        COUNTY_DEBT_PAYMENT,
    );
    crate::event::validate_shape(&paid)?;
    let cause = paid.event_id();
    let mut events = vec![paid];
    for (happened, writes) in [
        (body.skipped(), PUBLIC_DEBT_SKIP),
        (body.force_unpaid(), FORCE_UNPAID),
    ] {
        if !happened {
            continue;
        }
        let next = u32::try_from(events.len())
            .ok()
            .and_then(|count| ordinal.checked_add(count))
            .ok_or(EventError::Arithmetic)?;
        let outcome = CausalEvent {
            kind: EventKind::Outcome,
            actor: None,
            cell: None,
            practice: None,
            target: None,
            site: None,
            causes: vec![EventCause::Event(cause)],
            draws: vec![],
            writes: vec![writes.to_owned()],
            cost: EventCost::default(),
            period: body.period,
            ordinal: next,
        };
        crate::event::validate_shape(&outcome)?;
        events.push(outcome);
    }
    Ok(events)
}

/// Public allocations settled at one close. Spending limits and sums set
/// aside by the county session describe a different period.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyPayments {
    pub period: u64,
    /// All priority-zero budget rows, including the force. Interest is separate.
    #[serde(with = "crate::state_opponent_decimal")]
    pub first_paid_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub first_cut_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub relief_paid_micros: i128,
    /// Unused grant money paid back to the national fund.
    #[serde(with = "crate::state_opponent_decimal")]
    pub federal_returned_micros: i128,
    /// State grant money sent to other budgets after this account keeps its own share.
    #[serde(with = "crate::state_opponent_decimal")]
    pub state_returned_micros: i128,
    /// This account's share of unused grants from other budgets in the state.
    #[serde(with = "crate::state_opponent_decimal")]
    pub state_received_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub force_asked_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub force_paid_micros: i128,
    pub force_hours: Option<CountyForceHours>,
}

/// The time the force could use after both the appropriation and the
/// workplace's wage payments. A visit is a separate expense.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyForceHours {
    pub full: u64,
    pub paid: u64,
    pub office_limited: bool,
}

/// The county's ledger for the period (ADR362 R8): receipts, what it owes, bonds sold and to how many businesses,
/// interest due and paid, its rate, skips and room, City PD's force asked and paid, and its order for the next
/// period with the readings behind it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyDebtLedger {
    /// What the county received in the period that closed: the taxes and payouts its budget follows.
    #[serde(with = "crate::state_opponent_decimal")]
    pub receipts_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub principal_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub arrears_micros: i128,
    /// Interest charged at this opening, due at the next.
    #[serde(with = "crate::state_opponent_decimal")]
    pub interest_charged_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub sold_micros: i128,
    pub lenders: u32,
    #[serde(with = "crate::state_opponent_decimal")]
    pub service_due_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub service_paid_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub repaid_micros: i128,
    pub rate_bps: u32,
    pub skips_in_year: u32,
    /// The bound's periods of receipts.
    pub bound_periods: u32,
    #[serde(with = "crate::state_opponent_decimal")]
    pub bound_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub room_micros: i128,
    /// Absent at founding and in a view without the closed period's receipts.
    pub payments: Option<CountyPayments>,
    pub protects_next: CountyDebtOrder,
    pub reasons: String,
}

fn dollars_words(micros: i128) -> String {
    let whole = micros / 1_000_000;
    format!("${whole}")
}

/// The readings behind the county's order, compared as the county compares them: each that changed since its
/// last change of order, by set.
#[must_use]
pub fn county_debt_reasons(then: Option<&CountyDebtReadings>, now: &CountyDebtReadings) -> String {
    let Some(then) = then else {
        return "no readings remembered yet: the county remembers them at its first session while owing"
            .to_owned();
    };
    let names = ["open cases", "known members", "documented public acts"];
    let threat: Vec<String> = names
        .iter()
        .zip(then.threat.iter().zip(now.threat))
        .filter(|(_, (was, is))| **was != *is)
        .map(|(name, (was, is))| format!("{name} {was} to {is}"))
        .collect();
    let mut pressure = Vec::new();
    if then.skips != now.skips {
        pressure.push(format!("skips {} to {}", then.skips, now.skips));
    }
    if then.arrears_micros != now.arrears_micros {
        pressure.push(format!(
            "arrears {} to {}",
            dollars_words(then.arrears_micros),
            dollars_words(now.arrears_micros)
        ));
    }
    let part = |grew: bool, name: &str, verb: &str, changes: &[String]| {
        if grew {
            format!("{name} {verb}: {}", changes.join(", "))
        } else if changes.is_empty() {
            format!(
                "{name} did not {}",
                if verb == "grew" { "grow" } else { verb }
            )
        } else {
            format!("{name} did not grow ({})", changes.join(", "))
        }
    };
    let threat_grew = grown(&now.threat, &then.threat);
    let pressure_grew = grown(&now.pressure(), &then.pressure());
    let first = part(threat_grew, "threat", "grew", &threat);
    let second = if pressure_grew {
        part(true, "creditors' pressure", "grew", &pressure)
    } else if pressure.is_empty() {
        "creditors' pressure did not".to_owned()
    } else {
        part(false, "creditors' pressure", "grew", &pressure)
    };
    format!("{first}; {second}")
}

#[cfg(test)]
#[path = "county_debt_tests.rs"]
mod tests;
