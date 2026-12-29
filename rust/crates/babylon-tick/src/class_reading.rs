//! The class reading of ADR342: each period, the households' relations are read from that
//! period's receipts into the memberships of the class hypergraph.
//!
//! The step runs only when the graph carries `CLASS` hyperedges. It reads every receipt and
//! every hyperedge before its first write, then writes each membership field through the
//! observed write log, so every amount is a recorded motion. The caller discards the whole
//! candidate on any returned error.
//!
//! Units keep the engine's exact integers: persons, hours, and money in micro-units. Money is
//! written to the membership's exact Currency lane, since one pooled household's wages pass
//! 2^53 micro-units. Persons and hours are carried in `f64` slots, each only when its slot holds
//! it exactly; an amount a slot cannot hold refuses the period instead of rounding.
//!
//! Each workforce cell, one household's relation to one workplace, is classed on its own (the
//! Director's ruling of 2026-12-12, card 13:02Z; ADR322 H1 and H4). A cell reads `LABOUR_ARISTOCRACY`
//! when the hours its wages of the period would bring back, at the hours each dollar of the
//! household's wages brought back over its trailing window, exceed its hours on the clock:
//! `cell wages × window hours back > cell hours on the clock × window wages`, cross-multiplied in
//! exact integers, with no rate between hours and money and no constant; else `PROLETARIAT`. The
//! window (`WINDOW_PERIODS`) and the hours back are the class layer's carried ledger's
//! (`crate::class_wage_hours`). One household can so stand in both wage-selling relations of its
//! place, each carrying the sum of its cells that read it.
//!
//! The household's hours back through wages, of unknown kind and of opening units are its own, not
//! any workplace's: each is shared over its cells by the cells' wages, floor shares with the rest to
//! the last cell in workplace order, so the relations together carry exactly the household's
//! amounts. The hours it gave on agencies' paid visits stand on no workplace's clock: they are
//! written with its hours of unknown kind, on the relation of its cell with the largest wages (the
//! first in workplace order among equals). A household with no workforce cell carries all of these
//! on `PROLETARIAT`.
//!
//! The lumpen carry a position beside a relation: each place's household groups are banded by the
//! rule of thirds of the County Review roster, computed fresh from the period's closing households
//! and staffing, and only the bottom 50% can read `LUMPEN`.

use crate::class_wage_hours::{HouseholdWageHours, HouseholdWindows, WageHours, WageHoursError};
use crate::company_graph;
use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext,
};
use crate::material_world::PlaceMoves;
use crate::material_world::WageSlice;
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
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphError, GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CompanyDistributionReceipt, CompanyId, FinalDemandPrincipalId,
    HouseholdLifecycleReceipt, MemberLaborUseReceipt, PublicBudgetReceipt, SiteId,
    StaffingMemberId, StaffingMemberReceipt, WageAccrualReceipt,
};
use babylon_practice_contract::{
    Band, BandGroup, BandPlace, CountyReviewError, GroupKind, OpeningCrew,
};
use babylon_recorded_labor::MICROS_PER_HOUR;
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
    /// Each household's closing ages and households: the working-age count and the band weights.
    pub household_lifecycle: &'a [HouseholdLifecycleReceipt],
    /// The hours each household's wages brought back this period (`read_carried`).
    pub wage_hours: &'a HouseholdWageHours,
    /// Each household's trailing window after this period: its hours back through wages and its wages.
    pub windows: &'a HouseholdWindows,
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
    /// A `CLASS` hyperedge's own `CLASS_BODY` node, named by its place and relation, did not resolve.
    Body(MaterialStaffingError),
    /// A household stands twice in one class relation.
    DuplicateMember(HyperedgeId),
    /// A received amount has no membership to carry it, so the reading would not conserve it.
    Unplaced(&'static str),
    /// A household of a place has no closing ages, so its working-age adults are unknown.
    Unaged(NodeId),
    /// Two lifecycle receipts name one household.
    DuplicateLifecycle(FinalDemandPrincipalId),
    /// The hours the households' wages brought back could not be read.
    WageHours(WageHoursError),
    /// The graph carries the class layer and the register no class-hours ledger, or the other way round.
    Ledger,
    /// A place's household groups cannot be banded by the rule of thirds.
    Bands(CountyReviewError),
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

/// What one household's income this period owes to the order rather than to its own labour, as the
/// class orientation reads it: its wages and the hours they brought back against the hours it gave,
/// and what it took as an owner and from public budgets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HouseholdStake {
    /// Wages from workplaces, in micro-units.
    pub wages: u64,
    /// The micro-hours its wages brought back (ADR322 H1).
    pub commanded: u128,
    /// The micro-hours it gave: on the clock and on agencies' paid visits (ADR322 H4).
    pub given: u128,
    /// Ownership distributions, in micro-units.
    pub distributions: u64,
    /// Public budget transfers, in micro-units.
    pub transfers: u64,
}

