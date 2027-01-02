//! What the engine measures for the jails and prisons (ADR450): the hours of public work paid for where each stands, the
//! hours people there put into the street (ADR491), and the hours the organization sent there.
//!
//! Each jail and prison is a `PRISON` node. The rules (`content/scenarios/national/prisons.bsl`) keep who is held, who
//! is organized and how an uprising goes; the engine decides none of it. A county's jail is paid for in its own county,
//! and a state prison across its state, so that is where each is measured. The hours of the first close stay on the
//! node beside those of the last, so that a rule can read how much of what was paid for then still is.
use crate::material_staffing::{self, MaterialStaffingError, StaffingEffectContext};
use crate::material_world::{county_law, MaterialWorldRegister};
use crate::street;
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::structural_verbs::EffectExecutor;
use babylon_bsl::write_log::CollectingWriteLog;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::PublicTransferTreatment;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, MaterialCircuitState, MaterialCircuitTransition, SiteId,
};
use babylon_practice_contract::{
    LawJurisdiction, OrganizerPeriodJournal, OrganizerPrisonHours, StreetPolicing,
};
use std::collections::{BTreeMap, BTreeSet};

/// The native composition's governed rule identity: what the engine measures.
pub const EVIDENCE_RULE: &str = "control-ratio/measured";
/// The node type of a jail or a prison.
pub const PRISON: &str = "PRISON";
/// The number that names it, from 1.
pub const CODE: &str = "prison/code";
/// [`JAIL`] or [`STATE_PRISON`].
pub const KIND: &str = "prison/kind";
/// The five-digit code of the county it stands in.
pub const COUNTY: &str = "prison/county";
/// A county's jail.
pub const JAIL: u64 = 1;
/// A state prison.
pub const STATE_PRISON: u64 = 2;
/// The hours of public work paid for in the last closed period, where the prison is paid for.
pub const PUBLIC_HOURS: &str = "prison/public-hours";
/// Those of the first closed period.
pub const PUBLIC_HOURS_OPEN: &str = "prison/public-hours-open";
/// The hours people there put into the street over the last closed period (ADR491).
pub const STREET_HOURS: &str = "prison/street-hours";
/// Those that go with the arrests the jail opened with.
pub const STREET_HOURS_OPEN: &str = "prison/street-hours-open";
/// How the police there go after the street (ADR492): 0 where no law says, so as at the opening; 1 by sweeps; 2 only
/// for reported thefts; 3 not to jail.
pub const POLICING: &str = "prison/policing";
/// The hours that the organization's members gave to study with the people held, in the last period.
pub const STUDY_HOURS: &str = "prison/study-hours";
/// The hours they gave to the families outside.
pub const FAMILY_HOURS: &str = "prison/family-hours";
/// On the account of a county's people who live in no household, where a jail stands there: that county. The Census
/// counted the people held there among them (ADR493).
pub const HELD_COUNTY: &str = "household/held-county";
/// On the accounts of those of a state's other counties, where the State holds prisons: that state.
pub const HELD_STATE: &str = "household/held-state";
/// The fields that only the engine writes.
pub const ENGINE_FIELDS: [&str; 7] = [
    PUBLIC_HOURS,
    PUBLIC_HOURS_OPEN,
    STREET_HOURS,
    STREET_HOURS_OPEN,
    POLICING,
    STUDY_HOURS,
    FAMILY_HOURS,
];

/// A jail's or a prison's stable node.
#[must_use]
pub fn prison_key(scope: &str, code: u64) -> StableElementKey {
    StableElementKey::Node {
        scenario: scope.to_owned(),
        local_name: format!("prison-{code}"),
    }
}

/// A prison whose node or measures failed validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrisonError {
    /// A field of the node with this code does not read or write.
    Field(MaterialStaffingError),
    /// A measure does not fit its integer, or the period's receipts do not add up.
    Measure,
    Audit(ContractError),
}

/// Where a prison is paid for: its county, or the whole of its state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Payer {
    County(u64),
    State(u64),
}

