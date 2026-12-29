//! Stable company carrier and the integer fields shared by national graph seeding and the native bridge.
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::content_digest;
use babylon_material_circuit::{CompanyId, Employer};
use babylon_practice_contract::EventActor;

pub const EVIDENCE_RULE: &str = "company/portfolio-evidence";
/// What money costs the company for one period, in millionths: written at the close, read by its script.
pub const MONEY_COST: &str = "organization/money-cost";
/// The closed period the evidence is of.
pub const EVIDENCE_PERIOD: &str = "organization/evidence-period";
/// The least rate of profit, in millionths of a period, at which the company puts money in: its script's order.
pub const LEAST_RATE: &str = "organization/least-rate";
/// The period the script gave its order in.
pub const ORDER_PERIOD: &str = "organization/order-period";
pub const FIELDS: [&str; 4] = [MONEY_COST, EVIDENCE_PERIOD, LEAST_RATE, ORDER_PERIOD];

/// The stopped plants that would pay and asked the company for money at the last close (ADR464).
pub const RESTART_PLANTS: &str = "organization/restart-plants";
/// What they asked together, in whole dollars. The company holds it back at the next close before it pays its
/// shareholders.
pub const RESTART_DOLLARS: &str = "organization/restart-dollars";
/// The two, on every company of a world whose companies hold money back.
pub const RESTART_FIELDS: [&str; 2] = [RESTART_PLANTS, RESTART_DOLLARS];

#[must_use]
pub fn company_key(scope: &str, company: CompanyId) -> StableElementKey {
    StableElementKey::Node {
        scenario: scope.to_owned(),
        local_name: format!("company-{}", content_digest::base32(&company.as_bytes())),
    }
}

/// A stored whole number, if it is one that a real holds exactly.
#[must_use]
pub fn whole_number(value: f64) -> Option<u64> {
    (value.fract() == 0.0 && (0.0..=9.0e15).contains(&value)).then(|| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "checked above to be a whole number in the exact range of a real"
        )]
        let whole = value as u64;
        whole
    })
}

/// The actor that answers for a workplace (ADR420 R1), in the scenario `scope`: the company that owns it, an
/// organization like any other, or the workplace's own owners where no company does.
///
/// None where the company's key gives no id.
#[must_use]
pub fn employer_actor(scope: &str, employer: Employer) -> Option<EventActor> {
    match employer {
        Employer::Company(company) => company_key(scope, company)
            .actor_id()
            .map(EventActor::Organization),
        Employer::Owners(site) => Some(EventActor::Business(site.as_bytes())),
    }
}

#[cfg(test)]
#[test]
fn company_carriers_fit_graph_symbols_and_preserve_the_full_digest() {
    let scope = "economy/national-world";
    let first = company_key(scope, CompanyId::from_bytes([0; 32]));
    let mut last_bit = [0u8; 32];
    last_bit[31] = 1;
    let second = company_key(scope, CompanyId::from_bytes(last_bit));
    let all_ones = company_key(scope, CompanyId::from_bytes([255; 32]));
    for key in [&first, &second, &all_ones] {
        let bytes = key.canonical_bytes().expect("valid graph seed symbol");
        assert_eq!(
            StableElementKey::from_canonical_bytes(&bytes).as_ref(),
            Ok(key)
        );
    }
    let StableElementKey::Node { local_name, .. } = second else {
        unreachable!()
    };
    assert_eq!(local_name, format!("company-{}q", "a".repeat(51)));
    assert_ne!(first, all_ones);
}
