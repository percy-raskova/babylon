//! Private City PD selection over captured beliefs and cash only.
use babylon_bsl::probability::{self, Mass};
use babylon_graph::capacity::{Candidate, Capacity};
use babylon_graph::dossier::Dossier;
use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::substrate::NodeId;
use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use babylon_kernel::replay::{RngDomain, RngSeedContext};
use babylon_kernel::rng::KernelRng;
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CityPdActMass, CityPdCase, CityPdCaseStatus, CityPdConfig, CityPdDecision,
    CityPdDecisionReceipt, CityPdError, CityPdIntent, CityPdRecordedOdds, CityPdRoll,
    CITY_PD_MAX_ROWS, CITY_PD_SCHEMA_VERSION, CITY_PD_WAIT_ACT,
};
use std::collections::{BTreeMap, BTreeSet};

/// The agency's private belief and retained last decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CityPdState {
    pub dossier: Dossier,
    pub cases: Vec<CityPdCase>,
    pub last_decision: Option<CityPdDecisionReceipt>,
}

/// The keyed stream City PD's visit roll draws from (Amendment AJ; AN A4).
pub const CITY_PD_VISIT_ROLL_DOMAIN: &str = "city-pd/visit-roll";

/// A roll on recorded odds: the odds the host recorded between periods and the one keyed draw.
#[derive(Debug, Clone, Copy)]
pub struct CityPdRollInput<'a> {
    pub odds: &'a CityPdRecordedOdds,
    pub draw: u64,
}

/// City PD's one draw for `period`, keyed by the campaign's seed, the period, the stream and the
/// agency's configuration digest. A replay draws it again.
///
/// # Errors
/// [`CityPdError::Codec`] when the configuration cannot be digested or the key refused.
pub fn city_pd_visit_draw(
    rng: RngSeedContext<'_>,
    config: &CityPdConfig,
    period: u64,
) -> Result<u64, CityPdError> {
    let domain = RngDomain::try_from(CITY_PD_VISIT_ROLL_DOMAIN).map_err(|_| CityPdError::Codec)?;
    let carrier = practice_contract::city_pd_config_digest(config)?;
    let mut stream = KernelRng::for_carrier(rng.session, rng.seed, period, &domain, &carrier)
        .map_err(|_| CityPdError::Codec)?;
    Ok(stream.next_u64())
}

/// What a roll on recorded odds came to.
enum Rolled {
    Wait(CityPdRoll),
    /// Visit this workplace (subject id).
    Visit(u64, CityPdRoll),
    /// None of the recorded acts carries mass any more: the rotation decides.
    Nothing,
}

/// Roll on `input` over the acts still open in `period` (A1: an act no longer open has no
/// chance; a case opened after the odds were read is not on this menu).
fn roll_on_odds(
    config: &CityPdConfig,
    input: CityPdRollInput<'_>,
    open: &BTreeSet<u64>,
    period: u64,
) -> Result<Rolled, CityPdError> {
    let odds = input.odds;
    practice_contract::validate_city_pd_recorded_odds(odds)?;
    if odds.actor_id != config.actor_id || odds.source_period.checked_add(1) != Some(period) {
        return Err(CityPdError::InvalidTiming);
    }
    let visits: BTreeMap<String, u64> = open
        .iter()
        .map(|subject| (practice_contract::city_pd_visit_act(*subject), *subject))
        .collect();
    let acts: Vec<CityPdActMass> = odds
        .acts
        .iter()
        .filter(|act| act.act == CITY_PD_WAIT_ACT || visits.contains_key(&act.act))
        .cloned()
        .collect();
    // When every visit the model weighed has closed since it read the file, it weighed nothing
    // still open: the rotation decides, so cases opened since are not left waiting on a stale
    // record. A zero mass on a visit still open is the model's answer and stands.
    let weighed_open_visit = acts.iter().any(|act| act.act != CITY_PD_WAIT_ACT);
    if !weighed_open_visit || acts.iter().all(|act| act.mass_nanounits == 0) {
        return Ok(Rolled::Nothing);
    }
    let masses: Vec<Mass> = acts
        .iter()
        .map(|act| Mass::from_nanounits(act.mass_nanounits))
        .collect();
    let tickets = probability::allocate_tickets(&masses).map_err(|_| CityPdError::Arithmetic)?;
    let index =
        probability::selected_branch(&tickets, input.draw).map_err(|_| CityPdError::Arithmetic)?;
    let selected = acts[index].act.clone();
    let roll = CityPdRoll {
        source_period: odds.source_period,
        record_sha256: odds.record_sha256,
        acts,
        draw: input.draw,
        selected,
    };
    Ok(match visits.get(&roll.selected) {
        Some(subject) => Rolled::Visit(*subject, roll),
        None => Rolled::Wait(roll),
    })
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
    let turn = CityPdTurn {
        last_visits,
        available,
        period,
    };
    decide_city_pd_rolled(config, state, resolver, bindings, turn, None)
}

