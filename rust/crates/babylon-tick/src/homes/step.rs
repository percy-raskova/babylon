//! Homes, landlords and rent on the game's graph (ADR430, carrying out ADR315).
//!
//! A landlord is a `LANDLORD` node, an organization that owns homes. Its `TENANCY` hyperedge joins it to the
//! household groups that rent from it, each membership holding how many homes, how many of them are behind on
//! rent at each step of the law, and what they owe. Its `HOLDERS` hyperedge joins it to the households that own
//! it, and a `MORTGAGE` hyperedge joins a lender's company to the landlords that owe it. A place's
//! `HOUSING_COURT` node holds the court's figures and those of the fights, which a mod can change.
//!
//! What a landlord does is decided by its rules in BSL (`content/scenarios/national/homes.bsl`) at the end of
//! a period: the rent it asks, the rent of its tenants, whether it files on those behind and whether it gives
//! way to a strike. This step only counts: it reads the homes off the graph as the next period opens, the close
//! collects the rent before a tenant buys anything ([`Book::open`]), and after the close it moves the tenancies
//! along the law's steps ([`Book::close`]) and writes every figure back through the observed write log. A graph with no `TENANCY` hyperedge reads and writes nothing.

use super::loans::{
    self, Market, EARNS, EQUITY, EQUITY_BEFORE, LATE, LOAN_COUNTS, LOAN_MONEY, MARKET_COUNTS,
    PRICE, REDEEMING, STAKE_COUNTS, WORTH,
};
use super::waiting::{self, AFTER_COUNTS, LOOKING, PRICED_OUT, SPREAD, WAIT_COUNTS};
use crate::class_orientation::HomeStanding;
use crate::company_graph;
use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext, StaffingNodeBinding,
    EMPLOYED_POPULATION, RESERVE_POPULATION,
};
use crate::material_world::{MaterialWorldRegister, PreparedMaterialWorld};
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::evaluator::EvalError;
use babylon_bsl::structural_verbs::{
    EffectExecutor, PendingWrite, UpdateOp, WriteOperand, WriteTarget,
};
use babylon_bsl::types::BslType;
use babylon_bsl::write_log::CollectingWriteLog;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphError, GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, CompanyId, FinalDemandPrincipalId, HomeOwners, HomesBook as Book,
    HomesDoor, HomesDoorAt, HomesGroup as Group, HomesLandlord as Landlord,
    HomesTenancy as Tenancy, HomesTerms as Terms, HouseholdLifecycleReceipt, LandlordDecided,
    MaterialCircuitError, MaterialCircuitState, OrganizationAccountId, StrikeEnd,
};
use babylon_practice_contract::{
    OrganizerConfig, OrganizerLandlord, OrganizerRentStrikeEnd, OrganizerTenantAct,
    OrganizerTenantActKind,
};
use std::collections::BTreeMap;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::result::Result as StdResult;

/// The native composition's governed rule identity.
pub const HOMES_ID: &str = "homes/period";

pub const LANDLORD: &str = "LANDLORD";
/// The fields of a landlord that a reading of its county takes: where it lets, the homes on strike, the rent of
/// a sitting tenant and the rent collected in the period.
pub const LANDLORD_COUNTY: &str = "landlord/county-fips";
pub const LANDLORD_STRIKING: &str = "landlord/striking";
pub const LANDLORD_SITTING_RENT: &str = "landlord/sitting-rent";
pub const LANDLORD_COLLECTED: &str = "landlord/collected";
pub const TENANCY: &str = "TENANCY";
pub const HOLDERS: &str = "HOLDERS";
pub const MORTGAGE: &str = "MORTGAGE";
pub const HOUSING_COURT: &str = "HOUSING_COURT";

/// A household's homes, written on its node where the graph holds a place's homes.
pub const OWNED_HOMES: &str = "household/owned-homes";
pub const UNHOUSED: &str = "household/unhoused";
/// An owner household's share of a landlord.
pub const SHARE: &str = "holders/share";

