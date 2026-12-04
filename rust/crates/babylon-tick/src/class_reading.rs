//! The class reading of ADR342: each period, the households' relations are read from that
//! period's receipts into the memberships of the class hypergraph.
//!
//! The step runs only when the graph carries `CLASS` hyperedges. It reads every receipt and
//! every hyperedge before its first write, then writes each membership field through the
//! observed write log, so every amount is a recorded motion. The caller discards the whole
//! candidate on any returned error.
//!
//! Units keep the engine's exact integers: persons, hours, and money in micro-units. Each is
//! carried in its `f64` slot only when that slot holds it exactly; an amount it cannot hold
//! refuses the period instead of rounding.

use crate::company_graph;
use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext,
};
use crate::material_world::{MaterialTickReceipts, PlaceMoves};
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
use babylon_graph::substrate::{GraphError, GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CompanyDistributionReceipt, CompanyId, FinalDemandPrincipalId,
    MemberLaborUseReceipt, PublicBudgetReceipt, SiteId, StaffingMemberReceipt, WageAccrualReceipt,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// The native composition's governed rule identity.
pub const CLASS_READING_ID: &str = "class/reading";

/// The receipt rows the reading needs, borrowed from one closed period.
#[derive(Clone, Copy, Debug)]
pub struct ClassReceipts<'a> {
    pub staffing_members: &'a [StaffingMemberReceipt],
    pub member_labor_use: &'a [MemberLaborUseReceipt],
    pub wage_accruals: &'a [WageAccrualReceipt],
    pub company_distributions: &'a [CompanyDistributionReceipt],
    pub public_budgets: &'a [PublicBudgetReceipt],
    /// What the adjustment rules did: the moves between places end people elsewhere than
    /// `staffing_members` closes them.
    pub adjustments: &'a [AdjustmentReceipt],
}

impl<'a> From<&'a MaterialTickReceipts> for ClassReceipts<'a> {
    fn from(receipts: &'a MaterialTickReceipts) -> Self {
        Self {
            staffing_members: &receipts.staffing_members,
            member_labor_use: &receipts.member_labor_use,
            wage_accruals: &receipts.wage_accruals,
            company_distributions: &receipts.company_distributions,
            public_budgets: &receipts.public_budgets,
            adjustments: &receipts.adjustments,
        }
    }
}

/// Closed refusals of the class reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClassReadingError {
    /// A field the reading writes is undeclared or has another type.
    FieldDeclaration(&'static str),
    /// A workplace, household or company node did not resolve.
    Node(MaterialStaffingError),
    Graph(GraphError),
    StoredValue(IdentityCodecError),
    /// A receipt names a site no staffing binding owns.
    UnknownWorkplace(SiteId),
    /// A receipt names a household no node binding owns.
    UnknownHousehold(FinalDemandPrincipalId),
    /// A hyperedge's members are not the shape its type declares.
    Shape(HyperedgeId),
    /// A `CLASS` hyperedge carries no readable relation.
    Relation(HyperedgeId),
    /// A household stands twice in one class relation.
    DuplicateMember(HyperedgeId),
    /// A received amount has no membership to carry it, so the reading would not conserve it.
    Unplaced(&'static str),
    /// A sum leaves its exact range, or a money amount is negative.
    Arithmetic,
    Effect {
        code: Option<EvalCode>,
        message: String,
    },
    Audit(ContractError),
}

impl std::fmt::Display for ClassReadingError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "class reading refused: {self:?}")
    }
}

impl std::error::Error for ClassReadingError {}

impl From<EvalError> for ClassReadingError {
    fn from(error: EvalError) -> Self {
        Self::Effect {
            code: error.code,
            message: error.message,
        }
    }
}

/// The recorded writes and their audit receipts; both empty when the graph has no class layer.
#[derive(Debug, Default)]
pub struct ClassReadingEffects {
    writes: Vec<WriteRecord>,
    audit_receipts: Vec<AuditReceipt>,
}

