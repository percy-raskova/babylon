//! The nations of a place on the game's graph (ADR480, carrying out H1 of ADR315 and ADR367).
//!
//! A nation is a `NATION` hyperedge. It joins the nation's own node, a `NATION_BODY`, to the household groups its
//! people live in, and each membership holds how many of the group's persons belong. No group is split and no
//! money account is: a nation is who people belong to. What it decides is how often employers call its people back and
//! let them go (`crate::nation_work`, ADR482), and nothing else by itself. A person whom the census
//! counts in two nations stands in both, and the second membership says how many of its own it shares
//! (`nation/also-counted`), so the overlap is shown and nobody is dropped.
//!
//! This step counts and carries. As a period opens it tells the close whom the settler program takes from and
//! pays (`Nations::claims`). After the close it moves the counts with the people, and writes what each nation's
//! people did against those who hold power over them, what was taken from them and what they were paid. What
//! those hours are, and how much the program takes, is decided by rules in BSL
//! (`content/scenarios/national/nations.bsl`). A graph with no `NATION` hyperedge reads and writes nothing.

use crate::class_orientation::{HomeStanding, NationSides, OfferMade};
use crate::class_reading;
use crate::leaning::Leaning;
use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext,
};
use crate::nation_homes::{self, NationHomes, NationShare};
use crate::nation_jail::{self, Jailing, NationJail, ARRESTED_BPS, BODY_JAIL, MEMBER_JAIL};
use crate::nation_sides::{NationPart, BODY_SIDES, MEMBER_SIDES};
use crate::nation_work::{NationChances, Work, WorkBook, WorkError, Workers};
use crate::owners_council::{Council, ForcePay};
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::evaluator::EvalError;
use babylon_bsl::structural_verbs::{
    EffectExecutor, PendingWrite, UpdateOp, WriteOperand, WriteTarget,
};
use babylon_bsl::types::BslType;
use babylon_bsl::write_log::CollectingWriteLog;
use babylon_graph::substrate::{GraphError, GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, MaterialCircuitError,
    MaterialCircuitTransition, OrderReceipt, PreferenceClaim, PublicProgramTerms, SetAsideClaim,
    ORDINARY_CHANCE,
};
use babylon_practice_contract::{
    self as practice, CountyReviewError, OrganizerPeriodJournal, OrganizerState,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::result::Result as StdResult;

/// The native composition's governed rule identity.
pub const NATIONS_ID: &str = "nation/period";

pub const NATION: &str = "NATION";
pub const NATION_BODY: &str = "NATION_BODY";
/// The node of the settler program: a public program with a public record (R2 and R4 of ADR367).
pub const SETTLER_PROGRAM: &str = "SETTLER_PROGRAM";

/// 1 for a nation or a national minority held down here, else 0.
pub const OPPRESSED: &str = "nation-body/oppressed";
/// 1 for the nation that the settler program pays, else 0.
pub const SETTLER: &str = "nation-body/settler";
/// Whole-number fields of a nation's node, in declaration order.
pub const BODY_COUNTS: [&str; 6] = [
    "nation-body/county-fips",
    OPPRESSED,
    SETTLER,
    "nation-body/persons",
    "nation-body/also-counted",
    "nation-body/hours-against",
];
/// What the settler program took from the nation's people in the period, and what it paid them.
pub const BODY_MONEY: [&str; 2] = ["nation-body/taken", "nation-body/paid"];
/// Of the hours its people spent against those who hold power over them, those that are national liberation: the
/// rule `nation/insofar-as` writes them.
pub const LIBERATION_HOURS: &str = "nation-body/liberation-hours";
/// Whole-number fields of a membership: the group's persons who belong, those of them another nation's
/// membership of the group counts too, and their hours against.
pub const MEMBER_COUNTS: [&str; 3] = [
    "nation/persons",
    "nation/also-counted",
    "nation/hours-against",
];
/// The part of a nation's people who have a prison record as the game opens.
pub const RECORD_AT_FIRST: &str = "nation-body/record-at-first-bps";
/// How a nation's people fare with employers, on its node, in ten-thousandths (ADR482): how often one is called back
/// beside someone nobody turns away, how often one with a prison record is beside one of the same nation without, and
/// how often one is let go beside anyone else; then, as the game opens, who looks for work of those who work or look,
/// and who of them has a record; and how often the police arrest one beside anyone else (ADR486). The step reads them
/// and writes none.
pub const BODY_CHANCES: [&str; 6] = [
    "nation-body/called-bps",
    "nation-body/called-with-record-bps",
    "nation-body/let-go-bps",
    "nation-body/looking-at-first-bps",
    RECORD_AT_FIRST,
    ARRESTED_BPS,
];
/// Who of a nation's people work, who looks for work, who has looked at every close of a year, and who of those at work
/// or looking and of those shut out for the year has a prison record: of the nation, and of each of its groups.
pub const BODY_WORK: [&str; 5] = [
    "nation-body/at-work",
    "nation-body/looking",
    "nation-body/shut-out",
    "nation-body/with-record",
    "nation-body/shut-out-with-record",
];
pub const MEMBER_WORK: [&str; 5] = [
    "nation/at-work",
    "nation/looking",
    "nation/shut-out",
    "nation/with-record",
    "nation/shut-out-with-record",
];
/// A nation's lumpen (ADR485): its people who neither work nor look for work, and whom the labour market shuts out. The
/// class reading counts them by household group, and the step deals them over each group's nations.
pub const BODY_LUMPEN: &str = "nation-body/lumpen";
pub const MEMBER_LUMPEN: &str = "nation/lumpen";
/// How many of a nation's households own their home in the county as the game opens, in ten-thousandths (ADR436).
pub const OWNS_AT_FIRST: &str = "nation-body/owns-at-first-bps";
/// Its households that own, that rent, that have no home of their own, and that were put out in the period: of the
/// nation, and of each of its groups.
pub const BODY_HOMES: [&str; 4] = [
    "nation-body/owns",
    "nation-body/rents",
    "nation-body/without-a-home",
    "nation-body/put-out",
];
pub const MEMBER_HOMES: [&str; 4] = [
    "nation/owns",
    "nation/rents",
    "nation/without-a-home",
    "nation/put-out",
];
pub const MEMBER_MONEY: [&str; 2] = ["nation/taken", "nation/paid"];

/// The part of the relief owed to oppressed nations that the program takes, in basis points: the rule
/// `nation/settler-program` writes it.
pub const CUT: &str = "settler-program/cut-bps";
/// Whole-number fields of the program's node. The step is how far the cut moves in a period, the rent is the
/// classes' imperial rent as the last period left it, in millionths of an hour, the lost rent is the most they drew in
/// the last open period of a region that has broken away, and `since` is the period in
/// which the program last began to take, 0 while it takes nothing.
pub const PROGRAM_COUNTS: [&str; 5] = [
    CUT,
    "settler-program/step-bps",
    "settler-program/rent",
    "settler-program/lost-rent",
    "settler-program/since",
];
pub const PROGRAM_MONEY: [&str; 2] = ["settler-program/taken", "settler-program/paid"];

/// Closed refusals of the nations step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NationsError {
    /// A field the step writes is undeclared or has another type.
    Field(&'static str),
    Graph(GraphError),
    Node(MaterialStaffingError),
    /// A hyperedge's members are not one nation's node and households.
    Shape(HyperedgeId),
    /// More than one settler program, or a household no account belongs to.
    Missing(&'static str),
    /// A stored count is not a whole number at or above zero, or the counts of a group do not add up.
    Stored(&'static str),
    Lifecycle(MaterialCircuitError),
    Arithmetic,
    Split(CountyReviewError),
    Effect(String),
    Audit(ContractError),
}

impl std::fmt::Display for NationsError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "the nations of the period refused: {self:?}")
    }
}