/// Whole-number fields of a landlord, in declaration order.
pub const LANDLORD_COUNTS: [&str; 22] = [
    LANDLORD_COUNTY,
    "landlord/company",
    "landlord/homes",
    "landlord/let",
    "landlord/empty",
    "landlord/late",
    LANDLORD_STRIKING,
    "landlord/strike-periods",
    "landlord/missed",
    "landlord/receiver",
    "landlord/files",
    "landlord/gives-way",
    "landlord/buys",
    "landlord/filings",
    "landlord/orders",
    "landlord/evicted",
    "landlord/turned-away",
    "landlord/stood-empty",
    "landlord/bought",
    "landlord/homes-for-sale",
    "landlord/closed-to-a-record-bps",
    "landlord/open-empty",
];
/// How the last rent strike ended: 0 none this period, 1 won, 2 lost in court, 3 ended by the tenants.
pub const STRIKE_END: &str = "landlord/strike-end";
/// Money fields of a landlord.
pub const LANDLORD_MONEY: [&str; 13] = [
    "landlord/asking-rent",
    LANDLORD_SITTING_RENT,
    "landlord/floor-rent",
    "landlord/mortgage-due",
    "landlord/reserve",
    "landlord/cash",
    LANDLORD_COLLECTED,
    "landlord/taken",
    "landlord/owed",
    "landlord/mean-owed",
    "landlord/withheld",
    "landlord/home-price",
    "landlord/home-worth",
];
pub const TENANCY_COUNTS: [&str; 9] = [
    "tenancy/homes",
    "tenancy/late",
    "tenancy/filed",
    "tenancy/ordered",
    "tenancy/committee",
    "tenancy/striking",
    "tenancy/evicted",
    "tenancy/moved-in",
    "tenancy/stopped",
];
pub const TENANCY_MONEY: [&str; 4] = [
    "tenancy/owed-late",
    "tenancy/owed-filed",
    "tenancy/owed-ordered",
    "tenancy/held",
];
pub const COURT_COUNTS: [&str; 9] = [
    "housing-court/removals",
    "housing-court/rent-share-bps",
    "housing-court/catch-up-bps",
    "housing-court/strike-cut-bps",
    "housing-court/court-periods",
    "housing-court/lender-periods",
    "housing-court/meeting-homes",
    "housing-court/officer-hours",
    "housing-court/neighbor-hours",
];

/// Closed refusals of the homes step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomesError {
    /// A field the step writes is undeclared or has another type.
    Field(&'static str),
    Graph(GraphError),
    Node(MaterialStaffingError),
    /// A hyperedge's members are not the shape its type declares.
    Shape(HyperedgeId),
    /// A landlord without a tenancy, a court or a lender's company it names.
    Missing(&'static str),
    /// A stored count is not a whole number at or above zero, or money is below zero.
    Stored(String),
    /// The state holds no money, or no account the homes need.
    Money,
    Book(MaterialCircuitError),
    Effect(String),
    Audit(ContractError),
}

impl std::fmt::Display for HomesError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "the homes of the period refused: {self:?}")
    }
}

impl std::error::Error for HomesError {}

impl From<MaterialCircuitError> for HomesError {
    fn from(error: MaterialCircuitError) -> Self {
        Self::Book(error)
    }
}
impl From<GraphError> for HomesError {
    fn from(error: GraphError) -> Self {
        Self::Graph(error)
    }
}
impl From<MaterialStaffingError> for HomesError {
    fn from(error: MaterialStaffingError) -> Self {
        Self::Node(error)
    }
}
impl From<EvalError> for HomesError {
    fn from(error: EvalError) -> Self {
        Self::Effect(error.message)
    }
}

pub(crate) type Result<T> = StdResult<T, HomesError>;

fn account(domain: &str, scope: &str, landlord: &str) -> OrganizationAccountId {
    let text = format!("babylon.{domain}.v1\0{scope}\0{landlord}");
    OrganizationAccountId::from_bytes(content_digest::sha256_of(text.as_bytes()))
}

/// The actor identity of the landlord with this key, as every organization of a campaign gets its own from its
/// key: the first eight bytes of the key's digest (ADR420, K1). None for a key without canonical bytes.
#[must_use]
pub fn landlord_actor(key: &StableElementKey) -> Option<u64> {
    let digest = content_digest::sha256_of(&key.canonical_bytes().ok()?);
    let (id, _) = digest.split_first_chunk::<8>()?;
    Some(u64::from_be_bytes(*id)).filter(|id| *id != 0)
}

/// The account of the landlord whose node is named `landlord`.
#[must_use]
pub fn landlord_account(scope: &str, landlord: &str) -> OrganizationAccountId {
    account("landlord-account", scope, landlord)
}

/// The account a rent strike against that landlord pays into.
#[must_use]
pub fn strike_account(scope: &str, landlord: &str) -> OrganizationAccountId {
    account("rent-strike-account", scope, landlord)
}

/// Where a landlord and its tenancy stand on the graph.
pub(crate) struct Place {
    pub(crate) node: NodeId,
    pub(crate) actor: u64,
    county: u64,
    company: u64,
    tenancy: HyperedgeId,
}

/// The homes for sale, their price, and what one is worth to a landlord.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Offer {
    for_sale: u64,
    price: i128,
    worth: i128,
}