impl ClassReadingEffects {
    #[must_use]
    pub fn writes(&self) -> &[WriteRecord] {
        &self.writes
    }
    #[must_use]
    pub fn audit_receipts(&self) -> &[AuditReceipt] {
        &self.audit_receipts
    }
    /// Move the audit receipts out for the tick's audit stream.
    #[must_use]
    pub fn into_audit_receipts(self) -> Vec<AuditReceipt> {
        self.audit_receipts
    }
}

/// Read one closed period's relations into the class hypergraph's memberships.
///
/// # Errors
/// Refuses undeclared fields, unresolved nodes, malformed hyperedges, a receipt amount with no
/// membership to carry it, an inexact amount, or a refused effect.
pub fn apply_class_reading(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    receipts: ClassReceipts<'_>,
) -> Result<ClassReadingEffects, ClassReadingError> {
    if graph.hyperedges(CLASS).is_empty() {
        return Ok(ClassReadingEffects::default());
    }
    validate_fields(context)?;
    let amounts = Amounts::read(graph, context, composition, receipts)?;
    let pending = plan(graph, context, amounts)?;
    let mut log = CollectingWriteLog::new();
    log.records
        .try_reserve_exact(pending.len())
        .map_err(|_| ClassReadingError::Arithmetic)?;
    {
        let mut executor =
            EffectExecutor::observed(context.types, context.enums, CLASS_READING_ID, &mut log);
        for write in &pending {
            executor.apply_pending_write(write, graph)?;
        }
    }
    let contract = RuleContract {
        rule_id: CLASS_READING_ID.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    let audit_receipts = causal_contract::reduce_audit_receipts(&contract, &[], &log.records)
        .map_err(ClassReadingError::Audit)?;
    Ok(ClassReadingEffects {
        writes: log.records,
        audit_receipts,
    })
}

const WORKFORCE: &str = "WORKFORCE";
const OWNERS: &str = "OWNERS";
const CLASS: &str = "CLASS";
const RELATION: &str = "class/relation";
const EMPLOYED: &str = "workforce/employed";
const RESERVE: &str = "workforce/reserve";
const WORKFORCE_HOURS: &str = "workforce/hours";
const WAGES: &str = "workforce/wages";
const DISTRIBUTIONS: &str = "owners/distributions";
const PERSONS: &str = "class/persons";
const CLASS_HOURS: &str = "class/hours";
const INCOME: &str = "class/income";

/// Every membership field the reading writes, with its declared scalar type.
const MEMBER_FIELDS: [(&str, BslType); 8] = [
    (EMPLOYED, BslType::Int),
    (RESERVE, BslType::Int),
    (WORKFORCE_HOURS, BslType::Real),
    (WAGES, BslType::Real),
    (DISTRIBUTIONS, BslType::Real),
    (PERSONS, BslType::Int),
    (CLASS_HOURS, BslType::Real),
    (INCOME, BslType::Real),
];

fn validate_fields(context: StaffingEffectContext<'_>) -> Result<(), ClassReadingError> {
    for (field, ty) in MEMBER_FIELDS {
        if !context.types.fields.get(field).is_some_and(|declaration| {
            declaration.ty == ty && declaration.kind == FieldKind::Extensive
        }) || !context.types.membership_fields.contains_key(field)
        {
            return Err(ClassReadingError::FieldDeclaration(field));
        }
    }
    if !context.types.fields.contains_key(RELATION) {
        return Err(ClassReadingError::FieldDeclaration(RELATION));
    }
    Ok(())
}

/// The class relations of ADR342, in declaration order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Relation {
    Proletariat,
    LabourAristocracy,
    LabourReserve,
    Lumpen,
    Ownership,
    PublicRevenue,
}

impl Relation {
    fn from_member(member: &str) -> Option<Self> {
        match member {
            "PROLETARIAT" => Some(Self::Proletariat),
            "LABOUR_ARISTOCRACY" => Some(Self::LabourAristocracy),
            "LABOUR_RESERVE" => Some(Self::LabourReserve),
            "LUMPEN" => Some(Self::Lumpen),
            "OWNERSHIP" => Some(Self::Ownership),
            "PUBLIC_REVENUE" => Some(Self::PublicRevenue),
            _ => None,
        }
    }
}