impl Payer {
    const fn of(kind: u64, county: u64) -> Self {
        if kind == JAIL {
            Self::County(county)
        } else {
            Self::State(county / 1_000)
        }
    }

    const fn holds(self, county: u64) -> bool {
        match self {
            Self::County(code) => code == county,
            Self::State(code) => code == county / 1_000,
        }
    }
}

/// The code of a county of the country; none for a place abroad or a dependency.
fn county_of(location: EconomicLocation) -> Option<u64> {
    match location {
        EconomicLocation::County(county) => county.geoid().as_str().parse().ok(),
        _ => None,
    }
}

/// The hours the organization's members gave in the period, by prison: to study, and to families.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct HoursGiven(BTreeMap<u64, (u64, u64)>);

impl HoursGiven {
    /// The hours of the last period the organizer's journal holds: a rule reads them in the period after next, as a
    /// letter from inside comes a period late.
    fn read(journal: Option<&OrganizerPeriodJournal>) -> Self {
        let mut given = Self::default();
        let Some(meeting) = journal
            .and_then(OrganizerPeriodJournal::latest)
            .and_then(|last| last.meeting.as_ref())
        else {
            return given;
        };
        for contacts in &meeting.member_contacts {
            let Some(work) = contacts.at_prison else {
                continue;
            };
            let hours = contacts.hours_given().unwrap_or(u64::MAX);
            let (study, families) = given.0.entry(work.prison.into()).or_default();
            let sum = match work.to {
                OrganizerPrisonHours::Study => study,
                OrganizerPrisonHours::Families => families,
            };
            *sum = sum.saturating_add(hours);
        }
        given
    }
}

/// The public hours of each payer, from a closed period's receipts.
fn public_hours(
    payers: &BTreeSet<Payer>,
    opening: &MaterialCircuitState,
    transition: &MaterialCircuitTransition,
) -> Option<BTreeMap<Payer, u64>> {
    let mut places: BTreeMap<Payer, u64> = payers.iter().map(|payer| (*payer, 0)).collect();
    let public = public_sites(opening);
    for row in &transition.labor_use {
        if let Some(counties) = public.get(&row.site_id) {
            for (payer, hours) in &mut places {
                if counties.iter().any(|county| payer.holds(*county)) {
                    *hours = hours.checked_add(row.funded_hours)?;
                }
            }
        }
    }
    Some(places)
}

/// The hours the people of each payer's places put into the street over the closed period, and the hours that go with
/// the arrests its jail opened with. In the first period the rules of the street had nothing to read yet, so the
/// second stands for both. None where the country has no street economy.
fn street_hours(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    payer: Payer,
    first: bool,
) -> Result<(u64, u64), PrisonError> {
    let (mut hours, mut known) = (0_u64, 0_u64);
    for node in graph.nodes(street::STREET) {
        let read = |field| {
            material_staffing::read_stock(graph, node, field, &context).map_err(PrisonError::Field)
        };
        if payer.holds(read(street::COUNTY)?) {
            let opened = read(street::HOURS_KNOWN)?;
            let worked = if first { opened } else { read(street::HOURS)? };
            hours = hours.checked_add(worked).ok_or(PrisonError::Measure)?;
            known = known.checked_add(opened).ok_or(PrisonError::Measure)?;
        }
    }
    Ok((hours, known))
}

/// The code of the policy the police of the payer's county go by as the next period opens (ADR492), by the law that
/// stood as this one opened: a new row reaches them a period after the county's session. A state's prisons are sent
/// people by the counties' jails and hold no policy of their own.
fn policing(opening: &MaterialWorldRegister, payer: Payer) -> Result<u64, PrisonError> {
    let government = opening
        .county_review()
        .and_then(|review| review.state().government.as_ref());
    let (Payer::County(county), Some(government)) = (payer, government) else {
        return Ok(0);
    };
    let code: [u8; 5] = format!("{county:05}")
        .into_bytes()
        .try_into()
        .map_err(|_| PrisonError::Measure)?;
    let next = opening
        .completed_tick()
        .checked_add(2)
        .ok_or(PrisonError::Measure)?;
    Ok(
        match county_law::policing_in_force(government, LawJurisdiction::Place(code), next)
            .map_err(|_| PrisonError::Measure)?
        {
            None => 0,
            Some(StreetPolicing::Sweeps) => 1,
            Some(StreetPolicing::ReportedThefts) => 2,
            Some(StreetPolicing::NoJail) => 3,
        },
    )
}

