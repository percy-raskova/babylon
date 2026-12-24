//! The capital reading (ADR396): each period, the hours the workplaces that make goods worked, used up,
//! gave back through wages and hold as machines and stock are summed into the graph's `CAPITAL_BODY` nodes.
//!
//! Four sums stand there: the world, the country, everything outside the country's counties, and the
//! county the game is played in. The rate of profit, the composition of capital and the jobs machines
//! took are not written here: `economics/rate-of-profit` works them out from these sums, so a rule of the
//! game, and no native code, says what the rate of profit is.
//!
//! Every figure is hours of work, never money, from the recorded-labor ledger the class layer carries
//! (`crate::class_wage_hours`): the same fold that reads what each household's wages brought back. The
//! definitions are those of `crate::profit_rate`: living labour L is the hours of production, maintenance and
//! installation; constant capital used up, c, the hours in the inputs and the machine wear of production; v
//! the hours in what reached households paid with wages, shared to the workplaces by the wages each paid; and
//! K the hours a workplace holds at the close as machines, installations in progress and stock. A merchant's
//! hours only hand goods on (Capital III, chapter 17), so a workplace that makes nothing is left out.
//!
//! The hours machines took over are the hours the period's batches would have needed at the opening's
//! technique beyond the hours they needed at the technique in use (PER-388): zero until a business has
//! mechanized.
//!
//! The step runs only when the graph carries `CAPITAL_BODY` nodes. The sums are held in whole hours, the
//! part of an hour dropped, because the world's micro-hours of one period pass 2^53.

use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext, StaffingNodeBinding,
};
use crate::material_world::PlaceMoves;
use crate::profit_rate::{self, Holders, ProfitRateError};
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::evaluator::{EvalCode, EvalError};
use babylon_bsl::identity_codec::{self, IdentityCodecError, StableBslValue};
use babylon_bsl::structural_verbs::{
    EffectExecutor, PendingWrite, UpdateOp, WriteOperand, WriteTarget,
};
use babylon_bsl::types::{BslType, FieldKind};
use babylon_bsl::write_log::{CollectingWriteLog, WriteRecord};
use babylon_graph::substrate::{GraphError, GraphSubstrate, NodeId};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    technique, AdjustmentReceipt, MaterialCatalog, MaterialCircuitTransition, ProcessId, SiteId,
    StaffingMemberReceipt,
};
use babylon_recorded_labor::{Book, LaborEdge, PeriodView, MICROS_PER_HOUR};
use std::collections::BTreeMap;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// The native composition's governed rule identity.
pub const CAPITAL_READING_ID: &str = "capital/reading";

/// One producing workplace's period, in micro-hours, or the sum of several.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SiteCapital {
    /// L: hours worked in production, maintenance and installation.
    pub worked: u128,
    /// c: the hours of the inputs and the machine wear production used up.
    pub used: u128,
    /// v: the hours in what its wages brought back to its workers.
    pub paid: u128,
    /// K: the hours it holds at the close as machines, installations in progress and stock.
    pub advanced: u128,
    /// The hours its workers were on the clock, working or idle.
    pub attended: u128,
    /// The hours its batches would have needed at the opening's technique beyond those they needed.
    pub replaced: u128,
    /// Workplaces that worked, paid or held anything.
    pub workplaces: u64,
    /// Of them, those that make their goods past the opening's technique.
    pub mechanized: u64,
}

fn sum(total: &mut u128, amount: u128) -> Result<(), ProfitRateError> {
    *total = total
        .checked_add(amount)
        .ok_or(ProfitRateError::Arithmetic)?;
    Ok(())
}

impl SiteCapital {
    fn add(&mut self, other: &Self) -> Result<(), ProfitRateError> {
        for (total, amount) in [
            (&mut self.worked, other.worked),
            (&mut self.used, other.used),
            (&mut self.paid, other.paid),
            (&mut self.advanced, other.advanced),
            (&mut self.attended, other.attended),
            (&mut self.replaced, other.replaced),
        ] {
            sum(total, amount)?;
        }
        for (total, amount) in [
            (&mut self.workplaces, other.workplaces),
            (&mut self.mechanized, other.mechanized),
        ] {
            *total = total
                .checked_add(amount)
                .ok_or(ProfitRateError::Arithmetic)?;
        }
        Ok(())
    }
}

