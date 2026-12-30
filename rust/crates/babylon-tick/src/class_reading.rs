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
//! Each workforce cell, one household group's relation to one workplace, is split person by person (ADR425 C2): those
//! whose pay commands more labour over the world than all the labour they give stand in `LABOUR_ARISTOCRACY`, the rest
//! in `PROLETARIAT` (`crate::transfer`). One group stands in both relations of its place wherever its workplaces pay
//! some of its people above the line and some below it, each relation carrying its own people, hours and wages. The
//! hours a class gave count the work at home that goes with its hours on the clock.
//!
//! The lumpen carry a position beside a relation: each place's household groups are banded by the
//! rule of thirds of the County Review roster, computed fresh from the period's closing households
//! and staffing, and only the bottom 50% can read `LUMPEN`.

use crate::company_graph;
use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext,
};
use crate::material_world::PlaceMoves;
use crate::transfer::{HouseholdReading, TransferError, TransferReading, WorkReading};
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
    HouseholdLifecycleReceipt, LaborCompensation, MemberLaborUseReceipt, PublicBudgetReceipt,
    SiteId, StaffingMemberId, StaffingMemberReceipt, WageAccrualReceipt,
};
use babylon_practice_contract::{
    Band, BandGroup, BandPlace, CountyReviewError, GroupKind, OpeningCrew,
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
    /// Each household's closing ages and households: the working-age count and the band weights.
    pub household_lifecycle: &'a [HouseholdLifecycleReceipt],
    /// Who lived off the transfer this period.
    pub transfer: &'a TransferReading,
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
    /// Who lives off the transfer could not be read.
    Transfer(TransferError),
    /// The graph carries the class layer and the register no memory of it, or the other way round.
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

/// What one household group's income this period owes to the order rather than to its own labour, and how its people
/// stand at their workplaces, as the class orientation reads them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HouseholdStake {
    /// Its hours on the clock for a wage.
    pub clock: u64,
    /// Those of them worked by people who live off the transfer.
    pub clock_over: u64,
    /// What those people were paid beyond their own hours, in micro-units.
    pub gain: u128,
    /// Ownership distributions, in micro-units.
    pub distributions: u64,
    /// Public budget transfers, in micro-units.
    pub transfers: u64,
    /// Its people at work, by workplace.
    pub at_work: BTreeMap<SiteId, Crew>,
}

/// One household group's people at one workplace.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crew {
    /// All of them.
    pub people: u64,
    /// Those who live off the transfer.
    pub over: u64,
    /// Those who work for themselves, or unpaid for their family's business: they live off a business and not off a
    /// wage.
    pub own: u64,
}

impl Crew {
    /// Those who work for a wage.
    #[must_use]
    pub const fn waged(self) -> u64 {
        self.people.saturating_sub(self.own)
    }