impl std::error::Error for NationsError {}

impl From<GraphError> for NationsError {
    fn from(error: GraphError) -> Self {
        Self::Graph(error)
    }
}
impl From<MaterialStaffingError> for NationsError {
    fn from(error: MaterialStaffingError) -> Self {
        Self::Node(error)
    }
}
impl From<WorkError> for NationsError {
    fn from(_: WorkError) -> Self {
        Self::Arithmetic
    }
}
impl From<CountyReviewError> for NationsError {
    fn from(error: CountyReviewError) -> Self {
        Self::Split(error)
    }
}
impl From<EvalError> for NationsError {
    fn from(error: EvalError) -> Self {
        Self::Effect(error.message)
    }
}

type Result<T> = StdResult<T, NationsError>;

/// One household group's people of one nation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Member {
    household: NodeId,
    principal: FinalDemandPrincipalId,
    persons: u64,
    /// Those of them another membership of the group counts too.
    also: u64,
    against: u64,
    taken: i128,
    paid: i128,
    /// The figures of [`MEMBER_WORK`].
    work: [u64; 5],
    /// Those outside work and the search for it whom the labour market shuts out.
    lumpen: u64,
    /// Its households by the home they have (ADR436).
    homes: NationHomes,
    /// Those of them in jail or prison, who are in no count above, and those who went or came back (ADR486).
    jail: NationJail,
}

impl Member {
    /// The persons this membership alone stands for, so that a group's memberships add up to its people.
    const fn own(&self) -> u64 {
        self.persons - self.also
    }