/// A place's homes as the period opened, with where each figure stands on the graph.
pub struct Homes {
    pub book: Book,
    pub(crate) places: Vec<Place>,
    pub(super) groups: Vec<NodeId>,
    pub(super) market: Option<Market>,
}

pub(crate) fn whole(value: f64, field: &str) -> Result<u64> {
    let refused = || HomesError::Stored(field.to_owned());
    if value < 0.0 || value.fract() != 0.0 {
        return Err(refused());
    }
    format!("{value:.0}").parse().map_err(|_| refused())
}

pub(crate) fn node_count(graph: &impl GraphSubstrate, node: NodeId, field: &str) -> Result<u64> {
    whole(graph.node_attribute(node, field)?, field)
}

pub(crate) fn node_money(graph: &impl GraphSubstrate, node: NodeId, field: &str) -> Result<i128> {
    Ok(graph.node_attribute_currency(node, field)?.micro_units())
}

/// A hyperedge's one member of `anchor`, and its other members, all of `others`.
pub(crate) fn anchored(
    graph: &impl GraphSubstrate,
    hyperedge: HyperedgeId,
    anchor: &str,
    others: &str,
) -> Result<(NodeId, Vec<NodeId>)> {
    let mut one = None;
    let mut rest = Vec::new();
    for node in graph.members_of(hyperedge)? {
        let kind = graph.node_type_of(node)?;
        if kind == others {
            rest.push(node);
        } else if kind == anchor && one.is_none() {
            one = Some(node);
        } else {
            return Err(HomesError::Shape(hyperedge));
        }
    }
    Ok((one.ok_or(HomesError::Shape(hyperedge))?, rest))
}

/// Of each group's people at work or looking for work, those looking, read from its staffing members' nodes: a pair
/// for each of `groups`, in their order.
pub(crate) fn out_of_work(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    groups: impl Iterator<Item = FinalDemandPrincipalId>,
) -> Result<Vec<(u64, u64)>> {
    let at: BTreeMap<FinalDemandPrincipalId, usize> = groups
        .enumerate()
        .map(|(at, principal)| (principal, at))
        .collect();
    let mut pairs = vec![(0, 0); at.len()];
    for member in composition
        .bindings()
        .iter()
        .flat_map(StaffingNodeBinding::members)
    {
        let Some(at) = at.get(&member.member().household_id()) else {
            continue;
        };
        let node =
            material_staffing::resolve_node(graph, context, member.subject(), "SOCIAL_CLASS")?;
        let working = node_count(graph, node, EMPLOYED_POPULATION)?;
        let looking = node_count(graph, node, RESERVE_POPULATION)?;
        let (idle, workforce) = &mut pairs[*at];
        *idle += looking;
        *workforce += working + looking;
    }
    Ok(pairs)
}

fn node_name(context: StaffingEffectContext<'_>, node: NodeId) -> Result<String> {
    let key = context
        .resolver
        .node_key(node)
        .map_err(|error| HomesError::Node(error.into()))?;
    let StableElementKey::Node { local_name, .. } = key else {
        return Err(HomesError::Missing("a node's own name"));
    };
    Ok(local_name.clone())
}

/// The companies with an account of their own, by the name of their node.
fn companies(
    context: StaffingEffectContext<'_>,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<String, CompanyId>> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(HomesError::Money);
    };
    let scope = context.resolver.scenario_scope();
    let mut companies = BTreeMap::new();
    for (id, _) in economy.book.cash_accounts() {
        if let AccountId::Company(company) = id {
            if let StableElementKey::Node { local_name, .. } =
                company_graph::company_key(scope, *company)
            {
                companies.insert(local_name, *company);
            }
        }
    }
    Ok(companies)
}

/// The company a lender's node stands for.
fn lender_company(
    context: StaffingEffectContext<'_>,
    companies: &BTreeMap<String, CompanyId>,
    node: NodeId,
) -> Result<CompanyId> {
    companies
        .get(&node_name(context, node)?)
        .copied()
        .ok_or(HomesError::Missing("a lender's company"))
}

/// The company of each landlord's lender.
fn lenders(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    companies: &BTreeMap<String, CompanyId>,
) -> Result<BTreeMap<NodeId, CompanyId>> {
    let mut rows = BTreeMap::new();
    for hyperedge in graph.hyperedges(MORTGAGE) {
        let (lender, landlords) = anchored(graph, hyperedge, "ORGANIZATION", LANDLORD)?;
        let company = lender_company(context, companies, lender)?;
        for landlord in landlords {
            if rows.insert(landlord, company).is_some() {
                return Err(HomesError::Shape(hyperedge));
            }
        }
    }
    Ok(rows)
}