/// The recorded writes and their audit receipts; both empty when the graph has no class layer.
#[derive(Debug, Default)]
pub struct ClassReadingEffects {
    writes: Vec<WriteRecord>,
    audit_receipts: Vec<AuditReceipt>,
    stakes: BTreeMap<NodeId, HouseholdStake>,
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
    /// Each household's stake in the order this period, by household node; a household with no
    /// wage, distribution or transfer has none.
    #[must_use]
    pub fn stakes(&self) -> &BTreeMap<NodeId, HouseholdStake> {
        &self.stakes
    }
}

/// Read one closed period's relations into the class hypergraph's memberships.
///
/// # Errors
/// Refuses undeclared fields, unresolved nodes, malformed hyperedges, a receipt amount with no
/// membership to carry it, a count of persons or hours with no exact slot, or a refused effect.
pub fn apply_class_reading(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    receipts: ClassReceipts<'_>,
) -> Result<ClassReadingEffects, ClassReadingError> {
    if !has_class_layer(graph) {
        return Ok(ClassReadingEffects::default());
    }
    validate_fields(context)?;
    let amounts = Amounts::read(graph, context, composition, receipts)?;
    let stakes = stakes(&amounts)?;
    let places = read_places(graph, context, &amounts)?;
    let mut lumpen = BTreeMap::new();
    let mut banded = Vec::with_capacity(places.len());
    for place in places {
        // A place the rule of thirds cannot band says so, rather than reading zero lumpen silently.
        banded.push(PendingWrite {
            target: WriteTarget::Hyperedge(place.hyperedge),
            field: BANDED.to_owned(),
            op: UpdateOp::Set,
            operand: WriteOperand::Real(if place.bands.is_some() { 1.0 } else { 0.0 }),
        });
        lumpen.extend(place.lumpen);
    }
    let mut pending = plan(graph, context, amounts, &lumpen)?;
    pending.extend(banded);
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
        stakes,
    })
}

/// Each household's stake in the order, from the period's amounts.
fn stakes(amounts: &Amounts) -> Result<BTreeMap<NodeId, HouseholdStake>, ClassReadingError> {
    let mut stakes: BTreeMap<NodeId, HouseholdStake> = BTreeMap::new();
    for (household, seller) in wage_sellers(amounts)? {
        let stake = stakes.entry(household).or_default();
        stake.wages = seller.total(2)?;
        stake.commanded = u128::from(seller.total(3)?);
        stake.given = seller.given()?;
    }
    for (household, paid) in &amounts.distributions {
        stakes.entry(*household).or_default().distributions = *paid;
    }
    for (household, paid) in &amounts.transfers {
        stakes.entry(*household).or_default().transfers = *paid;
    }
    Ok(stakes)
}