    /// Those of them who neither work nor look for work, of any age.
    const fn outside_work(&self) -> u64 {
        let [at_work, looking, ..] = self.work;
        self.own().saturating_sub(at_work + looking)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Body {
    node: NodeId,
    hyperedge: HyperedgeId,
    county: u64,
    oppressed: bool,
    settler: bool,
    chances: NationChances,
    members: Vec<Member>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Program {
    node: NodeId,
    cut_bps: u64,
    step_bps: u64,
    since: u64,
}

/// A place's nations as the period opens, with where each figure stands on the graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nations {
    bodies: Vec<Body>,
    program: Option<Program>,
    /// Whom the settler program takes from and pays this period, in account order; none while it takes nothing.
    claims: Vec<PreferenceClaim>,
    /// Whom the relief is for as the period opens.
    relief: Relief,
    /// Who works and who looks for work.
    work: Work,
    /// The council of the oppressed nations' owners, where the county has one.
    council: Option<Council>,
}

/// What a closed period did that the nations' counts carry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NationsClose<'a> {
    pub period: u64,
    pub transition: &'a MaterialCircuitTransition,
    /// The hours each household account's people spent against those who hold power over them.
    pub hours: &'a BTreeMap<FinalDemandPrincipalId, u64>,
    /// The classes' imperial rent as the last period left it, in millionths of an hour.
    pub rent: u64,
    /// The most they drew in the last open period of a region that has broken away; 0 while none has.
    pub lost_rent: u64,
    /// The hours the county's police are paid for.
    pub force_hours: u64,
}

/// The hours each household account's people spent, in the period or on the organization's work in the one before
/// it, against those who hold power over them: the hours struck by order, whoever struck and on whatever line
/// (R1.1 of ADR367), and the hours the organization's members gave its work and their fellow workers. Hours at
/// doors for a seat are left out.
pub(crate) fn hours_against(
    organizer: Option<&OrganizerState>,
    journal: Option<&OrganizerPeriodJournal>,
    transition: &MaterialCircuitTransition,
) -> BTreeMap<FinalDemandPrincipalId, u64> {
    let mut hours: BTreeMap<_, u64> = BTreeMap::new();
    let mut add = |principal: FinalDemandPrincipalId, given: u64| {
        let held = hours.entry(principal).or_default();
        *held = held.saturating_add(given);
    };
    for order in &transition.orders {
        if let OrderReceipt::Withheld(row) = order {
            add(row.payee, row.withheld_hours);
        }
    }
    let book = organizer.and_then(|state| state.organization.as_ref());
    let meeting = journal
        .and_then(OrganizerPeriodJournal::latest)
        .and_then(|last| last.meeting.as_ref());
    if let Some((book, meeting)) = book.zip(meeting) {
        for row in &meeting.assigned_work {
            if let Some(member) = book.roster.member(row.member) {
                add(
                    FinalDemandPrincipalId::from_bytes(member.household),
                    row.delivered_hours,
                );
            }
        }
        for contacts in meeting.member_contacts.iter().filter(|row| !row.at_doors) {
            for row in &contacts.hours {
                add(FinalDemandPrincipalId::from_bytes(row.household), row.hours);
            }
        }
    }
    hours
}

fn whole(value: f64, field: &'static str) -> Result<u64> {
    if value < 0.0 || value.fract() != 0.0 {
        return Err(NationsError::Stored(field));
    }
    format!("{value:.0}")
        .parse()
        .map_err(|_| NationsError::Stored(field))
}

pub(crate) fn node_count(
    graph: &impl GraphSubstrate,
    node: NodeId,
    field: &'static str,
) -> Result<u64> {
    whole(graph.node_attribute(node, field)?, field)
}

/// Refuse a field that the graph's schema does not declare as a node's, or a membership's, of the type `ty`.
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
        Err(NationsError::Field(field))
    }
}

fn validate_fields(context: StaffingEffectContext<'_>) -> Result<()> {
    let body = BODY_COUNTS.into_iter().chain(BODY_CHANCES).chain(BODY_WORK);
    let homes = BODY_HOMES.into_iter().chain([OWNS_AT_FIRST]);
    let body = body.chain(PROGRAM_COUNTS).chain([BODY_LUMPEN]);
    for field in body.chain(homes).chain(BODY_JAIL).chain(BODY_SIDES) {
        declared(context, field, &BslType::Int, false)?;
    }
    for field in BODY_MONEY.into_iter().chain(PROGRAM_MONEY) {
        declared(context, field, &BslType::Currency, false)?;
    }
    let member = MEMBER_COUNTS.into_iter().chain(MEMBER_WORK);
    let member = member.chain([MEMBER_LUMPEN]).chain(MEMBER_HOMES);
    for field in member.chain(MEMBER_JAIL).chain(MEMBER_SIDES) {
        declared(context, field, &BslType::Int, true)?;
    }
    for field in MEMBER_MONEY {
        declared(context, field, &BslType::Currency, true)?;
    }
    Ok(())
}

impl Nations {
    /// The nations on the graph as the period opens; none where the graph holds no `NATION`.
    ///
    /// # Errors
    /// Refuses an undeclared field, a hyperedge of another shape, or a stored figure that is not whole.
    pub(crate) fn open(
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        composition: &StaffingComposition,
        remembered: Option<&WorkBook>,
        owners: BTreeSet<FinalDemandPrincipalId>,
    ) -> Result<Option<Self>> {
        let hyperedges = graph.hyperedges(NATION);
        if hyperedges.is_empty() {
            return Ok(None);
        }
        validate_fields(context)?;
        let mut principals = BTreeMap::new();
        for row in composition.households() {
            let node = material_staffing::resolve_node(graph, context, row.subject(), "HOUSEHOLD")?;
            principals.insert(node, row.principal());
        }
        let bodies = hyperedges
            .into_iter()
            .map(|hyperedge| read_body(graph, hyperedge, &principals))
            .collect::<Result<Vec<_>>>()?;
        let program = match graph.nodes(SETTLER_PROGRAM)[..] {
            [] => None,
            [node] => Some(Program {
                node,
                cut_bps: node_count(graph, node, CUT)?.min(10_000),
                step_bps: node_count(graph, node, "settler-program/step-bps")?,
                since: node_count(graph, node, "settler-program/since")?,
            }),
            _ => return Err(NationsError::Missing("one settler program")),
        };
        let relief = relief(&bodies, remembered);
        let cut_bps = program.map_or(0, |program| program.cut_bps);
        let claims = claims(&bodies, &relief, cut_bps)?;
        let mut persons: BTreeMap<_, Vec<u64>> = BTreeMap::new();
        for (at, body) in bodies.iter().enumerate() {
            for member in &body.members {
                let row = persons
                    .entry(member.principal)
                    .or_insert_with(|| vec![0; bodies.len()]);
                row[at] = member.own();
            }
        }
        let work = Work::new(
            bodies.iter().map(|body| body.chances).collect(),
            persons,
            remembered.cloned().unwrap_or_default(),
        );
        Ok(Some(Self {
            bodies,
            program,
            claims,
            relief,
            work,
            council: Council::open(graph, context, owners)?,
        }))
    }