fn terms(graph: &impl GraphSubstrate) -> Result<Terms> {
    let [court] = graph.nodes(HOUSING_COURT)[..] else {
        return Err(HomesError::Missing("one housing court"));
    };
    let [removals, rent_share_bps, catch_up_bps, strike_cut_bps, court_periods, lender_periods, meeting_homes, officer_hours, neighbor_hours] =
        COURT_COUNTS.map(|field| node_count(graph, court, field));
    Ok(Terms {
        removals: removals?,
        rent_share_bps: rent_share_bps?,
        catch_up_bps: catch_up_bps?,
        strike_cut_bps: strike_cut_bps?,
        court_periods: court_periods?,
        lender_periods: lender_periods?,
        meeting_homes: meeting_homes?,
        officer_hours: officer_hours?,
        neighbor_hours: neighbor_hours?,
        after: waiting::terms(graph, court)?,
    })
}

/// Refuse a field that is undeclared, of another type, or not a member's where it should be.
pub(crate) fn declared(
    context: StaffingEffectContext<'_>,
    field: &'static str,
    ty: &BslType,
    member: bool,
) -> Result<()> {
    let known = context
        .types
        .fields
        .get(field)
        .is_some_and(|row| row.ty == *ty);
    if known && context.types.membership_fields.contains_key(field) == member {
        Ok(())
    } else {
        Err(HomesError::Field(field))
    }
}

fn validate_fields(context: StaffingEffectContext<'_>) -> Result<()> {
    let declared = |field, ty: BslType, member| declared(context, field, &ty, member);
    for field in LANDLORD_COUNTS
        .into_iter()
        .chain(COURT_COUNTS)
        .chain(MARKET_COUNTS)
        .chain([STRIKE_END, OWNED_HOMES, UNHOUSED])
        .chain(AFTER_COUNTS)
        .chain(SPREAD)
        .chain(LOOKING)
        .chain(PRICED_OUT)
        .chain(WAIT_COUNTS)
        .chain(STAKE_COUNTS)
    {
        declared(field, BslType::Int, false)?;
    }
    for field in LANDLORD_MONEY
        .into_iter()
        .chain([PRICE, EARNS, WORTH, EQUITY, EQUITY_BEFORE])
    {
        declared(field, BslType::Currency, false)?;
    }
    for field in TENANCY_COUNTS
        .into_iter()
        .chain([SHARE])
        .chain(LOAN_COUNTS)
        .chain(LATE)
        .chain(REDEEMING)
    {
        declared(field, BslType::Int, true)?;
    }
    for field in TENANCY_MONEY.into_iter().chain(LOAN_MONEY) {
        declared(field, BslType::Currency, true)?;
    }
    Ok(())
}

/// The account a household node keeps its money in.
fn account_of(
    principals: &BTreeMap<NodeId, FinalDemandPrincipalId>,
    node: NodeId,
) -> Result<FinalDemandPrincipalId> {
    principals
        .get(&node)
        .copied()
        .ok_or(HomesError::Missing("a household's account"))
}

/// Each landlord's owners, with the share each holds.
fn holders(
    graph: &impl GraphSubstrate,
    principals: &BTreeMap<NodeId, FinalDemandPrincipalId>,
) -> Result<BTreeMap<NodeId, Vec<(FinalDemandPrincipalId, u64)>>> {
    let mut owners = BTreeMap::new();
    for hyperedge in graph.hyperedges(HOLDERS) {
        let (landlord, households) = anchored(graph, hyperedge, LANDLORD, "HOUSEHOLD")?;
        let mut rows = Vec::with_capacity(households.len());
        for node in households {
            let share = whole(graph.membership_attribute(hyperedge, node, SHARE)?, SHARE)?;
            rows.push((account_of(principals, node)?, share));
        }
        owners.insert(landlord, rows);
    }
    Ok(owners)
}

/// Where a landlord stands: its node and its tenancy, its actor identity, and what kind of owner it is.
fn read_place(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    node: NodeId,
    tenancy: HyperedgeId,
) -> Result<Place> {
    let key = context
        .resolver
        .node_key(node)
        .map_err(|error| HomesError::Node(error.into()))?;
    Ok(Place {
        node,
        actor: landlord_actor(key).ok_or(HomesError::Missing("a landlord's identity"))?,
        county: node_count(graph, node, "landlord/county-fips")?,
        company: node_count(graph, node, "landlord/company")?,
        tenancy,
    })
}