/// Whether the graph carries the class hypergraph, so a period's reading reads anything.
#[must_use]
pub fn has_class_layer(graph: &impl GraphSubstrate) -> bool {
    !graph.hyperedges(CLASS).is_empty()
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
/// A place's `LUMPEN` hyperedge field: 1 when its households were banded this period, else 0.
const BANDED: &str = "class/banded";
const COMMANDED: &str = "class/hours-commanded";
/// Each `CLASS` hyperedge's own node, the subject the theory rules read (the lead's approval of
/// 2026-12-17): a rule cannot take a hyperedge as its subject.
const BODY: &str = "CLASS_BODY";
const COUNTY_FIPS: &str = "class/county-fips";
/// A class body's persons, the sum of its members' `class/persons`.
const BODY_PERSONS: &str = "class-body/persons";
/// A class body's hours given, in micro-hours: its members' hours on the clock and on agencies' paid
/// visits, the hours the bribe test of ADR322 H1 and H4 sets against the hours back through wages.
const BODY_GIVEN: &str = "class-body/hours-given";
/// A class body's hours back through wages, in micro-hours: its members' `class/hours-commanded`.
const BODY_COMMANDED: &str = "class-body/hours-commanded";
const BODY_FIELDS: [(&str, BslType); 3] = [
    (BODY_PERSONS, BslType::Int),
    (BODY_GIVEN, BslType::Real),
    (BODY_COMMANDED, BslType::Real),
];
const UNKNOWN: &str = "class/hours-unknown";
const UNMEASURED: &str = "class/units-unmeasured";

/// Every membership field the reading writes, with its declared scalar type.
/// The fields that carry money: each is written to the membership's exact Currency lane.
const MONEY_FIELDS: [&str; 3] = [WAGES, DISTRIBUTIONS, INCOME];

const MEMBER_FIELDS: [(&str, BslType); 11] = [
    (EMPLOYED, BslType::Int),
    (RESERVE, BslType::Int),
    (WORKFORCE_HOURS, BslType::Real),
    (WAGES, BslType::Currency),
    (DISTRIBUTIONS, BslType::Currency),
    (PERSONS, BslType::Int),
    (CLASS_HOURS, BslType::Real),
    (INCOME, BslType::Currency),
    (COMMANDED, BslType::Real),
    (UNKNOWN, BslType::Real),
    (UNMEASURED, BslType::Real),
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
    for (field, ty) in BODY_FIELDS {
        if !context.types.fields.get(field).is_some_and(|declaration| {
            declaration.ty == ty && declaration.kind == FieldKind::Extensive
        }) || context.types.membership_fields.contains_key(field)
        {
            return Err(ClassReadingError::FieldDeclaration(field));
        }
    }
    if !context
        .types
        .fields
        .get(BANDED)
        .is_some_and(|declaration| declaration.ty == BslType::Int)
        || context.types.membership_fields.contains_key(BANDED)
    {
        return Err(ClassReadingError::FieldDeclaration(BANDED));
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
    /// The local-name tag of the relation, as the opening names a place's class and its body.
    const fn tag(self) -> &'static str {
        match self {
            Self::Proletariat => "proletariat",
            Self::LabourAristocracy => "labour-aristocracy",
            Self::LabourReserve => "labour-reserve",
            Self::Lumpen => "lumpen",
            Self::Ownership => "ownership",
            Self::PublicRevenue => "public-revenue",
        }
    }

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

/// One household's closing population as the lumpen reading needs it.
#[derive(Clone, Copy, Debug)]
struct Residents {
    principal: FinalDemandPrincipalId,
    households: u64,
    /// Residents aged 18 to 64: the lifecycle book's working-age band.
    working_age: u64,
}

/// The period's receipts summed onto graph nodes. Only the windows, the class layer's ledger's, reach
/// back past the period.
#[derive(Default)]
struct Amounts {
    workforce: BTreeMap<(NodeId, NodeId), Cell>,
    owners: BTreeMap<(NodeId, NodeId), u64>,
    reserve: BTreeMap<NodeId, u64>,
    distributions: BTreeMap<NodeId, u64>,
    transfers: BTreeMap<NodeId, u64>,
    residents: BTreeMap<NodeId, Residents>,
    /// Each household's staffing members, with their closing people at work and in reserve.
    crews: BTreeMap<NodeId, BTreeMap<StaffingMemberId, (u64, u64)>>,
    /// Each household's hours back through wages.
    wage_hours: BTreeMap<NodeId, WageHours>,
    /// Each household's trailing window totals.
    windows: BTreeMap<NodeId, WageSlice>,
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
            let crew = amounts
                .crews
                .entry(household)
                .or_default()
                .entry(row.member.member_id())
                .or_default();
            add(&mut crew.0, employed)?;
            add(&mut crew.1, looking)?;
        }
        amounts.read_residents(receipts.household_lifecycle, &home)?;
        for (principal, hours) in receipts.wage_hours {
            amounts.wage_hours.insert(home(*principal)?, *hours);
        }
        for (principal, window) in receipts.windows {
            amounts.windows.insert(home(*principal)?, *window);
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

    /// Each household's closing households and working-age residents.
    fn read_residents(
        &mut self,
        receipts: &[HouseholdLifecycleReceipt],
        home: &impl Fn(FinalDemandPrincipalId) -> Result<NodeId, ClassReadingError>,
    ) -> Result<(), ClassReadingError> {
        for row in receipts {
            let residents = Residents {
                principal: row.principal_id,
                households: row.closing_households,
                working_age: row.closing.age_18_64,
            };
            if self
                .residents
                .insert(home(row.principal_id)?, residents)
                .is_some()
            {
                return Err(ClassReadingError::DuplicateLifecycle(row.principal_id));
            }
        }
        Ok(())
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
    let node = material_staffing::resolve_node(graph, context, &key, "ORGANIZATION")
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
    let operand = if MONEY_FIELDS.contains(&field) {
        WriteOperand::Currency(Currency::from_micro_units(i128::from(value)))
    } else {
        WriteOperand::Real(exact_amount(value)?)
    };
    Ok(PendingWrite {
        target: WriteTarget::Membership { hyperedge, member },
        field: field.to_owned(),
        op: UpdateOp::Set,
        operand,
    })
}

/// The binary64 that holds `value` exactly, or a refusal: never a rounded amount.
///
/// An integer is exact in binary64 when its odd part fits the 53-bit significand. Every count of
/// persons or whole hours does, and so does every count of micro-hours up to 2^53. Money is not
/// written through here: it stands on the exact Currency lane.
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

/// One place's reading: its households in each band, top first, and each group's lumpen persons.
#[derive(Debug)]
struct PlaceReading {
    /// The place's `LUMPEN` hyperedge.
    hyperedge: HyperedgeId,
    /// None when the place's households cannot obey the rule of thirds.
    bands: Option<[u64; 4]>,
    lumpen: BTreeMap<NodeId, u64>,
}

const BANDS: [Band; 4] = [Band::Top1, Band::Next9, Band::Next40, Band::Bottom50];

/// Every place's reading, one per `LUMPEN` hyperedge, in hyperedge order.
fn read_places(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    amounts: &Amounts,
) -> Result<Vec<PlaceReading>, ClassReadingError> {
    let mut owners = BTreeSet::new();
    for hyperedge in graph.hyperedges(OWNERS) {
        owners.extend(relation_members(graph, hyperedge, "ORGANIZATION")?.1);
    }
    let mut places = Vec::new();
    for hyperedge in graph.hyperedges(CLASS) {
        if relation(graph, context, hyperedge)? != Relation::Lumpen {
            continue;
        }
        let households = graph
            .members_of(hyperedge)
            .map_err(ClassReadingError::Graph)?;
        places.push(read_place(hyperedge, &households, amounts, &owners)?);
    }
    Ok(places)
}

/// Bands one place's household groups by the rule of thirds and reads each group's lumpen.
///
/// The groups are taken in principal order and their crews in member order, as the County Review
/// takes them. A group's adults outside labour are its working-age residents beyond its people at work
/// and in reserve, every one of whom is counted against the working-age adults first, so that no
/// person in the labour force is read as excluded. Its excluded adults are the part of them that no housework,
/// study, illness or retirement keeps there (`OUTSIDE_LABOUR_RELATIONS_BPS`). They are apportioned over the group's
/// households in the bottom 50% and above it by largest remainder, so a group that straddles the
/// line gives the bottom 50% exactly its households' share and the top tenth none.
fn read_place(
    hyperedge: HyperedgeId,
    households: &[NodeId],
    amounts: &Amounts,
    owners: &BTreeSet<NodeId>,
) -> Result<PlaceReading, ClassReadingError> {
    let mut groups = Vec::with_capacity(households.len());
    for household in households {
        let residents = amounts
            .residents
            .get(household)
            .ok_or(ClassReadingError::Unaged(*household))?;
        groups.push((residents.principal, *household, *residents));
    }
    groups.sort_by_key(|(principal, ..)| *principal);
    let (place, crews) = band_place(&groups, amounts, owners)?;
    let rows = match babylon_practice_contract::rule_of_thirds_rows(&place, &crews) {
        Ok(rows) => rows,
        // A place whose households cannot obey the rule of thirds has no bottom 50%, so no group
        // of it can read LUMPEN; it is counted, never banded by another rule.
        Err(
            CountyReviewError::TopBandInLaborForce | CountyReviewError::WageBandOutsideLaborForce,
        ) => {
            return Ok(PlaceReading {
                hyperedge,
                bands: None,
                lumpen: groups
                    .iter()
                    .map(|(_, household, _)| (*household, 0))
                    .collect(),
            });
        }
        Err(error) => return Err(ClassReadingError::Bands(error)),
    };
    let mut bands = [0_u64; 4];
    let mut lumpen_by_group = BTreeMap::new();
    let mut by_group = vec![(0_u64, 0_u64); groups.len()];
    for row in &rows {
        let band = BANDS
            .iter()
            .position(|band| *band == row.key.band)
            .ok_or(ClassReadingError::Arithmetic)?;
        add(&mut bands[band], row.households)?;
        let group = usize::try_from(row.key.group)
            .ok()
            .and_then(|group| by_group.get_mut(group))
            .ok_or(ClassReadingError::Arithmetic)?;
        add(
            if row.key.band == Band::Bottom50 {
                &mut group.0
            } else {
                &mut group.1
            },
            row.households,
        )?;
    }
    for ((_, household, residents), (bottom, above)) in groups.iter().zip(by_group) {
        lumpen_by_group.insert(
            *household,
            group_lumpen(amounts, *household, residents, bottom, above)?,
        );
    }
    Ok(PlaceReading {
        hyperedge,
        bands: Some(bands),
        lumpen: lumpen_by_group,
    })
}

/// The household groups of one place as the rule of thirds reads them, and their crews.
fn band_place(
    groups: &[(FinalDemandPrincipalId, NodeId, Residents)],
    amounts: &Amounts,
    owners: &BTreeSet<NodeId>,
) -> Result<(BandPlace, Vec<OpeningCrew>), ClassReadingError> {
    let mut members = Vec::new();
    for (index, (_, household, _)) in groups.iter().enumerate() {
        let group = u32::try_from(index).map_err(|_| ClassReadingError::Arithmetic)?;
        for (member, people) in amounts.crews.get(household).into_iter().flatten() {
            members.push((*member, group, *people));
        }
    }
    members.sort_by_key(|(member, ..)| *member);
    let mut crew_groups = Vec::with_capacity(members.len());
    let mut crews = Vec::with_capacity(members.len());
    for (index, (_, group, (at_work, seeking))) in members.into_iter().enumerate() {
        crew_groups.push(group);
        crews.push(OpeningCrew {
            crew: u32::try_from(index).map_err(|_| ClassReadingError::Arithmetic)?,
            at_work,
            seeking,
        });
    }
    let place = BandPlace {
        groups: groups
            .iter()
            .map(|(_, household, residents)| BandGroup {
                // A collective residence carries people without households, so it holds no band.
                kind: if residents.households == 0 {
                    GroupKind::CollectiveResidence
                } else {
                    GroupKind::Ordinary
                },
                households: residents.households,
                has_ownership_income: owners.contains(household),
            })
            .collect(),
        crew_groups,
    };
    Ok((place, crews))
}

/// Of every 10,000 working-age adults outside work and the job search, those who gave no relation to labour that
/// keeps them there: neither housework, study, illness or disability, nor retirement. Housework is reproductive
/// labour (Department III), and Capital I, chapter 25, puts those unable to work in pauperism, apart from the
/// lumpen (ADR372). Observed: BLS, "Why did labor force nonparticipation increase from 1999 to 2022?", Monthly
/// Labor Review, 2024, table 2, ages 20 to 64 in 2022: 2,521 thousand of 39,394 thousand gave other reasons.
const OUTSIDE_LABOUR_RELATIONS_BPS: u64 = 640;

/// One group's lumpen: its excluded working-age adults, less those who do housework, study, cannot work or have
/// retired, apportioned over its `bottom` 50% households and those `above` the line.
fn group_lumpen(
    amounts: &Amounts,
    household: NodeId,
    residents: &Residents,
    bottom: u64,
    above: u64,
) -> Result<u64, ClassReadingError> {
    let mut labour_force = 0;
    for (at_work, seeking) in amounts
        .crews
        .get(&household)
        .into_iter()
        .flatten()
        .map(|(_, p)| p)
    {
        add(&mut labour_force, *at_work)?;
        add(&mut labour_force, *seeking)?;
    }
    let outside = residents.working_age.saturating_sub(labour_force);
    let excluded = first_part(
        outside,
        [
            OUTSIDE_LABOUR_RELATIONS_BPS,
            10_000 - OUTSIDE_LABOUR_RELATIONS_BPS,
        ],
    )?;
    if bottom == 0 {
        return Ok(0);
    }
    first_part(excluded, [bottom, above])
}

/// The first part of `total` split over two weights by largest remainder.
fn first_part(total: u64, weights: [u64; 2]) -> Result<u64, ClassReadingError> {
    let parts = babylon_practice_contract::split_by_largest_remainder(u128::from(total), &weights)
        .map_err(ClassReadingError::Bands)?;
    let part = parts
        .first()
        .copied()
        .ok_or(ClassReadingError::Arithmetic)?;
    u64::try_from(part).map_err(|_| ClassReadingError::Arithmetic)
}

/// The band totals of every place, top first, in `LUMPEN` hyperedge order.
#[cfg(test)]
fn place_bands(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    receipts: ClassReceipts<'_>,
) -> Result<Vec<Option<[u64; 4]>>, ClassReadingError> {
    let amounts = Amounts::read(graph, context, composition, receipts)?;
    Ok(read_places(graph, context, &amounts)?
        .into_iter()
        .map(|place| place.bands)
        .collect())
}

/// Every membership write of this period, in hyperedge then member order.
fn plan(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    mut amounts: Amounts,
    lumpen: &BTreeMap<NodeId, u64>,
) -> Result<Vec<PendingWrite>, ClassReadingError> {
    let sellers = wage_sellers(&amounts)?;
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
        let (company, households) = relation_members(graph, hyperedge, "ORGANIZATION")?;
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
        let mut totals = BodyTotals::default();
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
            let values = class_amounts(relation, household, &amounts, lumpen, &sellers);
            for (field, value) in [PERSONS, CLASS_HOURS, INCOME, COMMANDED, UNKNOWN, UNMEASURED]
                .into_iter()
                .zip(values)
            {
                writes.push(write(hyperedge, household, field, value)?);
            }
            let given = sellers
                .get(&household)
                .map_or(0, |seller| seller.given_in(relation));
            totals.add(values[0], given, u128::from(values[3]))?;
        }
        writes.extend(body_writes(graph, context, hyperedge, relation, &totals)?);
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
    if sellers.iter().any(|(household, seller)| {
        in_place.contains(household)
            && WAGE_SELLING
                .iter()
                .zip(&seller.by_relation)
                .any(|(relation, amounts)| {
                    amounts.iter().any(|amount| *amount != 0)
                        && !placed.contains(&(*relation, *household))
                })
    }) {
        return Err(ClassReadingError::Unplaced("WAGE_SELLING"));
    }
    Ok(writes)
}

/// One class's sums over its members, written to its body.
#[derive(Clone, Copy, Debug, Default)]
struct BodyTotals {
    persons: u64,
    given: u128,
    commanded: u128,
}

impl BodyTotals {
    fn add(&mut self, persons: u64, given: u128, commanded: u128) -> Result<(), ClassReadingError> {
        add(&mut self.persons, persons)?;
        self.given = self
            .given
            .checked_add(given)
            .ok_or(ClassReadingError::Arithmetic)?;
        self.commanded = self
            .commanded
            .checked_add(commanded)
            .ok_or(ClassReadingError::Arithmetic)?;
        Ok(())
    }
}

/// The writes of one class's sums to its body: the `CLASS_BODY` node the opening names
/// `class-body-<place>-<relation>`, read fresh each period like its memberships.
fn body_writes(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    hyperedge: HyperedgeId,
    relation: Relation,
    totals: &BodyTotals,
) -> Result<[PendingWrite; 3], ClassReadingError> {
    let body = body_of(graph, context, hyperedge, relation)?;
    let micro_hours = |value: u128| {
        u64::try_from(value)
            .map_err(|_| ClassReadingError::Arithmetic)
            .and_then(exact_amount)
    };
    Ok([
        (BODY_PERSONS, exact_amount(totals.persons)?),
        (BODY_GIVEN, micro_hours(totals.given)?),
        (BODY_COMMANDED, micro_hours(totals.commanded)?),
    ]
    .map(|(field, value)| PendingWrite {
        target: WriteTarget::Node(body),
        field: field.to_owned(),
        op: UpdateOp::Set,
        operand: WriteOperand::Real(value),
    }))
}

/// The `CLASS_BODY` node of a `CLASS` hyperedge of `relation`: the node the opening names
/// `class-body-<place>-<relation>`.
fn body_of(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    hyperedge: HyperedgeId,
    relation: Relation,
) -> Result<NodeId, ClassReadingError> {
    let fips = graph
        .hyperedge_attribute(hyperedge, COUNTY_FIPS)
        .map_err(ClassReadingError::Graph)?;
    if !(fips.is_finite() && fips >= 0.0 && fips.fract() == 0.0 && fips < 100_000.0) {
        return Err(ClassReadingError::Shape(hyperedge));
    }
    let key = StableElementKey::Node {
        scenario: context.resolver.scenario_scope().to_owned(),
        local_name: format!("class-body-{fips:05.0}-{}", relation.tag()),
    };
    material_staffing::resolve_node(graph, context, &key, BODY).map_err(ClassReadingError::Body)
}

/// The `CLASS_BODY` node of a `CLASS` hyperedge, by its place and its relation.
///
/// # Errors
/// Refuses a hyperedge with no readable relation or place, and a body that does not resolve.
pub(crate) fn class_body(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    hyperedge: HyperedgeId,
) -> Result<NodeId, ClassReadingError> {
    let relation = relation(graph, context, hyperedge)?;
    body_of(graph, context, hyperedge, relation)
}

/// One household's amounts in one class relation of its place: persons, hours, income, and the
/// hours its wages brought back with what they cannot see.
///
/// Money-only relations carry no persons, and the lumpen no hours or income. A wage-selling
/// relation carries the household's cells that read it and their shares of its hours back
/// (`wage_sellers`); every other membership reads zero.
fn class_amounts(
    relation: Relation,
    household: NodeId,
    amounts: &Amounts,
    lumpen: &BTreeMap<NodeId, u64>,
    sellers: &BTreeMap<NodeId, Seller>,
) -> [u64; 6] {
    let read =
        |amounts: &BTreeMap<NodeId, u64>| amounts.get(&household).copied().unwrap_or_default();
    match relation {
        Relation::LabourReserve => [read(&amounts.reserve), 0, 0, 0, 0, 0],
        Relation::Lumpen => [read(lumpen), 0, 0, 0, 0, 0],
        Relation::Ownership => [0, 0, read(&amounts.distributions), 0, 0, 0],
        Relation::PublicRevenue => [0, 0, read(&amounts.transfers), 0, 0, 0],
        Relation::Proletariat | Relation::LabourAristocracy => {
            let index = usize::from(relation == Relation::LabourAristocracy);
            sellers
                .get(&household)
                .map_or([0; 6], |seller| seller.by_relation[index])
        }
    }
}

/// The two wage-selling relations, in the order of `wage_sellers`' amounts.
const WAGE_SELLING: [Relation; 2] = [Relation::Proletariat, Relation::LabourAristocracy];

/// One household's amounts in one wage-selling relation: persons, hours on the clock, wages, and
/// micro-hours back through wages, of unknown kind (with its agencies' visits) and of opening units.
type SellerAmounts = [u64; 6];

/// One household's wage-selling relations this period: its amounts in each (`SellerAmounts`, in
/// `WAGE_SELLING` order) and the micro-hours it gave in each, on the clock at the cells that read it
/// and, on the relation that carries them, on agencies' paid visits.
#[derive(Clone, Copy, Debug, Default)]
struct Seller {
    by_relation: [SellerAmounts; 2],
    given: [u128; 2],
}

impl Seller {
    /// The micro-hours the household gave in all: on the clock and on agencies' paid visits. The
    /// wage of a paid visit is among the wages that brought hours back, so its hours are among the
    /// hours given: without them the bribe would be overread.
    fn given(&self) -> Result<u128, ClassReadingError> {
        self.given[0]
            .checked_add(self.given[1])
            .ok_or(ClassReadingError::Arithmetic)
    }

    /// The micro-hours the household gave in `relation`; none outside the wage-selling relations.
    fn given_in(&self, relation: Relation) -> u128 {
        match relation {
            Relation::Proletariat => self.given[0],
            Relation::LabourAristocracy => self.given[1],
            _ => 0,
        }
    }

    /// The sum of one amount over both relations: slot 2 is the household's wages, slot 3 the
    /// micro-hours its wages brought back, each shared exactly over its cells.
    fn total(&self, slot: usize) -> Result<u64, ClassReadingError> {
        self.by_relation[0][slot]
            .checked_add(self.by_relation[1][slot])
            .ok_or(ClassReadingError::Arithmetic)
    }
}

/// Whether a workforce cell reads `LABOUR_ARISTOCRACY`: whether its wages of the period, at the
/// hours each dollar of the household's wages brought back over its window, bring back more
/// micro-hours than it stood on the clock. Cross-multiplied, `wages × window back > hours on the
/// clock × window wages`, so no division rounds and equal is not more.
fn reads_aristocracy(cell: Cell, window: WageSlice) -> Result<bool, ClassReadingError> {
    let back = u128::from(cell.wages)
        .checked_mul(window.back_work)
        .ok_or(ClassReadingError::Arithmetic)?;
    let given = u128::from(cell.hours)
        .checked_mul(MICROS_PER_HOUR)
        .and_then(|hours| hours.checked_mul(window.wages))
        .ok_or(ClassReadingError::Arithmetic)?;
    Ok(back > given)
}

/// `amount` shared over `weights`: each but the last its floor share `amount × weight / total`, in
/// the ledger's form `(amount / total) × weight + ((amount % total) × weight) / total`, and the last
/// the rest, so the shares sum to `amount` exactly. With weights of nothing the last takes all.
fn floor_shares(amount: u128, weights: &[u128]) -> Result<Vec<u128>, ClassReadingError> {
    let total = weights
        .iter()
        .try_fold(0_u128, |sum, weight| sum.checked_add(*weight))
        .ok_or(ClassReadingError::Arithmetic)?;
    let mut shares = Vec::with_capacity(weights.len());
    let mut given = 0_u128;
    for (index, weight) in weights.iter().enumerate() {
        let share = if index + 1 == weights.len() {
            amount
                .checked_sub(given)
                .ok_or(ClassReadingError::Arithmetic)?
        } else {
            // With weights of nothing every floor share is nothing.
            match (amount.checked_div(total), amount.checked_rem(total)) {
                (Some(whole), Some(rest)) => whole
                    .checked_mul(*weight)
                    .zip(rest.checked_mul(*weight))
                    .and_then(|(whole, part)| whole.checked_add(part / total))
                    .ok_or(ClassReadingError::Arithmetic)?,
                _ => 0,
            }
        };
        given = given
            .checked_add(share)
            .ok_or(ClassReadingError::Arithmetic)?;
        shares.push(share);
    }
    Ok(shares)
}

fn hours_amount(value: u128) -> Result<u64, ClassReadingError> {
    u64::try_from(value).map_err(|_| ClassReadingError::Arithmetic)
}

/// Every household that sells labour power or got hours back through wages, with its amounts in
/// `PROLETARIAT` and in `LABOUR_ARISTOCRACY`: each workforce cell's in the relation it reads
/// (`reads_aristocracy`), and the household's hours back, of unknown kind and of opening units
/// shared over its cells by their wages (`floor_shares`). Its agencies' visits are added to the
/// unknown hours of the relation its cell with the largest wages reads. A household with no cell
/// carries these on `PROLETARIAT`.
fn wage_sellers(amounts: &Amounts) -> Result<BTreeMap<NodeId, Seller>, ClassReadingError> {
    let mut cells: BTreeMap<NodeId, Vec<Cell>> = BTreeMap::new();
    // The workforce is keyed by workplace then household, so each household's cells come in
    // workplace order.
    for ((_, household), cell) in &amounts.workforce {
        cells.entry(*household).or_default().push(*cell);
    }
    for household in amounts.wage_hours.keys() {
        cells.entry(*household).or_default();
    }
    let mut sellers = BTreeMap::new();
    for (household, cells) in cells {
        let hours = amounts
            .wage_hours
            .get(&household)
            .copied()
            .unwrap_or_default();
        let window = amounts.windows.get(&household).copied().unwrap_or_default();
        let weights: Vec<u128> = cells.iter().map(|cell| u128::from(cell.wages)).collect();
        let reads = cells
            .iter()
            .map(|cell| reads_aristocracy(*cell, window).map(usize::from))
            .collect::<Result<Vec<_>, _>>()?;
        let mut seller = Seller::default();
        let shared = [hours.commanded, hours.unknown, hours.unmeasured_units]
            .map(|amount| floor_shares(amount, &weights));
        let [commanded, unknown, unmeasured] = shared;
        let (commanded, unknown, unmeasured) = (commanded?, unknown?, unmeasured?);
        for (index, cell) in cells.iter().enumerate() {
            let given = u128::from(cell.hours)
                .checked_mul(MICROS_PER_HOUR)
                .ok_or(ClassReadingError::Arithmetic)?;
            seller.given[reads[index]] = seller.given[reads[index]]
                .checked_add(given)
                .ok_or(ClassReadingError::Arithmetic)?;
            let row = &mut seller.by_relation[reads[index]];
            for (slot, value) in [
                (0, cell.employed),
                (1, cell.hours),
                (2, cell.wages),
                (3, hours_amount(commanded[index])?),
                (4, hours_amount(unknown[index])?),
                (5, hours_amount(unmeasured[index])?),
            ] {
                add(&mut row[slot], value)?;
            }
        }
        // The largest wages, the first in workplace order among equals; with no cell, PROLETARIAT.
        let largest = cells
            .iter()
            .enumerate()
            .rev()
            .max_by_key(|(_, cell)| cell.wages)
            .map_or(0, |(index, _)| reads[index]);
        let row = &mut seller.by_relation[largest];
        if cells.is_empty() {
            row[3] = hours_amount(hours.commanded)?;
            row[4] = hours_amount(hours.unknown)?;
            row[5] = hours_amount(hours.unmeasured_units)?;
        }
        add(&mut row[4], hours_amount(hours.visited)?)?;
        // The visits' hours are given where they are written, beside the unknown hours.
        seller.given[largest] = seller.given[largest]
            .checked_add(hours.visited)
            .ok_or(ClassReadingError::Arithmetic)?;
        sellers.insert(household, seller);
    }
    Ok(sellers)
}

#[cfg(test)]
#[path = "class_reading_tests.rs"]
mod tests;