    /// Who works and who looks for work, for the staffing to read and follow.
    pub(crate) const fn work(&mut self) -> &mut Work {
        &mut self.work
    }

    /// Deal the people whom the jail took and sent home at this close over each account's nations, by how often the
    /// police arrest people of each, and by who of each was away (ADR486). Call it before the staffing follows the
    /// pools, which the close has moved by the same people.
    ///
    /// # Errors
    /// `Arithmetic` past the integers' range.
    pub(crate) fn jail(&mut self, doors: &[Jailing]) -> Result<()> {
        let arrested = self.work.arrested();
        for row in doors {
            let mut members: Vec<Option<&mut Member>> = self
                .bodies
                .iter_mut()
                .map(|body| {
                    let mut rows = body.members.iter_mut();
                    rows.find(|member| member.principal == row.principal)
                })
                .collect();
            if members.iter().all(Option::is_none) {
                continue;
            }
            let count = |of: fn(&Member) -> u64| -> Vec<u64> {
                let rows = members.iter();
                rows.map(|member| member.as_deref().map_or(0, of)).collect()
            };
            let (own, away) = (count(Member::own), count(|member| member.jail.away));
            let (left, home) = nation_jail::return_home(row, &own, &away, &arrested)?;
            let from_work = [row.at_work, row.looking];
            let mut taken = self.work.jail(row.principal, from_work, home.clone())?;
            // Those that no book of work holds: a first period's, and any whom the staffing counts otherwise.
            let others = (row.at_work + row.looking).saturating_sub(taken.iter().sum());
            let room: Vec<u64> = own
                .iter()
                .zip(&taken)
                .map(|(a, b)| a.saturating_sub(*b))
                .collect();
            for (taken, more) in taken
                .iter_mut()
                .zip(nation_jail::take(others, &room, &arrested)?)
            {
                *taken += more;
            }
            let idle = nation_jail::take(row.idle, &own, &arrested)?;
            for (at, member) in members.iter_mut().enumerate() {
                if let Some(member) = member {
                    member.jail = NationJail {
                        away: left[at] + taken[at],
                        arrested: taken[at],
                        idle: idle[at],
                        home: home[at],
                    };
                }
            }
        }
        Ok(())
    }

    /// What the next period remembers of it.
    pub(crate) fn remembered(&self) -> WorkBook {
        self.work.book().clone()
    }

    /// Whom the settler program takes from and pays this period.
    pub(crate) fn claims(&self) -> &[PreferenceClaim] {
        &self.claims
    }

    /// Each account's people of the oppressed nations, whoever is counted in two of them once.
    fn oppressed(&self) -> BTreeMap<FinalDemandPrincipalId, u64> {
        let mut people = BTreeMap::new();
        for body in self.bodies.iter().filter(|body| body.oppressed) {
            for member in &body.members {
                *people.entry(member.principal).or_default() += member.own();
            }
        }
        people
    }

    /// What the county's contracts with the owners' council take out of its police force's pay this period, and whom
    /// they pay.
    ///
    /// # Errors
    /// `Arithmetic` past the integers' range.
    pub(crate) fn contracts(&self, force: ForcePay) -> Result<Option<SetAsideClaim>> {
        match &self.council {
            Some(council) => council.contracts(&self.oppressed(), force),
            None => Ok(None),
        }
    }

    /// The settler program's offer as the period closed: each household account's people by nation, with whom it is made to, and
    /// what it would pay each of them a period if it took all of the relief that it can take. `wages` and `dues_bps` are
    /// what a member's dues are weighed on.
    ///
    /// # Errors
    /// `Arithmetic` past the integers' range.
    pub(crate) fn offer(
        &self,
        transition: &MaterialCircuitTransition,
        dues_bps: u16,
    ) -> Result<OfferMade> {
        let mut offer = OfferMade {
            to: self.parts()?,
            dues_bps,
            pays: self.program.is_some_and(|program| program.cut_bps > 0),
            ..OfferMade::default()
        };
        for row in &transition.wage_accruals {
            if let AccountId::Household(payee) = row.payee {
                let paid = u128::try_from(row.amount.micro_units())
                    .map_err(|_| NationsError::Arithmetic)?;
                *offer.wages.entry(payee).or_default() += paid;
            }
        }
        if let CircuitAccounting::Monetary(economy) = &transition.state.accounting {
            let programs = &economy.financial.programs;
            let preference = programs
                .iter()
                .find(|program| program.terms == PublicProgramTerms::Preference);
            let mut pot = 0_u128;
            for row in &transition.public_programs {
                let Some(preference) =
                    preference.filter(|program| program.payer == row.public_account)
                else {
                    continue;
                };
                let paid =
                    u128::try_from(row.paid.micro_units()).map_err(|_| NationsError::Arithmetic)?;
                pot += if row.program == preference.key {
                    paid
                } else {
                    let [on_relief, oppressed] = self.on_relief(row.recipient);
                    paid * u128::from(oppressed) / u128::from(on_relief.max(1))
                };
            }
            let parts = offer.to.values().flatten();
            let settlers: u64 = parts
                .map(|part| if part.settler { part.own } else { 0 })
                .sum();
            offer.each = pot / u128::from(settlers.max(1));
        }
        Ok(offer)
    }