impl Place {
    /// Every figure of the landlord's own books, as its rules read them on the node `at`.
    ///
    /// # Errors
    /// A count past what a field holds.
    pub(crate) fn writes(
        &self,
        landlord: &Landlord,
        offer: Offer,
        at: NodeId,
    ) -> Result<Vec<PendingWrite>> {
        let at = WriteTarget::Node(at);
        let mut writes = Vec::new();
        let counts = [
            self.county,
            self.company,
            landlord.homes,
            landlord.let_homes(),
            landlord.empty(),
            landlord.behind(),
            landlord.striking(),
            landlord.strike_periods,
            landlord.missed,
            u64::from(landlord.receiver),
            0,
            0,
            0,
            landlord.new_filings,
            landlord.new_orders,
            landlord.evicted,
            landlord.turned_away,
            landlord.stood_empty,
            landlord.bought,
            offer.for_sale,
            landlord.closed_bps,
            landlord.open_empty,
        ];
        for (field, value) in LANDLORD_COUNTS.into_iter().zip(counts) {
            writes.push(count(at.clone(), field, value)?);
        }
        let end = match landlord.strike_end {
            StrikeEnd::None => 0,
            StrikeEnd::Won => 1,
            StrikeEnd::Lost => 2,
            StrikeEnd::Ended => 3,
        };
        writes.push(count(at.clone(), STRIKE_END, end)?);
        let sums = [
            landlord.asking,
            landlord.sitting,
            landlord.floor,
            landlord.mortgage,
            landlord.reserve,
            landlord.cash,
            landlord.collected,
            landlord.taken,
            landlord.owed(),
            landlord.owed() / i128::from(landlord.behind().max(1)),
            landlord.held(),
            offer.price,
            offer.worth,
        ];
        for (field, value) in LANDLORD_MONEY.into_iter().zip(sums) {
            writes.push(money(at.clone(), field, value));
        }
        Ok(writes)
    }
}

/// A landlord whose books, owners and tenants are not read yet.
fn without_books(scope: &str, name: &str) -> Landlord {
    Landlord {
        account: landlord_account(scope, name),
        strike_account: strike_account(scope, name),
        lender: None,
        owners: Vec::new(),
        homes: 0,
        asking: 0,
        sitting: 0,
        floor: 0,
        mortgage: 0,
        reserve: 0,
        missed: 0,
        receiver: false,
        strike_periods: 0,
        decided: LandlordDecided::default(),
        tenants: Vec::new(),
        cash: 0,
        collected: 0,
        taken: 0,
        new_filings: 0,
        new_orders: 0,
        evicted: 0,
        turned_away: 0,
        stood_empty: 0,
        bought: 0,
        closed_bps: 0,
        open_empty: 0,
        strike_end: StrikeEnd::None,
    }
}

/// The landlord's books on the node `at`, its rules' decisions among them.
///
/// # Errors
/// A stored figure that is not whole.
pub(crate) fn read_books(
    graph: &impl GraphSubstrate,
    at: NodeId,
    landlord: &mut Landlord,
) -> Result<()> {
    let count = |field| node_count(graph, at, field);
    let money = |field| node_money(graph, at, field);
    landlord.homes = count("landlord/homes")?;
    landlord.asking = money("landlord/asking-rent")?;
    landlord.sitting = money("landlord/sitting-rent")?;
    landlord.floor = money("landlord/floor-rent")?;
    landlord.mortgage = money("landlord/mortgage-due")?;
    landlord.reserve = money("landlord/reserve")?;
    landlord.missed = count("landlord/missed")?;
    landlord.receiver = count("landlord/receiver")? > 0;
    landlord.strike_periods = count("landlord/strike-periods")?;
    landlord.decided = LandlordDecided {
        files: count("landlord/files")? > 0,
        gives_way: count("landlord/gives-way")? > 0,
        buys: count("landlord/buys")? > 0,
    };
    landlord.closed_bps = count("landlord/closed-to-a-record-bps")?;
    landlord.open_empty = count("landlord/open-empty")?;
    Ok(())
}

impl Homes {
    /// The homes a period opens with, and what the organization did at a landlord's homes in the period before,
    /// which stands as this period's rent falls due.
    ///
    /// # Errors
    /// As [`Self::read`].
    pub(crate) fn open(
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        composition: &StaffingComposition,
        opening: &MaterialWorldRegister,
    ) -> Result<Option<Self>> {
        let mut homes = Self::read(graph, context, composition, opening.state())?;
        let act = opening.organizer_state().and_then(|state| state.tenant_act);
        if let (Some(homes), Some(act)) = (&mut homes, act) {
            homes.tenants_act(act);
        }
        Ok(homes)
    }

