//! Private City PD selection over captured beliefs and cash only.
use babylon_graph::capacity::{Candidate, Capacity};
use babylon_graph::dossier::Dossier;
use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::substrate::NodeId;
use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CityPdCase, CityPdCaseStatus, CityPdConfig, CityPdDecision, CityPdDecisionReceipt, CityPdError,
    CityPdIntent, CITY_PD_MAX_ROWS, CITY_PD_SCHEMA_VERSION,
};
use std::collections::{BTreeMap, BTreeSet};

/// The agency's private belief and retained last decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CityPdState {
    pub dossier: Dossier,
    pub cases: Vec<CityPdCase>,
    pub last_decision: Option<CityPdDecisionReceipt>,
}

/// A case's turn among the open cases: `(false, acquired period)` before its first completed
/// visit and `(true, last visit)` after it, so every case never visited comes first, the earliest
/// acquired first.
type Turn = (bool, u64);

/// Choose at most one visit from validated private inputs and captured bindings.
/// The campaign host authenticates the supplied semantic bindings.
///
/// City PD visits the open case it has visited least recently. Cases it has never visited come
/// first, the one acquired earliest first and among those the lowest case identity; then the
/// case whose last completed visit is oldest, and among equals the lowest case identity.
/// `last_visits` holds, for each case a completed visit has read, the period of its last
/// completed visit; the register derives it from its retained attempts. A case that a visit can
/// never close therefore holds City PD for one period of each turn round its open cases, never
/// for good, and a case acquired while others keep arriving is reached before every case
/// acquired after it, whatever its identity.
///
/// # Errors
/// Returns a validation, identity, arithmetic, or capacity error for invalid inputs, and
/// [`CityPdError::InvalidReceipt`] or [`CityPdError::InvalidTiming`] when `last_visits` names a
/// case City PD does not hold or a period no visit on that case could have resolved in.
pub fn decide_city_pd(
    config: &CityPdConfig,
    state: &CityPdState,
    resolver: &StableElementResolver,
    bindings: &[(u64, StableElementKey)],
    last_visits: &BTreeMap<[u8; 32], u64>,
    available: Currency,
    period: u64,
) -> Result<CityPdDecisionReceipt, CityPdError> {
    practice_contract::validate_city_pd_config(config)?;
    let balance = available.micro_units();
    if balance < 0 {
        return Err(CityPdError::NegativeBalance);
    }
    if state.cases.len() > CITY_PD_MAX_ROWS {
        return Err(CityPdError::SizeLimit);
    }
    let bound_nodes = resolve_bindings(config.actor_id, &state.cases, resolver, bindings)?;
    let actor = bound_nodes[&config.actor_id].0;
    if state.dossier.owner() != actor {
        return Err(CityPdError::WrongOwner);
    }
    let mut case_ids = BTreeSet::new();
    // The open case to visit, as (turn, case identity, subject node, subject id).
    let mut next: Option<(Turn, [u8; 32], NodeId, u64)> = None;
    let mut ordered = BTreeMap::new();
    for case in &state.cases {
        practice_contract::validate_city_pd_case(case)?;
        if case.actor_id != config.actor_id {
            return Err(CityPdError::WrongOwner);
        }
        if case.county != config.county {
            return Err(CityPdError::CountyMismatch);
        }
        let handle = bound_nodes[&case.subject_id].0;
        if !state.dossier.knows_node(handle) {
            return Err(CityPdError::UnknownSubject);
        }
        if case.acquired_period > period {
            return Err(CityPdError::InvalidTiming);
        }
        if !case_ids.insert(case.case_id) {
            return Err(CityPdError::DuplicateCase);
        }
        let last_visit = last_visits.get(&case.case_id).copied();
        if last_visit.is_some_and(|visit| visit <= case.acquired_period || visit > period) {
            return Err(CityPdError::InvalidTiming);
        }
        ordered.insert(
            case.case_id,
            (&case.status, case.acquired_period, last_visit),
        );
        if case.status == CityPdCaseStatus::Open {
            let turn = last_visit.map_or((false, case.acquired_period), |visit| (true, visit));
            let candidate = (turn, case.case_id, handle, case.subject_id);
            if next
                .as_ref()
                .is_none_or(|best| (candidate.0, candidate.1) < (best.0, best.1))
            {
                next = Some(candidate);
            }
        }
    }
    if last_visits.keys().any(|id| !case_ids.contains(id)) {
        return Err(CityPdError::InvalidReceipt);
    }
    let digest = practice_contract::city_pd_config_digest(config)?;
    let basis = decision_basis(
        digest,
        config.actor_id,
        period,
        balance,
        &state.dossier,
        resolver,
        &ordered,
    )?;
    let decision = match next {
        None => CityPdDecision::NoCases,
        Some(_) if balance < config.visit_cost_micros => CityPdDecision::NoFunds {
            available_micros: balance,
            required_micros: config.visit_cost_micros,
        },
        Some((_, case_id, target, subject_id)) => selected_intent(
            config,
            &SelectedCase {
                actor,
                target,
                subject_id,
                case_id,
                config_digest: digest,
                basis_digest: basis,
            },
            balance,
            period,
        )?,
    };
    let mut receipt = CityPdDecisionReceipt {
        decision_id: [0; 32],
        campaign_id: config.campaign_id,
        actor_id: config.actor_id,
        period,
        decision_basis_digest: basis,
        decision,
    };
    receipt.decision_id = practice_contract::city_pd_decision_id(&receipt)?;
    Ok(receipt)
}