/// The workplaces that public money runs, each with the counties whose public accounts grant its running costs.
fn public_sites(opening: &MaterialCircuitState) -> BTreeMap<SiteId, BTreeSet<u64>> {
    let CircuitAccounting::Monetary(economy) = &opening.accounting else {
        return BTreeMap::new();
    };
    let counties: BTreeMap<_, _> = economy
        .financial
        .locations
        .iter()
        .filter_map(|row| Some((row.account, county_of(row.location)?)))
        .collect();
    let mut sites: BTreeMap<SiteId, BTreeSet<u64>> = BTreeMap::new();
    for row in &economy.financial.public_allocations {
        let runs = matches!(
            row.treatment,
            PublicTransferTreatment::ProviderOperatingGrant
                | PublicTransferTreatment::AgencyPayroll
        );
        let county = counties.get(&AccountId::Public(row.public_account));
        if let (true, AccountId::Site(site), Some(county)) = (runs, row.recipient, county) {
            sites.entry(site).or_default().insert(*county);
        }
    }
    sites
}

/// Write what the engine measured of a closed period on every prison's node, through the observed executor that BSL
/// uses. A world without a prison writes nothing.
pub(crate) fn publish(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    opening: &MaterialWorldRegister,
    transition: &MaterialCircuitTransition,
) -> Result<Vec<AuditReceipt>, PrisonError> {
    let nodes: Vec<NodeId> = graph.nodes(PRISON);
    if nodes.is_empty() {
        return Ok(Vec::new());
    }
    let mut prisons = Vec::with_capacity(nodes.len());
    for node in nodes {
        let read = |field| {
            material_staffing::read_stock(&*graph, node, field, &context)
                .map_err(PrisonError::Field)
        };
        prisons.push((
            node,
            read(CODE)?,
            Payer::of(read(KIND)?, read(COUNTY)?),
            read(PUBLIC_HOURS_OPEN)?,
        ));
    }
    let payers = prisons.iter().map(|row| row.2).collect();
    let given = HoursGiven::read(opening.organizer_journal());
    let public = public_hours(&payers, opening.state(), transition).ok_or(PrisonError::Measure)?;
    let mut writes = Vec::new();
    let first = opening.completed_tick() == 0;
    for (node, code, payer, hours_open) in prisons {
        let paid = public.get(&payer).copied().unwrap_or_default();
        let (street, street_open) = street_hours(&*graph, context, payer, first)?;
        let (study, families) = given.0.get(&code).copied().unwrap_or_default();
        for (field, value) in [
            (PUBLIC_HOURS, paid),
            (
                PUBLIC_HOURS_OPEN,
                if hours_open == 0 { paid } else { hours_open },
            ),
            (STREET_HOURS, street),
            (STREET_HOURS_OPEN, street_open),
            (POLICING, policing(opening, payer)?),
            (STUDY_HOURS, study),
            (FAMILY_HOURS, families),
        ] {
            writes.push(
                material_staffing::typed_write(node, field, value).map_err(PrisonError::Field)?,
            );
        }
    }
    let mut log = CollectingWriteLog::new();
    {
        let mut executor =
            EffectExecutor::observed(context.types, context.enums, EVIDENCE_RULE, &mut log);
        for write in &writes {
            executor
                .apply_pending_write(write, graph)
                .map_err(|error| PrisonError::Field(error.into()))?;
        }
    }
    let contract = RuleContract {
        rule_id: EVIDENCE_RULE.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    causal_contract::reduce_audit_receipts(&contract, &[], &log.records).map_err(PrisonError::Audit)
}