    /// The homes on the graph as the period opens; none where the graph holds no `TENANCY`.
    ///
    /// # Errors
    /// Refuses an undeclared field, a hyperedge of another shape, a landlord without its tenancy, or a stored
    /// figure that is not whole.
    fn read(
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        composition: &StaffingComposition,
        state: &MaterialCircuitState,
    ) -> Result<Option<Self>> {
        let tenancies = graph.hyperedges(TENANCY);
        if tenancies.is_empty() {
            return Ok(None);
        }
        validate_fields(context)?;
        let terms = terms(graph)?;
        let companies = companies(context, state)?;
        let lenders = lenders(graph, context, &companies)?;
        let mut principals = BTreeMap::new();
        for row in composition.households() {
            let node = material_staffing::resolve_node(graph, context, row.subject(), "HOUSEHOLD")?;
            principals.insert(node, row.principal());
        }
        let mut owners = holders(graph, &principals)?;
        let mut book = Book {
            terms,
            groups: Vec::new(),
            landlords: Vec::with_capacity(tenancies.len()),
            owners: HomeOwners::default(),
            door: None,
            taking_in: 0,
        };
        let mut groups: Vec<NodeId> = Vec::new();
        let mut places = Vec::with_capacity(tenancies.len());
        for tenancy in tenancies {
            let (node, households) = anchored(graph, tenancy, LANDLORD, "HOUSEHOLD")?;
            let mut tenants = Vec::with_capacity(households.len());
            for household in households {
                let known = groups.iter().position(|known| *known == household);
                let at = known.unwrap_or(groups.len());
                if known.is_none() {
                    book.groups.push(Group {
                        principal: account_of(&principals, household)?,
                        households: 0,
                        owned: node_count(graph, household, OWNED_HOMES)?,
                        unhoused: node_count(graph, household, UNHOUSED)?,
                        waiting: waiting::read(graph, household)?,
                        out_of_work: (0, 0),
                        wages: 0,
                        money: 0,
                    });
                    groups.push(household);
                }
                tenants.push(read_tenancy(graph, tenancy, household, at)?);
            }
            let (scope, name) = (context.resolver.scenario_scope(), node_name(context, node)?);
            places.push(read_place(graph, context, node, tenancy)?);
            let mut landlord = Landlord {
                lender: lenders.get(&node).copied(),
                owners: owners.remove(&node).unwrap_or_default(),
                tenants,
                ..without_books(scope, &name)
            };
            read_books(graph, node, &mut landlord)?;
            book.landlords.push(landlord);
        }
        let principals = book.groups.iter().map(|group| group.principal);
        let pairs = out_of_work(graph, context, composition, principals)?;
        for (group, pair) in book.groups.iter_mut().zip(pairs) {
            group.out_of_work = pair;
        }
        // Every household of a group has a home of its own, a landlord's, or none.
        for at in 0..book.groups.len() {
            book.groups[at].households =
                book.groups[at].owned + book.groups[at].unhoused + book.rented(at);
        }
        let market = loans::read(
            graph,
            |node| lender_company(context, &companies, node),
            &groups,
            context,
        )?
        .map(|(owners, market)| {
            book.owners = owners;
            market
        });
        Ok(Some(Self {
            book,
            places,
            groups,
            market,
        }))
    }

    /// What the organization did at a landlord's homes or a lender's in the period before: it met the tenants or the
    /// owners, called a rent strike or ended one, or stands at the doors the officers come to in this one. An act
    /// at a landlord the graph does not hold changes nothing.
    fn tenants_act(&mut self, act: OrganizerTenantAct) {
        if act.kind == OrganizerTenantActKind::TakenIn {
            self.book.taking_in = act.hours;
            return;
        }
        let reached = self.book.terms.meeting_homes;
        let lends = self
            .market
            .as_ref()
            .is_some_and(|market| market.actor == act.landlord);
        let at = self
            .places
            .iter()
            .position(|place| place.actor == act.landlord);
        if act.kind == OrganizerTenantActKind::Doors {
            self.book.door = at
                .map(HomesDoorAt::Landlord)
                .or(lends.then_some(HomesDoorAt::Lender))
                .map(|at| HomesDoor {
                    at,
                    hours: act.hours,
                });
            return;
        }
        if lends && act.kind == OrganizerTenantActKind::Met {
            self.book.owners.organize(reached);
            return;
        }
        let Some(landlord) = at.and_then(|at| self.book.landlords.get_mut(at)) else {
            return;
        };
        match act.kind {
            OrganizerTenantActKind::Met => landlord.organize(reached),
            OrganizerTenantActKind::Called => landlord.call_strike(),
            OrganizerTenantActKind::Ended => landlord.end_strike(),
            OrganizerTenantActKind::Doors | OrganizerTenantActKind::TakenIn => {}
        }
    }