    /// Each household account's people by nation, in the bodies' order, as the class rules weigh them (ADR487).
    fn parts(&self) -> Result<BTreeMap<FinalDemandPrincipalId, Vec<NationPart>>> {
        let mut parts: BTreeMap<_, Vec<NationPart>> = BTreeMap::new();
        let micros = |amount: i128| u128::try_from(amount).map_err(|_| NationsError::Arithmetic);
        for (at, body) in self.bodies.iter().enumerate() {
            for member in &body.members {
                let [at_work, looking, ..] = member.work;
                let row = parts
                    .entry(member.principal)
                    .or_insert_with(|| vec![NationPart::default(); self.bodies.len()]);
                let on_relief = self.relief.get(&member.principal);
                row[at] = NationPart {
                    settler: body.settler,
                    own: member.own(),
                    at_work,
                    looking,
                    outside: member.outside_work(),
                    owns: member.homes.owns,
                    on_relief: on_relief
                        .and_then(|rows| rows.get(at))
                        .copied()
                        .unwrap_or(0),
                    taken: micros(member.taken)?,
                    paid: micros(member.paid)?,
                };
            }
        }
        Ok(parts)
    }

    /// An account's people whom the relief is for, and those of them the program takes from.
    fn on_relief(&self, principal: FinalDemandPrincipalId) -> [u64; 2] {
        let mut people = [0; 2];
        for (body, on_relief) in self
            .bodies
            .iter()
            .zip(self.relief.get(&principal).into_iter().flatten())
        {
            people[0] += on_relief;
            people[1] += if body.oppressed { *on_relief } else { 0 };
        }
        people
    }

    /// The period's end: the counts move with the people, and each figure is written back through the observed
    /// write log.
    ///
    /// # Errors
    /// A sum past its range or a refused write.
    pub(crate) fn close(
        &mut self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        close: NationsClose<'_>,
    ) -> Result<Vec<AuditReceipt>> {
        self.count_work();
        self.settle(&close)?;
        self.move_people(close.transition)?;
        apply(&self.writes(&close)?, graph, context)
    }

    /// Deal the lumpen that the class reading counted in each household group over the group's nations, and write
    /// them: by those of its people of each nation who neither work nor look for work. With them it writes how each
    /// nation's people of the group lean, as the class rules found it (ADR487). Call it once the closed period's
    /// classes stand on the graph.
    ///
    /// # Errors
    /// `Stored` where a group has lumpen and nobody outside work of any nation, a count that is not whole, or a refused
    /// write.
    pub(crate) fn follow_classes(
        &mut self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        sides: &NationSides,
    ) -> Result<Vec<AuditReceipt>> {
        let mut lumpen: BTreeMap<_, u64> = BTreeMap::new();
        for member in self.bodies.iter().flat_map(|body| &body.members) {
            let persons = class_reading::lumpen_of(graph, context, member.household)
                .map_err(|error| NationsError::Effect(error.to_string()))?;
            lumpen.insert(member.principal, persons);
        }
        for member in self.bodies.iter_mut().flat_map(|body| &mut body.members) {
            member.lumpen = 0;
        }
        for (principal, persons) in lumpen {
            let mut dealt = 0;
            self.share(
                principal,
                u128::from(persons),
                |_, _, member| member.outside_work(),
                |member, part| {
                    member.lumpen = u64::try_from(part).map_err(|_| NationsError::Arithmetic)?;
                    dealt += member.lumpen;
                    Ok(())
                },
            )?;
            if dealt != persons {
                return Err(NationsError::Stored(MEMBER_LUMPEN));
            }
        }
        let mut writes = Vec::new();
        for (place, body) in self.bodies.iter().enumerate() {
            let all = body.members.iter().map(|member| member.lumpen).sum();
            writes.push(count(WriteTarget::Node(body.node), BODY_LUMPEN, all)?);
            let side = |member: &Member| -> Leaning {
                let rows = sides.get(&member.principal);
                rows.and_then(|rows| rows.get(place))
                    .copied()
                    .unwrap_or_default()
            };
            for (figure, field) in BODY_SIDES.into_iter().enumerate() {
                let people = body
                    .members
                    .iter()
                    .map(|member| side(member).counts()[figure]);
                writes.push(count(WriteTarget::Node(body.node), field, people.sum())?);
            }
            for member in &body.members {
                let at = WriteTarget::Membership {
                    hyperedge: body.hyperedge,
                    member: member.household,
                };
                writes.push(count(at.clone(), MEMBER_LUMPEN, member.lumpen)?);
                for (field, people) in MEMBER_SIDES.into_iter().zip(side(member).counts()) {
                    writes.push(count(at.clone(), field, people)?);
                }
            }
        }
        apply(&writes, graph, context)
    }