/// Every producing workplace's hours of the period `view`, from its fold's moves (`edges`) and closing
/// book. `commanded` is every hour that came back through wages this period, shared to the employers by
/// the wages each paid; the part of employers that make nothing is left out with them.
///
/// # Errors
/// Refuses hours posted to an unknown process or holder, a wage below zero, a step without a range, and
/// a sum past its range.
pub fn read_sites(
    catalog: &MaterialCatalog,
    view: &PeriodView<'_>,
    transition: &MaterialCircuitTransition,
    edges: &[LaborEdge],
    closing: &Book,
    commanded: u128,
) -> Result<BTreeMap<SiteId, SiteCapital>, ProfitRateError> {
    let process_sites: BTreeMap<ProcessId, SiteId> = catalog
        .process_outputs
        .iter()
        .map(|output| (output.process_id, output.site_id))
        .collect();
    let mut sites: BTreeMap<SiteId, SiteCapital> = process_sites
        .values()
        .map(|site| (*site, SiteCapital::default()))
        .collect();
    for (site, flow) in profit_rate::flows(edges, &process_sites)? {
        if let Some(row) = sites.get_mut(&site) {
            row.worked = flow.living;
            row.used = flow.constant;
        }
    }
    let (wages, all_wages) = profit_rate::wages_by_site(&transition.wage_accruals)?;
    let (paid, _others) = profit_rate::share_out(commanded, &wages, all_wages)?;
    for (site, hours) in paid {
        if let Some(row) = sites.get_mut(&site) {
            row.paid = hours;
        }
    }
    for (site, hours) in profit_rate::held(closing, &Holders::of(view.after), &process_sites)? {
        if let Some(row) = sites.get_mut(&site) {
            row.advanced = hours;
        }
    }
    for receipt in &transition.member_labor_use {
        if let Some(row) = sites.get_mut(&receipt.site_id) {
            sum(&mut row.attended, micro_hours(receipt.attended_hours)?)?;
        }
    }
    read_replaced(catalog, view, &mut sites)?;
    for row in sites.values_mut() {
        if (row.worked, row.paid, row.advanced, row.attended) != (0, 0, 0, 0) {
            row.workplaces = 1;
        }
    }
    sites.retain(|_, row| row.workplaces > 0);
    Ok(sites)
}

fn micro_hours(hours: u64) -> Result<u128, ProfitRateError> {
    u128::from(hours)
        .checked_mul(MICROS_PER_HOUR)
        .ok_or(ProfitRateError::Arithmetic)
}

/// The hours machines took over: each batch's hours at the opening's technique less its hours at the step its
/// process stood at as the period opened, which is the step it was made at.
fn read_replaced(
    catalog: &MaterialCatalog,
    view: &PeriodView<'_>,
    sites: &mut BTreeMap<SiteId, SiteCapital>,
) -> Result<(), ProfitRateError> {
    let steps = &view.before.capacity_reservations.equipment.techniques;
    if steps.iter().all(|row| row.step == 0) {
        return Ok(());
    }
    for receipt in view.receipts.production {
        let process = receipt.process_id;
        let Ok(index) = steps.binary_search_by_key(&process, |row| row.process_id) else {
            continue;
        };
        if steps[index].step == 0 {
            continue;
        }
        let rows = &catalog.labor_coefficients;
        let Ok(opening) = rows.binary_search_by_key(&process, |row| row.process_id) else {
            continue;
        };
        let now = technique::labour(catalog, view.before, process)
            .map_err(|_| ProfitRateError::UnknownProcess(process))?
            .ok_or(ProfitRateError::UnknownProcess(process))?;
        let saved = rows[opening]
            .quantity_per_batch
            .checked_sub(now.quantity_per_batch)
            .and_then(|hours| hours.checked_mul(receipt.produced_batches))
            .ok_or(ProfitRateError::Arithmetic)?;
        if let Some(row) = sites.get_mut(&receipt.site_id) {
            sum(&mut row.replaced, micro_hours(saved)?)?;
            row.mechanized = 1;
        }
    }
    Ok(())
}

/// The rows the reading needs, borrowed from one closed period.
#[derive(Clone, Copy, Debug)]
pub struct CapitalReceipts<'a> {
    /// Every producing workplace's hours (`read_sites`).
    pub sites: &'a BTreeMap<SiteId, SiteCapital>,
    pub staffing_members: &'a [StaffingMemberReceipt],
    /// The moves between places end people elsewhere than `staffing_members` closes them.
    pub adjustments: &'a [AdjustmentReceipt],
}

/// Closed refusals of the capital reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapitalReadingError {
    /// A field the reading writes or reads is undeclared or has another type.
    FieldDeclaration(&'static str),
    /// A body's county could not be read.
    Node(MaterialStaffingError),
    Graph(GraphError),
    StoredValue(IdentityCodecError),
    /// The reading names a workplace no staffing binding owns.
    UnknownWorkplace(SiteId),
    /// A workplace's people live in more than one place, so it stands in none.
    Unplaced(SiteId),
    /// A body carries no readable scope.
    Scope(NodeId),
    /// The hours of the workplaces could not be summed.
    Hours(Box<ProfitRateError>),
    /// A sum leaves its exact range.
    Arithmetic,
    Effect {
        code: Option<EvalCode>,
        message: String,
    },
    Audit(ContractError),
}