/// One household's relation to one workplace in this period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Cell {
    employed: u64,
    reserve: u64,
    hours: u64,
    wages: u64,
}

impl Cell {
    fn is_zero(self) -> bool {
        self == Self::default()
    }
}

/// The period's receipts summed onto graph nodes. Nothing here is carried from a past period.
#[derive(Default)]
struct Amounts {
    workforce: BTreeMap<(NodeId, NodeId), Cell>,
    owners: BTreeMap<(NodeId, NodeId), u64>,
    reserve: BTreeMap<NodeId, u64>,
    distributions: BTreeMap<NodeId, u64>,
    transfers: BTreeMap<NodeId, u64>,
}

fn add(total: &mut u64, amount: u64) -> Result<(), ClassReadingError> {
    *total = total
        .checked_add(amount)
        .ok_or(ClassReadingError::Arithmetic)?;
    Ok(())
}

fn micro_units(amount: Currency) -> Result<u64, ClassReadingError> {
    u64::try_from(amount.micro_units()).map_err(|_| ClassReadingError::Arithmetic)
}

impl Amounts {
    fn read(
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        composition: &StaffingComposition,
        receipts: ClassReceipts<'_>,
    ) -> Result<Self, ClassReadingError> {
        let mut sites = BTreeMap::new();
        for row in composition.bindings() {
            let node = material_staffing::resolve_node(graph, context, row.subject(), "BUSINESS")
                .map_err(ClassReadingError::Node)?;
            sites.insert(row.pool().site_id(), node);
        }
        let mut homes = BTreeMap::new();
        for row in composition.households() {
            let node = material_staffing::resolve_node(graph, context, row.subject(), "HOUSEHOLD")
                .map_err(ClassReadingError::Node)?;
            homes.insert(row.principal(), node);
        }
        let site = |id: SiteId| {
            sites
                .get(&id)
                .copied()
                .ok_or(ClassReadingError::UnknownWorkplace(id))
        };
        let home = |id: FinalDemandPrincipalId| {
            homes
                .get(&id)
                .copied()
                .ok_or(ClassReadingError::UnknownHousehold(id))
        };
        let mut amounts = Self::default();
        // A member's receipt closes it before the moves between places; the reading counts people where
        // the moves left them.
        let moves =
            PlaceMoves::new(receipts.adjustments).map_err(|_| ClassReadingError::Arithmetic)?;
        for row in receipts.staffing_members {
            let (employed, looking) = moves
                .closing(row)
                .map_err(|_| ClassReadingError::Unplaced("a move between places"))?;
            let household = home(row.member.household_id())?;
            let cell = amounts
                .workforce
                .entry((site(row.site_id)?, household))
                .or_default();
            add(&mut cell.employed, employed)?;
            add(&mut cell.reserve, looking)?;
            add(amounts.reserve.entry(household).or_default(), looking)?;
        }
        for row in receipts.member_labor_use {
            // Hours on the clock, worked or idle (ADR322 H4): the attended hours. Unattended
            // hours were planned but never funded, so no one stood on the clock for them.
            let cell = amounts
                .workforce
                .entry((site(row.site_id)?, home(row.payee)?))
                .or_default();
            add(&mut cell.hours, row.attended_hours)?;
        }
        for row in receipts.wage_accruals {
            // A wage from a workplace to a household is a workforce relation; any other wage
            // (an agency's paid visit) stands in no workplace's workforce.
            if let (AccountId::Site(employer), AccountId::Household(payee)) =
                (row.employer, row.payee)
            {
                let cell = amounts
                    .workforce
                    .entry((site(employer)?, home(payee)?))
                    .or_default();
                add(&mut cell.wages, micro_units(row.amount)?)?;
            }
        }
        let mut companies = BTreeMap::new();
        for row in receipts.company_distributions {
            let AccountId::Household(beneficiary) = row.beneficiary else {
                continue;
            };
            let household = home(beneficiary)?;
            let company = company_node(graph, context, &mut companies, row.company)?;
            let paid = micro_units(row.paid)?;
            add(
                amounts.owners.entry((company, household)).or_default(),
                paid,
            )?;
            add(amounts.distributions.entry(household).or_default(), paid)?;
        }
        for row in receipts.public_budgets {
            if let AccountId::Household(recipient) = row.recipient {
                add(
                    amounts.transfers.entry(home(recipient)?).or_default(),
                    micro_units(row.paid)?,
                )?;
            }
        }
        Ok(amounts)
    }
}