    /// Move each nation's homes through the closed period to what the county's own book of homes closed with, and write
    /// them (ADR436). Call it after `close`, which counts who is out of work.
    ///
    /// # Errors
    /// `Stored` where the nations hold more households than a group has, or a refused write.
    pub(crate) fn follow_homes(
        &mut self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        homes: &BTreeMap<FinalDemandPrincipalId, HomeStanding>,
    ) -> Result<Vec<AuditReceipt>> {
        for (principal, home) in homes {
            let mut rows: Vec<&mut Member> = self
                .bodies
                .iter_mut()
                .flat_map(|body| &mut body.members)
                .filter(|member| member.principal == *principal)
                .collect();
            let shares: Vec<_> = rows
                .iter()
                .map(|member| {
                    let [at_work, looking, ..] = member.work;
                    NationShare {
                        persons: member.own(),
                        at_work,
                        looking,
                    }
                })
                .collect();
            let mut held: Vec<_> = rows.iter().map(|member| member.homes).collect();
            nation_homes::close(home, &shares, &mut held);
            for (member, homes) in rows.iter_mut().zip(held) {
                member.homes = homes;
            }
        }
        let mut writes = Vec::new();
        for body in &self.bodies {
            for (figure, field) in BODY_HOMES.into_iter().enumerate() {
                let counts = body.members.iter().map(|row| row.homes.counts()[figure]);
                writes.push(count(WriteTarget::Node(body.node), field, counts.sum())?);
            }
            for member in &body.members {
                let at = WriteTarget::Membership {
                    hyperedge: body.hyperedge,
                    member: member.household,
                };
                for (field, value) in MEMBER_HOMES.into_iter().zip(member.homes.counts()) {
                    writes.push(count(at.clone(), field, value)?);
                }
            }
        }
        apply(&writes, graph, context)
    }

    /// Deal an account's amount over its memberships by the people `weigh` counts of each nation, by the nation's place
    /// in the bodies' order.
    fn share(
        &mut self,
        principal: FinalDemandPrincipalId,
        total: u128,
        weigh: impl Fn(usize, &Body, &Member) -> u64,
        mut give: impl FnMut(&mut Member, u128) -> Result<()>,
    ) -> Result<()> {
        let (mut rows, mut weights) = (Vec::new(), Vec::new());
        for (at, body) in self.bodies.iter_mut().enumerate() {
            let held = body
                .members
                .iter()
                .position(|row| row.principal == principal);
            if let Some(held) = held {
                weights.push(weigh(at, body, &body.members[held]));
                rows.push(&mut body.members[held]);
            }
        }
        // An account no nation is counted in, like one abroad.
        if weights.iter().all(|weight| *weight == 0) {
            return Ok(());
        }
        for (member, part) in rows
            .iter_mut()
            .zip(practice::split_by_largest_remainder(total, &weights)?)
        {
            give(member, part)?;
        }
        Ok(())
    }

    /// Each membership's people at work, looking for work and shut out, from the book.
    fn count_work(&mut self) {
        for (at, body) in self.bodies.iter_mut().enumerate() {
            for member in &mut body.members {
                let held = self.work.book().get(&member.principal);
                let Some([clean, record]) = held.and_then(|rows| rows.get(at)) else {
                    continue;
                };
                member.work = [
                    clean.at_work + record.at_work,
                    clean.all_looking() + record.all_looking(),
                    clean.shut_out() + record.shut_out(),
                    record.at_work + record.all_looking(),
                    record.shut_out(),
                ];
            }
        }
    }

    /// What the period did, by nation: the hours each account's people spent, what the program took from the
    /// oppressed among them and what it paid the settlers.
    fn settle(&mut self, close: &NationsClose<'_>) -> Result<()> {
        for member in self.bodies.iter_mut().flat_map(|body| &mut body.members) {
            (member.against, member.taken, member.paid) = (0, 0, 0);
        }
        for (principal, hours) in close.hours {
            self.share(
                *principal,
                u128::from(*hours),
                |_, _, member| member.own(),
                |member, part| {
                    member.against = u64::try_from(part).map_err(|_| NationsError::Arithmetic)?;
                    Ok(())
                },
            )?;
        }
        let CircuitAccounting::Monetary(economy) = &close.transition.state.accounting else {
            return Ok(());
        };
        let Some(preference) = economy
            .financial
            .programs
            .iter()
            .find(|program| program.terms == PublicProgramTerms::Preference)
        else {
            return Ok(());
        };
        let micros = |amount: Currency| {
            u64::try_from(amount.micro_units()).map_err(|_| NationsError::Arithmetic)
        };
        let mut paid = 0_u128;
        for row in &close.transition.public_programs {
            if row.program == preference.key {
                let amount = u128::from(micros(row.paid)?);
                paid += amount;
                self.share(
                    row.recipient,
                    amount,
                    |_, body, member| if body.settler { member.own() } else { 0 },
                    |member, part| add_micros(&mut member.paid, part),
                )?;
            }
        }
        // What the program took out of the dues, as far as the fund had the money: a short fund cuts the relief and
        // the program alike, so a group lost the part of its cut that the program was paid.
        let takings = &close.transition.preference_takings;
        let cuts = takings
            .iter()
            .map(|row| micros(row.taken))
            .collect::<Result<Vec<_>>>()?;
        let lost = practice::split_by_largest_remainder(paid, &cuts)?;
        for (row, lost) in takings.iter().zip(lost) {
            let on_relief = self.relief.get(&row.household).cloned().unwrap_or_default();
            self.share(
                row.household,
                lost,
                |at, body, _| match on_relief.get(at) {
                    Some(people) if body.oppressed => *people,
                    _ => 0,
                },
                |member, part| add_micros(&mut member.taken, part),
            )?;
        }
        Ok(())
    }