/// The open case City PD chose to visit, with the node its subject binds to and the digests its
/// intent carries.
struct SelectedCase {
    actor: NodeId,
    target: NodeId,
    subject_id: u64,
    case_id: [u8; 32],
    config_digest: [u8; 32],
    basis_digest: [u8; 32],
}

/// The intent to visit `selected` in the period after `period`, once the agency's capacity
/// funds it from `balance`.
fn selected_intent(
    config: &CityPdConfig,
    selected: &SelectedCase,
    balance: i128,
    period: u64,
) -> Result<CityPdDecision, CityPdError> {
    let resolve_period = period.checked_add(1).ok_or(CityPdError::Arithmetic)?;
    select_target(
        selected.actor,
        selected.target,
        config.visit_cost_micros,
        balance,
    )?;
    let mut intent = CityPdIntent {
        intent_id: [0; 32],
        schema_version: CITY_PD_SCHEMA_VERSION,
        campaign_id: config.campaign_id,
        actor_id: config.actor_id,
        authority_id: config.authority_id,
        config_digest: selected.config_digest,
        decision_basis_digest: selected.basis_digest,
        case_id: selected.case_id,
        subject_id: selected.subject_id,
        source_period: period,
        resolve_period,
        cost_micros: config.visit_cost_micros,
    };
    intent.intent_id = practice_contract::city_pd_intent_id(&intent)?;
    Ok(CityPdDecision::Selected(intent))
}
type BoundNodes = BTreeMap<u64, (NodeId, Vec<u8>)>;