fn company_node(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    known: &mut BTreeMap<CompanyId, NodeId>,
    company: CompanyId,
) -> Result<NodeId, ClassReadingError> {
    if let Some(node) = known.get(&company) {
        return Ok(*node);
    }
    let key = company_graph::company_key(context.resolver.scenario_scope(), company);
    let node = material_staffing::resolve_node(graph, context, &key, "COMPANY")
        .map_err(ClassReadingError::Node)?;
    known.insert(company, node);
    Ok(node)
}

fn write(
    hyperedge: HyperedgeId,
    member: NodeId,
    field: &str,
    value: u64,
) -> Result<PendingWrite, ClassReadingError> {
    Ok(PendingWrite {
        target: WriteTarget::Membership { hyperedge, member },
        field: field.to_owned(),
        op: UpdateOp::Set,
        operand: WriteOperand::Real(exact_amount(value)?),
    })
}

/// The binary64 that holds `value` exactly, or a refusal: never a rounded amount.
///
/// An integer is exact in binary64 when its odd part fits the 53-bit significand. Every count of
/// persons or hours does, and so does every money amount up to 2^53 micro-units, or larger when it
/// is whole cents or whole dollars, as national wages and transfers are.
fn exact_amount(value: u64) -> Result<f64, ClassReadingError> {
    if value == 0 {
        return Ok(0.0);
    }
    let shift = value.trailing_zeros();
    let odd =
        material_staffing::exact_real(value >> shift).map_err(|_| ClassReadingError::Arithmetic)?;
    // Scaling by a power of two only moves the exponent, so the product is exact.
    let scale = 2.0_f64.powi(i32::try_from(shift).map_err(|_| ClassReadingError::Arithmetic)?);
    Ok(odd * scale)
}

/// A relation hyperedge's one anchor node of `anchor_type` and its household members.
fn relation_members(
    graph: &impl GraphSubstrate,
    hyperedge: HyperedgeId,
    anchor_type: &str,
) -> Result<(NodeId, Vec<NodeId>), ClassReadingError> {
    let mut anchor = None;
    let mut households = Vec::new();
    for node in graph
        .members_of(hyperedge)
        .map_err(ClassReadingError::Graph)?
    {
        let kind = graph.node_type_of(node).map_err(ClassReadingError::Graph)?;
        if kind == "HOUSEHOLD" {
            households.push(node);
        } else if kind == anchor_type && anchor.is_none() {
            anchor = Some(node);
        } else {
            return Err(ClassReadingError::Shape(hyperedge));
        }
    }
    Ok((
        anchor.ok_or(ClassReadingError::Shape(hyperedge))?,
        households,
    ))
}

fn relation(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    hyperedge: HyperedgeId,
) -> Result<Relation, ClassReadingError> {
    let declaration = context
        .types
        .fields
        .get(RELATION)
        .ok_or(ClassReadingError::FieldDeclaration(RELATION))?;
    let value = graph
        .hyperedge_attribute(hyperedge, RELATION)
        .map_err(ClassReadingError::Graph)?;
    let stable = identity_codec::project_stored_field_value(
        declaration,
        Some(value.to_bits()),
        None,
        context.enums,
    )
    .map_err(ClassReadingError::StoredValue)?;
    match stable {
        StableBslValue::Enum { member, .. } => {
            Relation::from_member(&member).ok_or(ClassReadingError::Relation(hyperedge))
        }
        _ => Err(ClassReadingError::Relation(hyperedge)),
    }
}