    /// Whoever went to jail or came home is of their own nation (ADR486), and births and deaths fall on a group's
    /// memberships in proportion, in whole people, so that they go on adding up to the group's living persons.
    fn move_people(&mut self, transition: &MaterialCircuitTransition) -> Result<()> {
        for row in &transition.household_lifecycle {
            let closing = row.closing.persons().map_err(NationsError::Lifecycle)?;
            self.share(
                row.principal_id,
                u128::from(closing),
                |_, _, member| member.jail.left_of(member.own()),
                |member, part| {
                    // The people counted twice shrink or grow with the membership that shares them.
                    let also = if member.own() == 0 {
                        0
                    } else {
                        u128::from(member.also) * part / u128::from(member.own())
                    };
                    member.also = u64::try_from(also).map_err(|_| NationsError::Arithmetic)?;
                    member.persons = u64::try_from(part)
                        .map_err(|_| NationsError::Arithmetic)?
                        .checked_add(member.also)
                        .ok_or(NationsError::Arithmetic)?;
                    Ok(())
                },
            )?;
        }
        Ok(())
    }

    fn writes(&self, close: &NationsClose<'_>) -> Result<Vec<PendingWrite>> {
        let mut writes = Vec::new();
        let (mut taken_all, mut paid_all) = (0_i128, 0_i128);
        for body in &self.bodies {
            let sum = |of: fn(&Member) -> u64| body.members.iter().map(of).sum::<u64>();
            let counts = [
                body.county,
                u64::from(body.oppressed),
                u64::from(body.settler),
                sum(|member| member.persons),
                sum(|member| member.also),
                sum(|member| member.against),
            ];
            let at = WriteTarget::Node(body.node);
            for (field, value) in BODY_COUNTS.into_iter().zip(counts) {
                writes.push(count(at.clone(), field, value)?);
            }
            for (figure, field) in BODY_WORK.into_iter().enumerate() {
                let value = body.members.iter().map(|member| member.work[figure]).sum();
                writes.push(count(at.clone(), field, value)?);
            }
            let taken: i128 = body.members.iter().map(|member| member.taken).sum();
            let paid: i128 = body.members.iter().map(|member| member.paid).sum();
            taken_all += taken;
            paid_all += paid;
            let jail = [
                sum(|member| member.jail.away),
                sum(|member| member.jail.arrested),
            ];
            for (field, value) in BODY_JAIL.into_iter().zip(jail) {
                writes.push(count(at.clone(), field, value)?);
            }
            for (field, value) in BODY_MONEY.into_iter().zip([taken, paid]) {
                writes.push(money(at.clone(), field, value));
            }
            for member in &body.members {
                let at = WriteTarget::Membership {
                    hyperedge: body.hyperedge,
                    member: member.household,
                };
                let counts = [member.persons, member.also, member.against];
                let counts = MEMBER_COUNTS.into_iter().zip(counts);
                let jail = [member.jail.away, member.jail.arrested];
                let jail = MEMBER_JAIL.into_iter().zip(jail);
                let counts = counts.chain(MEMBER_WORK.into_iter().zip(member.work));
                for (field, value) in counts.chain(jail) {
                    writes.push(count(at.clone(), field, value)?);
                }
                for (field, value) in MEMBER_MONEY.into_iter().zip([member.taken, member.paid]) {
                    writes.push(money(at.clone(), field, value));
                }
            }
        }
        if let Some(program) = &self.program {
            let since = match (program.cut_bps, program.since) {
                (0, _) => 0,
                (_, 0) => close.period,
                (_, since) => since,
            };
            let at = WriteTarget::Node(program.node);
            let counts = [
                program.cut_bps,
                program.step_bps,
                close.rent,
                close.lost_rent,
                since,
            ];
            for (field, value) in PROGRAM_COUNTS.into_iter().zip(counts) {
                writes.push(count(at.clone(), field, value)?);
            }
            for (field, value) in PROGRAM_MONEY.into_iter().zip([taken_all, paid_all]) {
                writes.push(money(at.clone(), field, value));
            }
        }
        if let Some(council) = &self.council {
            let oppressed = self.bodies.iter().filter(|body| body.oppressed);
            let pressure = oppressed
                .flat_map(|body| &body.members)
                .map(|member| member.against)
                .sum();
            writes.extend(council.writes(
                close.period,
                close.transition,
                &self.oppressed(),
                (pressure, close.force_hours),
            )?);
        }
        Ok(writes)
    }
}