/// What City PD decides with: the periods of its last visits, its cash, and the period.
#[derive(Debug, Clone, Copy)]
pub struct CityPdTurn<'a> {
    pub last_visits: &'a BTreeMap<[u8; 32], u64>,
    pub available: Currency,
    pub period: u64,
}

/// [`decide_city_pd`], and with `roll` the visit is rolled on recorded odds (Amendment AN):
/// the rotation still decides when no case is open, when there is no money, or when none of
/// the recorded acts is still open.
///
/// # Errors
/// As [`decide_city_pd`]; [`CityPdError::InvalidTiming`] for odds of another actor or period.
pub fn decide_city_pd_rolled(
    config: &CityPdConfig,
    state: &CityPdState,
    resolver: &StableElementResolver,
    bindings: &[(u64, StableElementKey)],
    turn: CityPdTurn<'_>,
    roll: Option<CityPdRollInput<'_>>,
) -> Result<CityPdDecisionReceipt, CityPdError> {
    practice_contract::validate_city_pd_config(config)?;
    let balance = turn.available.micro_units();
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
    let scan = scan_cases(config, state, &bound_nodes, turn)?;
    let digest = practice_contract::city_pd_config_digest(config)?;
    let basis = decision_basis(
        digest,
        config.actor_id,
        turn.period,
        balance,
        &state.dossier,
        resolver,
        &scan.ordered,
    )?;
    let selected = |case_id: [u8; 32], target: NodeId, subject_id: u64| {
        selected_intent(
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
            turn.period,
        )
    };
    let (decision, roll) = match (scan.next, roll) {
        (None, _) => (CityPdDecision::NoCases, None),
        (Some(_), _) if balance < config.visit_cost_micros => (
            CityPdDecision::NoFunds {
                available_micros: balance,
                required_micros: config.visit_cost_micros,
            },
            None,
        ),
        (Some((_, case_id, target, subject_id)), None) => {
            (selected(case_id, target, subject_id)?, None)
        }
        (Some((_, case_id, target, subject_id)), Some(input)) => {
            let subjects: BTreeSet<u64> = scan.open.keys().copied().collect();
            match roll_on_odds(config, input, &subjects, turn.period)? {
                Rolled::Nothing => (selected(case_id, target, subject_id)?, None),
                Rolled::Wait(roll) => (CityPdDecision::Waited, Some(roll)),
                Rolled::Visit(subject, roll) => {
                    let (_, case, target) = scan.open[&subject];
                    (selected(case, target, subject)?, Some(roll))
                }
            }
        }
    };
    let mut receipt = CityPdDecisionReceipt {
        decision_id: [0; 32],
        campaign_id: config.campaign_id,
        actor_id: config.actor_id,
        period: turn.period,
        decision_basis_digest: basis,
        decision,
        roll,
    };
    receipt.decision_id = practice_contract::city_pd_decision_id(&receipt)?;
    Ok(receipt)
}

/// The rotation's next case, every open case, and each case's status and visit history for the
/// decision basis.
struct CaseScan<'a> {
    /// The open case to visit, as (turn, case identity, subject node, subject id).
    next: Option<(Turn, [u8; 32], NodeId, u64)>,
    /// Each workplace with an open case, and the case the rotation would visit there: what a
    /// roll may pick.
    open: BTreeMap<u64, (Turn, [u8; 32], NodeId)>,
    ordered: BTreeMap<[u8; 32], (&'a CityPdCaseStatus, u64, Option<u64>)>,
}

fn scan_cases<'a>(
    config: &CityPdConfig,
    state: &'a CityPdState,
    bound_nodes: &BoundNodes,
    turn: CityPdTurn<'_>,
) -> Result<CaseScan<'a>, CityPdError> {
    let period = turn.period;
    let mut case_ids = BTreeSet::new();
    let mut scan = CaseScan {
        next: None,
        open: BTreeMap::new(),
        ordered: BTreeMap::new(),
    };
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
        let last_visit = turn.last_visits.get(&case.case_id).copied();
        if last_visit.is_some_and(|visit| visit <= case.acquired_period || visit > period) {
            return Err(CityPdError::InvalidTiming);
        }
        scan.ordered.insert(
            case.case_id,
            (&case.status, case.acquired_period, last_visit),
        );
        if case.status == CityPdCaseStatus::Open {
            let rank = last_visit.map_or((false, case.acquired_period), |visit| (true, visit));
            let entry = scan
                .open
                .entry(case.subject_id)
                .or_insert((rank, case.case_id, handle));
            if (rank, case.case_id) < (entry.0, entry.1) {
                *entry = (rank, case.case_id, handle);
            }
            let candidate = (rank, case.case_id, handle, case.subject_id);
            if scan
                .next
                .as_ref()
                .is_none_or(|best| (candidate.0, candidate.1) < (best.0, best.1))
            {
                scan.next = Some(candidate);
            }
        }
    }
    if turn.last_visits.keys().any(|id| !case_ids.contains(id)) {
        return Err(CityPdError::InvalidReceipt);
    }
    Ok(scan)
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