    /// What the organizer's record discloses of the landlords and the home loans as the period closed: nothing where
    /// the country has no homes or the campaign no organizer.
    ///
    /// # Errors
    /// `Book` for a sum past its range.
    pub(crate) fn disclose(
        homes: Option<&Self>,
        opening: &MaterialWorldRegister,
        world: &mut PreparedMaterialWorld,
    ) -> Result<()> {
        if let (Some(homes), Some(config)) = (homes, opening.organizer_config()) {
            let lender = match config.county_lender {
                Some(_) => homes.lender()?,
                None => None,
            };
            let without = waiting::without_homes(&homes.book);
            world.read_landlords(homes.landlords(config), lender, without);
        }
        Ok(())
    }

    /// What the public sees of each landlord `config` captured as the period closed, in identity order.
    fn landlords(&self, config: &OrganizerConfig) -> Vec<OrganizerLandlord> {
        let mut rows: Vec<OrganizerLandlord> = self
            .book
            .landlords
            .iter()
            .zip(&self.places)
            .map(|(row, place)| OrganizerLandlord {
                landlord: place.actor,
                homes: row.homes,
                let_homes: row.let_homes(),
                behind: row.behind(),
                filed: row.new_filings,
                ordered: row.new_orders,
                evicted: row.evicted,
                stopped: row.tenants.iter().map(|tenancy| tenancy.stopped).sum(),
                closed_to_a_record: row.homes - row.open_homes(),
                organized: row.tenants.iter().map(|tenancy| tenancy.committee).sum(),
                striking: row.striking(),
                strike_periods: row.strike_periods,
                strike_end: match row.strike_end {
                    StrikeEnd::None => None,
                    StrikeEnd::Won => Some(OrganizerRentStrikeEnd::Won),
                    StrikeEnd::Lost => Some(OrganizerRentStrikeEnd::Lost),
                    StrikeEnd::Ended => Some(OrganizerRentStrikeEnd::Ended),
                },
                sitting_rent_micros: row.sitting,
                asking_rent_micros: row.asking,
                mortgage_due_micros: row.mortgage,
                homes_to_win: None,
                withheld_micros: row.held(),
                receiver: row.receiver,
            })
            .filter(|row| {
                config
                    .county_landlords
                    .iter()
                    .any(|known| known.landlord == row.landlord)
            })
            .collect();
        rows.sort_by_key(|row| row.landlord);
        rows
    }

    /// How each group stands with its homes (ADR435): who has none, who owns one outright, what it has in them and
    /// the interest it paid.
    ///
    /// # Errors
    /// The book's refusal, or a sum past its range.
    pub(crate) fn standings(&self) -> Result<BTreeMap<FinalDemandPrincipalId, HomeStanding>> {
        let amount = |micros: i128| {
            u128::try_from(micros)
                .map_err(|_| HomesError::from(MaterialCircuitError::HousingInvariant))
        };
        let owners = &self.book.owners;
        self.book
            .groups
            .iter()
            .enumerate()
            .map(|(at, row)| {
                let stake = owners.stake(at, row.owned)?;
                let loans = owners.loans.iter().filter(|loans| loans.group == at);
                let standing = HomeStanding {
                    households: row.households,
                    owned: row.owned,
                    without: row.unhoused,
                    tenants_put_out: self
                        .book
                        .landlords
                        .iter()
                        .flat_map(|landlord| &landlord.tenants)
                        .filter(|tenants| tenants.group == at)
                        .map(|tenants| tenants.evicted)
                        .sum(),
                    owners_put_out: loans.clone().map(|loans| loans.put_out).sum(),
                    paid_off: stake.paid_off,
                    equity: amount(stake.equity)?,
                    interest: amount(loans.map(|loans| loans.interest).sum())?,
                };
                Ok((row.principal, standing))
            })
            .collect()
    }

    /// The period's end: the law's steps, then every figure written back through the observed write log.
    ///
    /// # Errors
    /// The book's refusal or a refused write.
    pub(crate) fn close(
        &mut self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        lifecycle: &[HouseholdLifecycleReceipt],
    ) -> Result<Vec<AuditReceipt>> {
        let held: BTreeMap<FinalDemandPrincipalId, u64> = self
            .book
            .groups
            .iter()
            .map(|row| (row.principal, row.households))
            .collect();
        let closing: BTreeMap<FinalDemandPrincipalId, u64> = lifecycle
            .iter()
            .map(|row| (row.principal_id, row.closing_households))
            .collect();
        // A group the lifecycle does not close keeps its households.
        self.book.close(|principal| {
            closing
                .get(&principal)
                .or_else(|| held.get(&principal))
                .copied()
        })?;
        write_all(graph, context, HOMES_ID, &self.writes()?)
    }