fn hours_refused(error: ProfitRateError) -> CapitalReadingError {
    CapitalReadingError::Hours(Box::new(error))
}

impl std::fmt::Display for CapitalReadingError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "capital reading refused: {self:?}")
    }
}

impl std::error::Error for CapitalReadingError {}

impl From<EvalError> for CapitalReadingError {
    fn from(error: EvalError) -> Self {
        Self::Effect {
            code: error.code,
            message: error.message,
        }
    }
}

const BODY: &str = "CAPITAL_BODY";
const SCOPE: &str = "capital-body/scope";
const COUNTY_FIPS: &str = "capital-body/county-fips";

/// Every sum the reading writes to a body.
const SUMS: [(&str, BslType); 9] = [
    ("capital-body/hours-worked", BslType::Real),
    ("capital-body/hours-used", BslType::Real),
    ("capital-body/hours-paid", BslType::Real),
    ("capital-body/hours-advanced", BslType::Real),
    ("capital-body/hours-attended", BslType::Real),
    ("capital-body/hours-replaced", BslType::Real),
    ("capital-body/people", BslType::Real),
    ("capital-body/workplaces", BslType::Int),
    ("capital-body/workplaces-mechanized", BslType::Int),
];

fn validate_fields(context: StaffingEffectContext<'_>) -> Result<(), CapitalReadingError> {
    for (field, ty) in SUMS.into_iter().chain([(COUNTY_FIPS, BslType::Int)]) {
        if !context.types.fields.get(field).is_some_and(|declaration| {
            declaration.ty == ty && declaration.kind == FieldKind::Extensive
        }) {
            return Err(CapitalReadingError::FieldDeclaration(field));
        }
    }
    if !context.types.fields.contains_key(SCOPE) {
        return Err(CapitalReadingError::FieldDeclaration(SCOPE));
    }
    Ok(())
}

/// Whose workplaces a body sums.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    World,
    Country,
    Abroad,
    County(u64),
}

impl Scope {
    /// Whether a workplace standing in `county`, 0 for none, is of this scope.
    const fn holds(self, county: u64) -> bool {
        match self {
            Self::World => true,
            Self::Country => county != 0,
            Self::Abroad => county == 0,
            Self::County(fips) => county == fips,
        }
    }
}

fn scope_of(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    body: NodeId,
) -> Result<Scope, CapitalReadingError> {
    let declaration = context
        .types
        .fields
        .get(SCOPE)
        .ok_or(CapitalReadingError::FieldDeclaration(SCOPE))?;
    let value = graph
        .node_attribute(body, SCOPE)
        .map_err(CapitalReadingError::Graph)?;
    let stable = identity_codec::project_stored_field_value(
        declaration,
        Some(value.to_bits()),
        None,
        context.enums,
    )
    .map_err(CapitalReadingError::StoredValue)?;
    let StableBslValue::Enum { member, .. } = stable else {
        return Err(CapitalReadingError::Scope(body));
    };
    match member.as_str() {
        "WORLD" => Ok(Scope::World),
        "COUNTRY" => Ok(Scope::Country),
        "ABROAD" => Ok(Scope::Abroad),
        "COUNTY" => match material_staffing::read_stock(graph, body, COUNTY_FIPS, &context)
            .map_err(CapitalReadingError::Node)?
        {
            0 => Err(CapitalReadingError::Scope(body)),
            fips => Ok(Scope::County(fips)),
        },
        _ => Err(CapitalReadingError::Scope(body)),
    }
}

/// The recorded writes and their audit receipts; both empty when the graph has no capital bodies.
#[derive(Debug, Default)]
pub struct CapitalReadingEffects {
    writes: Vec<WriteRecord>,
    audit_receipts: Vec<AuditReceipt>,
}

impl CapitalReadingEffects {
    #[must_use]
    pub fn writes(&self) -> &[WriteRecord] {
        &self.writes
    }
    /// Move the audit receipts out for the tick's audit stream.
    #[must_use]
    pub fn into_audit_receipts(self) -> Vec<AuditReceipt> {
        self.audit_receipts
    }
}

/// The hours and people of each county's producing workplaces, 0 for those in no county.
type ByCounty = BTreeMap<u64, (SiteCapital, u64)>;