/// Every membership write of this period, in hyperedge then member order.
fn plan(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    mut amounts: Amounts,
) -> Result<Vec<PendingWrite>, ClassReadingError> {
    let mut writes = Vec::new();
    for hyperedge in graph.hyperedges(WORKFORCE) {
        let (workplace, households) = relation_members(graph, hyperedge, "BUSINESS")?;
        for household in households {
            let cell = amounts
                .workforce
                .remove(&(workplace, household))
                .unwrap_or_default();
            for (field, value) in [
                (EMPLOYED, cell.employed),
                (RESERVE, cell.reserve),
                (WORKFORCE_HOURS, cell.hours),
                (WAGES, cell.wages),
            ] {
                writes.push(write(hyperedge, household, field, value)?);
            }
        }
    }
    if amounts.workforce.values().any(|cell| !cell.is_zero()) {
        return Err(ClassReadingError::Unplaced(WORKFORCE));
    }
    for hyperedge in graph.hyperedges(OWNERS) {
        let (company, households) = relation_members(graph, hyperedge, "COMPANY")?;
        for household in households {
            let paid = amounts
                .owners
                .remove(&(company, household))
                .unwrap_or_default();
            writes.push(write(hyperedge, household, DISTRIBUTIONS, paid)?);
        }
    }
    if amounts.owners.values().any(|paid| *paid != 0) {
        return Err(ClassReadingError::Unplaced(OWNERS));
    }
    let mut placed = BTreeSet::new();
    let mut in_place = BTreeSet::new();
    for hyperedge in graph.hyperedges(CLASS) {
        let relation = relation(graph, context, hyperedge)?;
        for household in graph
            .members_of(hyperedge)
            .map_err(ClassReadingError::Graph)?
        {
            if graph
                .node_type_of(household)
                .map_err(ClassReadingError::Graph)?
                != "HOUSEHOLD"
            {
                return Err(ClassReadingError::Shape(hyperedge));
            }
            in_place.insert(household);
            if !placed.insert((relation, household)) {
                return Err(ClassReadingError::DuplicateMember(hyperedge));
            }
            let read = |amounts: &BTreeMap<NodeId, u64>| {
                amounts.get(&household).copied().unwrap_or_default()
            };
            // Persons, hours and income. The wage-selling split and the lumpen wait for later
            // pieces, so they read zero; money-only relations carry no persons.
            let values = match relation {
                Relation::LabourReserve => [read(&amounts.reserve), 0, 0],
                Relation::Ownership => [0, 0, read(&amounts.distributions)],
                Relation::PublicRevenue => [0, 0, read(&amounts.transfers)],
                Relation::Proletariat | Relation::LabourAristocracy | Relation::Lumpen => [0, 0, 0],
            };
            for (field, value) in [PERSONS, CLASS_HOURS, INCOME].into_iter().zip(values) {
                writes.push(write(hyperedge, household, field, value)?);
            }
        }
    }
    for (relation, amounts, family) in [
        (Relation::LabourReserve, &amounts.reserve, "LABOUR_RESERVE"),
        (Relation::Ownership, &amounts.distributions, "OWNERSHIP"),
        (
            Relation::PublicRevenue,
            &amounts.transfers,
            "PUBLIC_REVENUE",
        ),
    ] {
        // A household abroad or in a dependency has no place, so no class of a place carries
        // its amounts; a household of a place must stand in every relation of that place.
        if amounts.iter().any(|(household, amount)| {
            *amount != 0
                && in_place.contains(household)
                && !placed.contains(&(relation, *household))
        }) {
            return Err(ClassReadingError::Unplaced(family));
        }
    }
    Ok(writes)
}

#[cfg(test)]
#[path = "class_reading_tests.rs"]
mod tests;