/// Write what the step decided through the observed log, with the audit receipts of it.
fn apply(
    pending: &[PendingWrite],
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
) -> Result<Vec<AuditReceipt>> {
    let mut log = CollectingWriteLog::new();
    {
        let mut executor =
            EffectExecutor::observed(context.types, context.enums, NATIONS_ID, &mut log);
        for write in pending {
            executor.apply_pending_write(write, graph)?;
        }
    }
    let contract = RuleContract {
        rule_id: NATIONS_ID.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    causal_contract::reduce_audit_receipts(&contract, &[], &log.records)
        .map_err(NationsError::Audit)
}

/// Each household account's people whom the relief is for, by nation in the bodies' order.
type Relief = BTreeMap<FinalDemandPrincipalId, Vec<u64>>;

/// Whom the relief is for: those of an account who looked for work as the last period closed (ADR482), and all of its
/// people where nobody did, as in an account without an earner.
fn relief(bodies: &[Body], remembered: Option<&WorkBook>) -> Relief {
    let mut relief = Relief::new();
    for (at, body) in bodies.iter().enumerate() {
        for member in &body.members {
            let row = relief
                .entry(member.principal)
                .or_insert_with(|| vec![0; bodies.len()]);
            row[at] = member.own();
        }
    }
    for (principal, rows) in remembered.into_iter().flatten() {
        let looking: Vec<u64> = rows
            .iter()
            .map(|pair| pair.iter().map(Workers::all_looking).sum())
            .collect();
        if looking.len() == bodies.len() && looking.iter().any(|people| *people > 0) {
            relief.insert(*principal, looking);
        }
    }
    relief
}

/// Each household account's persons by what the settler program is to them, those on relief whom it takes from and those
/// it pays, with its cut. A person of no named nation is in neither.
fn claims(bodies: &[Body], relief: &Relief, cut_bps: u64) -> Result<Vec<PreferenceClaim>> {
    let cut_bps = u16::try_from(cut_bps).map_err(|_| NationsError::Arithmetic)?;
    let mut claims: BTreeMap<_, PreferenceClaim> = BTreeMap::new();
    if cut_bps == 0 {
        return Ok(Vec::new());
    }
    for (at, body) in bodies.iter().enumerate() {
        for member in body.members.iter().filter(|member| member.own() > 0) {
            let on_relief = relief.get(&member.principal).map_or(&[][..], Vec::as_slice);
            let claim = claims
                .entry(member.principal)
                .or_insert_with(|| PreferenceClaim {
                    household: member.principal,
                    persons: 0,
                    on_relief: on_relief.iter().sum(),
                    taken_from: 0,
                    paid_to: 0,
                    cut_bps,
                });
            claim.persons += member.own();
            if body.oppressed {
                claim.taken_from += on_relief.get(at).copied().unwrap_or(0);
            }
            if body.settler {
                claim.paid_to += member.own();
            }
        }
    }
    Ok(claims.into_values().collect())
}

fn add_micros(held: &mut i128, part: u128) -> Result<()> {
    *held = i128::try_from(part)
        .ok()
        .and_then(|part| held.checked_add(part))
        .ok_or(NationsError::Arithmetic)?;
    Ok(())
}

fn read_body(
    graph: &impl GraphSubstrate,
    hyperedge: HyperedgeId,
    principals: &BTreeMap<NodeId, FinalDemandPrincipalId>,
) -> Result<Body> {
    let mut node = None;
    let mut members = Vec::new();
    for member in graph.members_of(hyperedge)? {
        let kind = graph.node_type_of(member)?;
        if kind == NATION_BODY && node.is_none() {
            node = Some(member);
        } else if kind == "HOUSEHOLD" {
            let read = |field: &'static str| {
                whole(graph.membership_attribute(hyperedge, member, field)?, field)
            };
            let (persons, also) = (read("nation/persons")?, read("nation/also-counted")?);
            if also > persons {
                return Err(NationsError::Stored("nation/also-counted"));
            }
            members.push(Member {
                household: member,
                principal: *principals
                    .get(&member)
                    .ok_or(NationsError::Missing("a household's account"))?,
                persons,
                also,
                against: 0,
                taken: 0,
                paid: 0,
                work: [0; 5],
                lumpen: 0,
                homes: NationHomes {
                    owns: read(MEMBER_HOMES[0])?,
                    rents: read(MEMBER_HOMES[1])?,
                    without: read(MEMBER_HOMES[2])?,
                    put_out: 0,
                },
                jail: NationJail {
                    away: read(MEMBER_JAIL[0])?,
                    ..NationJail::default()
                },
            });
        } else {
            return Err(NationsError::Shape(hyperedge));
        }
    }
    let node = node.ok_or(NationsError::Shape(hyperedge))?;
    let [called, called_with_record, let_go, looking_at_first, record_at_first, arrested] =
        BODY_CHANCES;
    let chance = |field: &'static str, most: u64| match node_count(graph, node, field)? {
        parts if parts <= most => Ok(parts),
        _ => Err(NationsError::Stored(field)),
    };
    let chances = NationChances {
        called: chance(called, ORDINARY_CHANCE)?,
        called_with_record: chance(called_with_record, ORDINARY_CHANCE)?,
        let_go: chance(let_go, 10 * ORDINARY_CHANCE)?,
        looking_at_first: chance(looking_at_first, ORDINARY_CHANCE)?,
        record_at_first: chance(record_at_first, ORDINARY_CHANCE)?,
        arrested: chance(arrested, 10 * ORDINARY_CHANCE)?,
    };
    let body = Body {
        chances,
        node,
        hyperedge,
        county: node_count(graph, node, "nation-body/county-fips")?,
        oppressed: node_count(graph, node, OPPRESSED)? > 0,
        settler: node_count(graph, node, SETTLER)? > 0,
        members,
    };
    // The program takes from the one and pays the other.
    if body.oppressed && body.settler {
        return Err(NationsError::Stored(SETTLER));
    }
    Ok(body)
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

#[cfg(test)]
#[path = "nations_tests.rs"]
mod tests;