/// The county a workplace stands in, 0 for one outside the country's counties: where its people live, since the
/// opening gives every workplace people of its own place alone. `None` for people of more than one place, or none.
fn county_of(binding: &StaffingNodeBinding) -> Result<Option<u64>, CapitalReadingError> {
    let mut place = None;
    for member in binding.members() {
        let residence = member.member().residence();
        if place.is_some_and(|known| known != residence) {
            return Ok(None);
        }
        place = Some(residence);
    }
    match place {
        Some(EconomicLocation::County(county)) => county
            .geoid()
            .as_str()
            .parse()
            .map(Some)
            .map_err(|_| CapitalReadingError::Arithmetic),
        Some(EconomicLocation::Foreign(_) | EconomicLocation::Dependency(_)) => Ok(Some(0)),
        None => Ok(None),
    }
}

fn by_county(
    composition: &StaffingComposition,
    receipts: CapitalReceipts<'_>,
) -> Result<ByCounty, CapitalReadingError> {
    let mut counties = BTreeMap::new();
    for row in composition.bindings() {
        let site = row.pool().site_id();
        if receipts.sites.contains_key(&site) {
            let county = county_of(row)?.ok_or(CapitalReadingError::Unplaced(site))?;
            counties.insert(site, county);
        }
    }
    let mut totals = ByCounty::new();
    for (site, hours) in receipts.sites {
        let county = counties
            .get(site)
            .copied()
            .ok_or(CapitalReadingError::UnknownWorkplace(*site))?;
        totals
            .entry(county)
            .or_default()
            .0
            .add(hours)
            .map_err(hours_refused)?;
    }
    let moves =
        PlaceMoves::new(receipts.adjustments).map_err(|_| CapitalReadingError::Arithmetic)?;
    for row in receipts.staffing_members {
        let Some(county) = counties.get(&row.site_id) else {
            continue;
        };
        let (employed, _looking) = moves
            .closing(row)
            .map_err(|_| CapitalReadingError::Arithmetic)?;
        let people = &mut totals.entry(*county).or_default().1;
        *people = people
            .checked_add(employed)
            .ok_or(CapitalReadingError::Arithmetic)?;
    }
    Ok(totals)
}

/// Sum one closed period's producing workplaces into the graph's capital bodies.
///
/// # Errors
/// Refuses undeclared fields, an unresolved workplace, a body without a readable scope, a sum with no
/// exact slot, or a refused effect.
pub fn apply_capital_reading(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    receipts: CapitalReceipts<'_>,
) -> Result<CapitalReadingEffects, CapitalReadingError> {
    let bodies = graph.nodes(BODY);
    if bodies.is_empty() {
        return Ok(CapitalReadingEffects::default());
    }
    validate_fields(context)?;
    let counties = by_county(composition, receipts)?;
    let mut pending = Vec::with_capacity(bodies.len().saturating_mul(SUMS.len()));
    for body in bodies {
        let scope = scope_of(graph, context, body)?;
        let mut hours = SiteCapital::default();
        let mut people = 0_u64;
        for (_, (sites, employed)) in counties.iter().filter(|(county, _)| scope.holds(**county)) {
            hours.add(sites).map_err(hours_refused)?;
            people = people
                .checked_add(*employed)
                .ok_or(CapitalReadingError::Arithmetic)?;
        }
        let whole = |micros: u128| {
            u64::try_from(micros / MICROS_PER_HOUR).map_err(|_| CapitalReadingError::Arithmetic)
        };
        let values = [
            whole(hours.worked)?,
            whole(hours.used)?,
            whole(hours.paid)?,
            whole(hours.advanced)?,
            whole(hours.attended)?,
            whole(hours.replaced)?,
            people,
            hours.workplaces,
            hours.mechanized,
        ];
        for ((field, _), value) in SUMS.into_iter().zip(values) {
            pending.push(PendingWrite {
                target: WriteTarget::Node(body),
                field: field.to_owned(),
                op: UpdateOp::Set,
                operand: WriteOperand::Real(
                    material_staffing::exact_real(value)
                        .map_err(|_| CapitalReadingError::Arithmetic)?,
                ),
            });
        }
    }
    let mut log = CollectingWriteLog::new();
    {
        let mut executor =
            EffectExecutor::observed(context.types, context.enums, CAPITAL_READING_ID, &mut log);
        for write in &pending {
            executor.apply_pending_write(write, graph)?;
        }
    }
    let contract = RuleContract {
        rule_id: CAPITAL_READING_ID.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    let audit_receipts = causal_contract::reduce_audit_receipts(&contract, &[], &log.records)
        .map_err(CapitalReadingError::Audit)?;
    Ok(CapitalReadingEffects {
        writes: log.records,
        audit_receipts,
    })
}

#[cfg(test)]
#[path = "capital_reading_tests.rs"]
mod tests;
