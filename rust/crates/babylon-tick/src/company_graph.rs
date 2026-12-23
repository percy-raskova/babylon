//! Stable company carrier and the integer fields shared by national graph seeding and the native bridge.
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::content_digest;
use babylon_material_circuit::{CompanyId, Employer};
use babylon_practice_contract::EventActor;

pub const EVIDENCE_RULE: &str = "company/portfolio-evidence";
pub const DEFER_WEIGHT: &str = "organization/defer-weight";
pub const REPLACEMENT_WEIGHT: &str = "organization/replacement-weight";
pub const MODEST_WEIGHT: &str = "organization/modest-weight";
pub const LARGER_WEIGHT: &str = "organization/larger-weight";
pub const EVIDENCE_PERIOD: &str = "organization/evidence-period";
pub const SELECTED_PORTFOLIO: &str = "organization/selected-portfolio";
pub const SELECTION_PERIOD: &str = "organization/selection-period";
pub const FIELDS: [&str; 7] = [
    DEFER_WEIGHT,
    REPLACEMENT_WEIGHT,
    MODEST_WEIGHT,
    LARGER_WEIGHT,
    EVIDENCE_PERIOD,
    SELECTED_PORTFOLIO,
    SELECTION_PERIOD,
];

#[must_use]
pub fn company_key(scope: &str, company: CompanyId) -> StableElementKey {
    StableElementKey::Node {
        scenario: scope.to_owned(),
        local_name: format!("company-{}", content_digest::base32(&company.as_bytes())),
    }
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