fn resolve_bindings(
    actor_id: u64,
    cases: &[CityPdCase],
    resolver: &StableElementResolver,
    bindings: &[(u64, StableElementKey)],
) -> Result<BoundNodes, CityPdError> {
    if cases.iter().any(|case| case.subject_id == actor_id) {
        return Err(CityPdError::InvalidIdentity);
    }
    let mut relevant = BTreeSet::from([actor_id]);
    relevant.extend(cases.iter().map(|case| case.subject_id));
    let mut bound_nodes = BTreeMap::new();
    let mut handles = BTreeMap::new();
    for (id, key) in bindings {
        if !relevant.contains(id) {
            continue;
        }
        resolver
            .validate_sealed_key(key)
            .map_err(|_| CityPdError::InvalidIdentity)?;
        let StableElementKey::Node { local_name, .. } = key else {
            return Err(CityPdError::InvalidIdentity);
        };
        let handle = resolver
            .node_handle_by_local_name(local_name)
            .map_err(|_| CityPdError::InvalidIdentity)?;
        let bytes = key
            .canonical_bytes()
            .map_err(|_| CityPdError::InvalidIdentity)?;
        if let Some(existing) = bound_nodes.get(id) {
            if existing != &(handle, bytes.clone()) {
                return Err(CityPdError::InvalidIdentity);
            }
        } else {
            if handles.insert(handle, *id).is_some() {
                return Err(CityPdError::InvalidIdentity);
            }
            bound_nodes.insert(*id, (handle, bytes));
        }
    }
    if bound_nodes.len() != relevant.len() {
        return Err(CityPdError::InvalidIdentity);
    }
    Ok(bound_nodes)
}
fn decision_basis(
    digest: [u8; 32],
    actor_id: u64,
    period: u64,
    balance: i128,
    dossier: &Dossier,
    resolver: &StableElementResolver,
    ordered: &BTreeMap<[u8; 32], (&CityPdCaseStatus, u64, Option<u64>)>,
) -> Result<[u8; 32], CityPdError> {
    let mut bytes = b"babylon.city-pd-decision-basis.v4\0".to_vec();
    bytes.extend_from_slice(&digest);
    bytes.extend_from_slice(&actor_id.to_be_bytes());
    bytes.extend_from_slice(&period.to_be_bytes());
    bytes.extend_from_slice(&balance.to_be_bytes());
    let mut scope = BTreeSet::new();
    for node in dossier.scope() {
        let key = resolver
            .node_key(node)
            .map_err(|_| CityPdError::InvalidIdentity)?;
        resolver
            .validate_sealed_key(key)
            .map_err(|_| CityPdError::InvalidIdentity)?;
        scope.insert(
            key.canonical_bytes()
                .map_err(|_| CityPdError::InvalidIdentity)?,
        );
    }
    bytes.extend_from_slice(
        &u32::try_from(scope.len())
            .map_err(|_| CityPdError::SizeLimit)?
            .to_be_bytes(),
    );
    for key in scope {
        bytes.extend_from_slice(
            &u32::try_from(key.len())
                .map_err(|_| CityPdError::SizeLimit)?
                .to_be_bytes(),
        );
        bytes.extend_from_slice(&key);
    }
    bytes.extend_from_slice(
        &u32::try_from(ordered.len())
            .map_err(|_| CityPdError::SizeLimit)?
            .to_be_bytes(),
    );
    // Each case: its identity, its status, the period City PD acquired it, then a presence byte
    // and the period of its last completed visit (zero when no visit has completed on it).
    for (id, (status, acquired_period, last_visit)) in ordered {
        bytes.extend_from_slice(id);
        bytes.push(match *status {
            CityPdCaseStatus::Open => 1,
            CityPdCaseStatus::Closed => 2,
        });
        bytes.extend_from_slice(&acquired_period.to_be_bytes());
        bytes.push(u8::from(last_visit.is_some()));
        bytes.extend_from_slice(&last_visit.unwrap_or(0).to_be_bytes());
    }
    Ok(content_digest::sha256_of(&bytes))
}
fn select_target(
    actor: NodeId,
    target: NodeId,
    cost: i128,
    balance: i128,
) -> Result<(), CityPdError> {
    let instrument = "city-pd-observation";
    let mut capacity = Capacity::new(actor);
    capacity
        .replenish(instrument, Currency::from_micro_units(balance.min(cost)))
        .map_err(|_| CityPdError::Capacity)?;
    let candidate = Candidate {
        actor,
        instrument: instrument.to_owned(),
        mode: "OBSERVE_PUBLIC_ACTIVITY".to_owned(),
        target,
        expected_yield: 1.0,
        cost: Currency::from_micro_units(cost),
    };
    let allocations = capacity
        .allocate(&[candidate])
        .map_err(|_| CityPdError::Capacity)?;
    if allocations
        .funded
        .first()
        .is_none_or(|allocation| allocation.candidate.target != target)
    {
        return Err(CityPdError::Capacity);
    }
    Ok(())
}