    /// What stands for sale in the county, and what one of its homes is worth to `landlord`.
    ///
    /// # Errors
    /// A sum past its range.
    pub(crate) fn offer(&self, landlord: &Landlord) -> Result<Offer> {
        let (for_sale, price) = self.for_sale();
        Ok(Offer {
            for_sale,
            price,
            worth: self.worth(landlord.asking - landlord.floor)?,
        })
    }

    fn writes(&self) -> Result<Vec<PendingWrite>> {
        let mut writes = Vec::new();
        for (group, node) in self.book.groups.iter().zip(&self.groups) {
            let at = WriteTarget::Node(*node);
            writes.push(count(at.clone(), OWNED_HOMES, group.owned)?);
            writes.push(count(at, UNHOUSED, group.unhoused)?);
            waiting::write(&group.waiting, *node, &mut writes)?;
        }
        self.loan_writes(&mut writes)?;
        for (landlord, place) in self.book.landlords.iter().zip(&self.places) {
            writes.extend(place.writes(landlord, self.offer(landlord)?, place.node)?);
            for row in &landlord.tenants {
                let at = WriteTarget::Membership {
                    hyperedge: place.tenancy,
                    member: self.groups[row.group],
                };
                let counts = [
                    row.homes,
                    row.late,
                    row.filed,
                    row.ordered,
                    row.committee,
                    row.striking,
                    row.evicted,
                    row.moved_in,
                    row.stopped,
                ];
                for (field, value) in TENANCY_COUNTS.into_iter().zip(counts) {
                    writes.push(count(at.clone(), field, value)?);
                }
                let sums = [row.owed_late, row.owed_filed, row.owed_ordered, row.held];
                for (field, value) in TENANCY_MONEY.into_iter().zip(sums) {
                    writes.push(money(at.clone(), field, value));
                }
            }
        }
        Ok(writes)
    }
}

/// Apply a native mechanic's writes through the executor BSL uses, so that each has its audit receipt.
pub(crate) fn write_all(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    rule: &str,
    pending: &[PendingWrite],
) -> Result<Vec<AuditReceipt>> {
    let mut log = CollectingWriteLog::new();
    {
        let mut executor = EffectExecutor::observed(context.types, context.enums, rule, &mut log);
        for write in pending {
            executor.apply_pending_write(write, graph)?;
        }
    }
    let contract = RuleContract {
        rule_id: rule.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    causal_contract::reduce_audit_receipts(&contract, &[], &log.records).map_err(HomesError::Audit)
}

fn read_tenancy(
    graph: &impl GraphSubstrate,
    tenancy: HyperedgeId,
    household: NodeId,
    group: usize,
) -> Result<Tenancy> {
    let count = |field: &str| -> Result<u64> {
        whole(
            graph.membership_attribute(tenancy, household, field)?,
            field,
        )
    };
    let money = |field: &str| -> Result<i128> {
        Ok(graph
            .membership_attribute_currency(tenancy, household, field)?
            .micro_units())
    };
    Ok(Tenancy {
        group,
        homes: count("tenancy/homes")?,
        late: count("tenancy/late")?,
        filed: count("tenancy/filed")?,
        ordered: count("tenancy/ordered")?,
        owed_late: money("tenancy/owed-late")?,
        owed_filed: money("tenancy/owed-filed")?,
        owed_ordered: money("tenancy/owed-ordered")?,
        committee: count("tenancy/committee")?,
        striking: count("tenancy/striking")?,
        held: money("tenancy/held")?,
        evicted: 0,
        moved_in: 0,
        stopped: 0,
        demanded: 0,
        owed_demanded: 0,
    })
}

pub(crate) fn count(target: WriteTarget, field: &str, value: u64) -> Result<PendingWrite> {
    Ok(PendingWrite {
        target,
        field: field.to_owned(),
        op: UpdateOp::Set,
        operand: WriteOperand::Real(material_staffing::exact_real(value)?),
    })
}

pub(crate) fn money(target: WriteTarget, field: &str, micros: i128) -> PendingWrite {
    PendingWrite {
        target,
        field: field.to_owned(),
        op: UpdateOp::Set,
        operand: WriteOperand::Currency(Currency::from_micro_units(micros)),
    }
}