    /// Those who work for a wage and whom the transfer misses.
    #[must_use]
    pub const fn left_out(self) -> u64 {
        self.waged().saturating_sub(self.over)
    }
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
    let stakes = stakes(&amounts);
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
fn stakes(amounts: &Amounts) -> BTreeMap<NodeId, HouseholdStake> {
    let mut stakes: BTreeMap<NodeId, HouseholdStake> = BTreeMap::new();
    for (household, read) in &amounts.transfer {
        let stake = stakes.entry(*household).or_default();
        (stake.clock, stake.clock_over, stake.gain) = (read.clock, read.clock_over, read.gain);
    }
    for ((workplace, household), cell) in &amounts.workforce {
        if let (Some(site), true) = (amounts.sites.get(workplace), cell.employed > 0) {
            let stake = stakes.entry(*household).or_default();
            stake.at_work.insert(*site, cell.crew());
        }
    }
    for (household, paid) in &amounts.distributions {
        stakes.entry(*household).or_default().distributions = *paid;
    }
    for (household, paid) in &amounts.transfers {
        stakes.entry(*household).or_default().transfers = *paid;
    }
    stakes
}

/// Whether the graph carries the class hypergraph, so a period's reading reads anything.
#[must_use]
pub fn has_class_layer(graph: &impl GraphSubstrate) -> bool {
    !graph.hyperedges(CLASS).is_empty()
}

const WORKFORCE: &str = "WORKFORCE";
const OWNERS: &str = "OWNERS";
pub(crate) const CLASS: &str = "CLASS";
const RELATION: &str = "class/relation";
const EMPLOYED: &str = "workforce/employed";
const WORKFORCE_HOURS: &str = "workforce/hours";
const WAGES: &str = "workforce/wages";
/// A workforce membership's people whom the transfer misses: paid at or below their household group's line.
const LEFT_OUT: &str = "workforce/left-out";
const DISTRIBUTIONS: &str = "owners/distributions";
pub(crate) const PERSONS: &str = "class/persons";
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
/// The hours a class body's members gave: on the clock and at home with it.
const BODY_GIVEN: &str = "class-body/hours-given";
/// The hours that its members' wages command over the world.
const BODY_COMMANDED: &str = "class-body/hours-commanded";
const BODY_FIELDS: [(&str, BslType); 3] = [
    (BODY_PERSONS, BslType::Int),
    (BODY_GIVEN, BslType::Real),
    (BODY_COMMANDED, BslType::Real),
];

/// Every membership field the reading writes, with its declared scalar type.
/// The fields that carry money: each is written to the membership's exact Currency lane.
const MONEY_FIELDS: [&str; 3] = [WAGES, DISTRIBUTIONS, INCOME];

const MEMBER_FIELDS: [(&str, BslType); 9] = [
    (EMPLOYED, BslType::Int),
    (LEFT_OUT, BslType::Int),
    (WORKFORCE_HOURS, BslType::Real),
    (WAGES, BslType::Currency),
    (DISTRIBUTIONS, BslType::Currency),
    (PERSONS, BslType::Int),
    (CLASS_HOURS, BslType::Real),
    (INCOME, BslType::Currency),
    (COMMANDED, BslType::Real),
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
pub(crate) enum Relation {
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
    /// Those of them who work for themselves, or unpaid for their family's business.
    own: u64,
    reserve: u64,
    hours: u64,
    wages: u64,
    /// How its people split at their group's line. People hired as the period closed stand as those whom the workplace
    /// paid in it; all are under the line where it paid nobody.
    read: WorkReading,
}

impl Cell {
    fn crew(self) -> Crew {
        Crew {
            people: self.employed,
            over: self.read.living_off_it(self.employed - self.own),
            own: self.own,
        }
    }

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

/// The period's receipts summed onto graph nodes.
#[derive(Default)]
struct Amounts {
    workforce: BTreeMap<(NodeId, NodeId), Cell>,
    owners: BTreeMap<(NodeId, NodeId), u64>,
    reserve: BTreeMap<NodeId, u64>,
    distributions: BTreeMap<NodeId, u64>,
    /// Each household's people who work for themselves, or unpaid for their family's business.
    own: BTreeMap<NodeId, u64>,
    /// The hours those people were on the clock.
    own_hours: BTreeMap<NodeId, u64>,
    /// The micro-hours those people gave, at home included.
    own_given: BTreeMap<NodeId, u128>,
    transfers: BTreeMap<NodeId, u64>,
    residents: BTreeMap<NodeId, Residents>,
    /// Each household's staffing members, with their closing people at work and in reserve.
    crews: BTreeMap<NodeId, BTreeMap<StaffingMemberId, (u64, u64)>>,
    /// What each household group on the clock gave and got.
    transfer: BTreeMap<NodeId, HouseholdReading>,
    /// Each workplace's site, by its node.
    sites: BTreeMap<NodeId, SiteId>,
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
        let mut amounts = Self {
            sites: sites.iter().map(|(site, node)| (*node, *site)).collect(),
            ..Self::default()
        };
        // A member's receipt closes it before the moves between places; the reading counts people where
        // the moves left them.
        let moves =
            PlaceMoves::new(receipts.adjustments).map_err(|_| ClassReadingError::Arithmetic)?;
        let for_themselves: BTreeSet<_> = receipts
            .member_labor_use
            .iter()
            .filter(|row| !matches!(row.compensation, LaborCompensation::Wage(_)))
            .map(|row| row.member_id)
            .collect();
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
            if for_themselves.contains(&row.member.member_id()) {
                add(&mut cell.own, employed)?;
                add(amounts.own.entry(household).or_default(), employed)?;
            }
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
        amounts.read_transfer(receipts.transfer, &site, &home)?;
        for row in receipts.member_labor_use {
            // Hours on the clock, worked or idle (ADR322 H4): the attended hours. Unattended
            // hours were planned but never funded, so no one stood on the clock for them.
            let household = home(row.payee)?;
            let cell = amounts
                .workforce
                .entry((site(row.site_id)?, household))
                .or_default();
            add(&mut cell.hours, row.attended_hours)?;
            if !matches!(row.compensation, LaborCompensation::Wage(_)) {
                let hours = amounts.own_hours.entry(household).or_default();
                add(hours, row.attended_hours)?;
            }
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
        amounts.read_money_without_work(graph, context, receipts, &home)?;
        Ok(amounts)
    }

    /// What owners were paid out of their companies' profit, and what the State paid each household.
    fn read_money_without_work(
        &mut self,
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        receipts: ClassReceipts<'_>,
        home: &impl Fn(FinalDemandPrincipalId) -> Result<NodeId, ClassReadingError>,
    ) -> Result<(), ClassReadingError> {
        let mut companies = BTreeMap::new();
        for row in receipts.company_distributions {
            let AccountId::Household(beneficiary) = row.beneficiary else {
                continue;
            };
            let household = home(beneficiary)?;
            let company = company_node(graph, context, &mut companies, row.company)?;
            let paid = micro_units(row.paid)?;
            add(self.owners.entry((company, household)).or_default(), paid)?;
            add(self.distributions.entry(household).or_default(), paid)?;
        }
        for row in receipts.public_budgets {
            if let AccountId::Household(recipient) = row.recipient {
                add(
                    self.transfers.entry(home(recipient)?).or_default(),
                    micro_units(row.paid)?,
                )?;
            }
        }
        Ok(())
    }

    /// Who lives off the transfer, by household and by workplace.
    fn read_transfer(
        &mut self,
        transfer: &TransferReading,
        site: &impl Fn(SiteId) -> Result<NodeId, ClassReadingError>,
        home: &impl Fn(FinalDemandPrincipalId) -> Result<NodeId, ClassReadingError>,
    ) -> Result<(), ClassReadingError> {
        for (principal, read) in &transfer.households {
            self.transfer.insert(home(*principal)?, *read);
        }
        for (principal, given) in &transfer.for_themselves {
            self.own_given.insert(home(*principal)?, *given);
        }
        for ((workplace, principal), read) in &transfer.work {
            let key = (site(*workplace)?, home(*principal)?);
            self.workforce.entry(key).or_default().read = *read;
        }
        let mut hired = BTreeMap::new();
        for (workplace, read) in &transfer.newly_hired {
            hired.insert(site(*workplace)?, *read);
        }
        for ((workplace, _), cell) in &mut self.workforce {
            if let (false, Some(read)) = (cell.read.was_paid(), hired.get(workplace)) {
                cell.read = *read;
            }
        }
        Ok(())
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

/// The relation a `CLASS` hyperedge stands for.
pub(crate) fn relation(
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

/// A household group's lumpen, as the classes of the closed period hold them on the graph.
pub(crate) fn lumpen_of(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    household: NodeId,
) -> Result<u64, ClassReadingError> {
    let mut persons = 0;
    let classes = graph
        .hyperedges_of(household, CLASS)
        .map_err(ClassReadingError::Graph)?;
    for class in classes {
        if relation(graph, context, class)? != Relation::Lumpen {
            continue;
        }
        let held = graph
            .membership_attribute(class, household, PERSONS)
            .map_err(ClassReadingError::Graph)?;
        let held = company_graph::whole_number(held).ok_or(ClassReadingError::Arithmetic)?;
        add(&mut persons, held)?;
    }
    Ok(persons)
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
/// person in the labour force is read as excluded. Its excluded adults are the part of them that the labour market
/// shuts out: a disability keeps them from work, or no housework, study, passing illness or retirement does
/// (`SHUT_OUT_BPS`). They are apportioned over the group's households in the bottom 50% and above it by largest
/// remainder, so a group that straddles the line gives the bottom 50% exactly its households' share and the top
/// tenth none.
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

/// Of every 10,000 working-age adults outside work and the job search, those who gave no reason for it that is a
/// relation to labour or a rest from it: neither housework, study, illness or disability, nor retirement (ADR372).
/// Observed: BLS, "Why did labor force nonparticipation increase from 1999 to 2022?", Monthly Labor Review, 2024,
/// table 2, ages 20 to 64 in 2022: 2,521 thousand of 39,394 thousand gave other reasons, those who could not find
/// work among them.
const WITHOUT_A_REASON_BPS: u64 = 640;

/// Of every 10,000 of the same adults, those whom a disability keeps from work. The Director, 2026-12-24: disabled
/// people are "excluded from access to the labor market" (R261224-the-lumpen-is-shut-out-of-steady-work). Observed:
/// the Census Bureau's Current Population Survey, the mean of the twelve basic monthly files of 2022, ages 20 to 64:
/// 11,221 thousand of 43,081 thousand outside the labour force. 10,151 thousand have a disability that prevents any
/// work for the next six months (`PEMLR` 6) and 1,070 thousand name disability as their situation (`PENLFACT` 1).
/// The 552 thousand who are ill (`PENLFACT` 2) and the retired (`PEMLR` 5) are not among them.
const KEPT_FROM_WORK_BY_DISABILITY_BPS: u64 = 2_605;

/// Of every 10,000 working-age adults outside work and the job search, those shut out of the labour market.
const SHUT_OUT_BPS: u64 = WITHOUT_A_REASON_BPS + KEPT_FROM_WORK_BY_DISABILITY_BPS;

/// One group's lumpen: its working-age adults outside work and the job search whom the labour market shuts out,
/// apportioned over its `bottom` 50% households and those `above` the line.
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
    let excluded = first_part(outside, [SHUT_OUT_BPS, 10_000 - SHUT_OUT_BPS])?;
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
                (LEFT_OUT, cell.crew().left_out()),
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
            for (field, value) in [PERSONS, CLASS_HOURS, INCOME, COMMANDED]
                .into_iter()
                .zip(values)
            {
                writes.push(write(hyperedge, household, field, value)?);
            }
            let given = given_in(relation, household, &amounts, &sellers)?;
            totals.add(values[0], given, values[3])?;
        }
        writes.extend(body_writes(graph, context, hyperedge, relation, &totals)?);
    }
    for (relation, amounts, family) in [
        (Relation::LabourReserve, &amounts.reserve, "LABOUR_RESERVE"),
        (Relation::Ownership, &amounts.distributions, "OWNERSHIP"),
        (Relation::Ownership, &amounts.own, "OWNERSHIP"),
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
    /// In whole hours.
    given: u64,
    /// In whole hours.
    commanded: u64,
}

impl BodyTotals {
    fn add(&mut self, persons: u64, given: u64, commanded: u64) -> Result<(), ClassReadingError> {
        add(&mut self.persons, persons)?;
        add(&mut self.given, given)?;
        add(&mut self.commanded, commanded)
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
    Ok([
        (BODY_PERSONS, exact_amount(totals.persons)?),
        (BODY_GIVEN, exact_amount(totals.given)?),
        (BODY_COMMANDED, exact_amount(totals.commanded)?),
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

/// One household's amounts in one class relation of its place: persons, hours on the clock, income, and the hours its
/// wages command over the world.
///
/// Money-only relations carry no persons, and the lumpen no hours or income. A wage-selling relation carries the
/// household's part on its side of the line at every workplace (`wage_sellers`); every other membership reads zero.
fn class_amounts(
    relation: Relation,
    household: NodeId,
    amounts: &Amounts,
    lumpen: &BTreeMap<NodeId, u64>,
    sellers: &BTreeMap<NodeId, Seller>,
) -> SellerAmounts {
    let read =
        |amounts: &BTreeMap<NodeId, u64>| amounts.get(&household).copied().unwrap_or_default();
    match relation {
        Relation::LabourReserve => [read(&amounts.reserve), 0, 0, 0],
        Relation::Lumpen => [read(lumpen), 0, 0, 0],
        Relation::Ownership => [
            read(&amounts.own),
            read(&amounts.own_hours),
            read(&amounts.distributions),
            0,
        ],
        Relation::PublicRevenue => [0, 0, read(&amounts.transfers), 0],
        Relation::Proletariat | Relation::LabourAristocracy => {
            let index = usize::from(relation == Relation::LabourAristocracy);
            sellers
                .get(&household)
                .map_or([0; 4], |seller| seller.by_relation[index])
        }
    }
}

/// The whole hours a household gave in `relation`, on the clock and at home with it.
fn given_in(
    relation: Relation,
    household: NodeId,
    amounts: &Amounts,
    sellers: &BTreeMap<NodeId, Seller>,
) -> Result<u64, ClassReadingError> {
    if relation == Relation::Ownership {
        return whole_hours(
            amounts
                .own_given
                .get(&household)
                .copied()
                .unwrap_or_default(),
        );
    }
    sellers
        .get(&household)
        .map_or(Ok(0), |seller| seller.given_in(relation))
}

/// The two wage-selling relations, in the order of `wage_sellers`' amounts.
const WAGE_SELLING: [Relation; 2] = [Relation::Proletariat, Relation::LabourAristocracy];

/// One household's amounts in one wage-selling relation: persons, hours on the clock, wages, and the hours those wages
/// command over the world.
type SellerAmounts = [u64; 4];

/// One household's wage-selling relations this period: its amounts in each (`SellerAmounts`, in `WAGE_SELLING`
/// order), and the micro-hours it gave and commanded in each.
#[derive(Clone, Copy, Debug, Default)]
struct Seller {
    by_relation: [SellerAmounts; 2],
    given: [u128; 2],
    commanded: [u128; 2],
}

impl Seller {
    /// The whole hours the household gave in `relation`; none outside the wage-selling relations.
    fn given_in(&self, relation: Relation) -> Result<u64, ClassReadingError> {
        match relation {
            Relation::Proletariat => whole_hours(self.given[0]),
            Relation::LabourAristocracy => whole_hours(self.given[1]),
            _ => Ok(0),
        }
    }
}

/// Micro-hours as whole hours, rounded down.
fn whole_hours(micros: u128) -> Result<u64, ClassReadingError> {
    u64::try_from(micros / 1_000_000).map_err(|_| ClassReadingError::Arithmetic)
}

/// Every household that sells labour power, with its amounts in `PROLETARIAT` and in `LABOUR_ARISTOCRACY`: at each
/// workplace, its people on each side of its line.
fn wage_sellers(amounts: &Amounts) -> Result<BTreeMap<NodeId, Seller>, ClassReadingError> {
    let mut sellers = BTreeMap::<NodeId, Seller>::new();
    for ((_, household), cell) in &amounts.workforce {
        let seller = sellers.entry(*household).or_default();
        let crew = cell.crew();
        for (index, (people, part)) in [
            (crew.left_out(), cell.read.under),
            (crew.over, cell.read.over),
        ]
        .into_iter()
        .enumerate()
        {
            let row = &mut seller.by_relation[index];
            for (slot, value) in [(0, people), (1, part.hours), (2, part.wages)] {
                add(&mut row[slot], value)?;
            }
            for (total, micros) in [
                (&mut seller.given[index], part.given),
                (&mut seller.commanded[index], part.commanded),
            ] {
                *total = total
                    .checked_add(micros)
                    .ok_or(ClassReadingError::Arithmetic)?;
            }
        }
    }
    for seller in sellers.values_mut() {
        for (row, micros) in seller.by_relation.iter_mut().zip(seller.commanded) {
            row[3] = whole_hours(micros)?;
        }
    }
    Ok(sellers)
}

#[cfg(test)]
#[path = "class_reading_tests.rs"]
mod tests;
