//! The strikes of each period, read from its books onto the graph (PER-210).
//!
//! A strike is one `STRIKE` tie: the workplace and every household group with hours in it, on either side. It is
//! made in the first period hours are withheld at a workplace, and it carries who struck, where, for how long
//! and how it ended:
//!
//! - `strike/began`: the first period out;
//! - `strike/called`: the period in which the whole strike was first called, the same on every tie of a strike that spread
//!   to other workplaces (ADR506), or the first period out where nobody called one;
//! - `strike/turns`: how many periods running it has been out, so its last is `began + turns - 1`;
//! - `strike/end`: `STANDING`, or how it ended, written in the period after its last;
//! - `strike/hours` and `strike/turns-out`, on each group's membership: the hours the group has withheld in it
//!   and the periods it was out;
//! - `strike/helped`: the hours the group's members gave the strike in contacts at the workplace;
//! - `strike/through`: the hours the group worked at the workplace while people were out.
//!
//! So the tie holds everybody who was there, on either side of the strike: a group that only worked through it has no
//! hours withheld and no periods out. Who stood with whom is read from these four numbers in one place
//! (`crate::common_hours`).
//!
//! This step is the only writer of them. Nothing here decides anything: who struck and for how many hours is the
//! period's withheld-hours receipts summed by workplace and household, and how a strike ended is what the
//! register holds as the period opens ([`how_it_ended`]). A rule that made or cut a strike, or wrote one of these
//! fields, is refused, so the graph and the books cannot tell two stories.
//!
//! The step runs only in a campaign that declares room for strikes. The oldest strike that is over makes way when
//! that room is full. The caller discards the whole candidate on any returned error.

use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext,
};
use crate::material_world::{self, MaterialWorldRegister};
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::evaluator::{EvalCode, EvalError};
use babylon_bsl::manifest::Manifest;
use babylon_bsl::structural_verbs::{
    EffectExecutor, PendingWrite, UpdateOp, WriteOperand, WriteTarget,
};
use babylon_bsl::types::{BslType, EnumRegistry, FieldKind};
use babylon_bsl::write_log::{CollectingWriteLog, Write, WriteRecord};
use babylon_graph::stable_element::MintedStems;
use babylon_graph::substrate::{GraphError, GraphSubstrate, HyperedgeId, NodeId};
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId, WithheldReceipt};
use babylon_practice_contract::{
    OrganizerChoice, OrganizerOutcome, OrganizerPeriodJournalEntries, OrganizerReceipt,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Formatter, Result as FmtResult};
use std::result::Result as StdResult;

/// The native composition's governed rule identity.
pub const STRIKE_READING_ID: &str = "class/strike-reading";

const STRIKE: &str = "STRIKE";
/// The type of a strike's tie, as a scenario declares room for it.
pub(crate) const STRIKE_TYPE: &str = "HyperedgeType/STRIKE";
const WORKFORCE: &str = "WORKFORCE";
const BUSINESS: &str = "BUSINESS";
const HOUSEHOLD: &str = "HOUSEHOLD";
const BEGAN: &str = "strike/began";
const TURNS: &str = "strike/turns";
const CALLED: &str = "strike/called";
const END: &str = "strike/end";
const HOURS: &str = "strike/hours";
const TURNS_OUT: &str = "strike/turns-out";
const HELPED: &str = "strike/helped";
const THROUGH: &str = "strike/through";
const STRIKE_END: &str = "StrikeEnd";

/// Every field this step owns: no rule may write one.
pub(crate) const FIELDS: [&str; 8] = [BEGAN, TURNS, CALLED, END, HOURS, TURNS_OUT, HELPED, THROUGH];

/// How a strike stands, or how it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StrikeEnd {
    /// People were out in the last period read.
    Standing,
    /// The employer gave way.
    Won,
    /// The organization called it off.
    CalledOff,
    /// The people went back to work, with the call still standing or with no call to stand.
    WentBack,
}

impl StrikeEnd {
    const ALL: [Self; 4] = [Self::Standing, Self::Won, Self::CalledOff, Self::WentBack];

    const fn member(self) -> &'static str {
        match self {
            Self::Standing => "STANDING",
            Self::Won => "WON",
            Self::CalledOff => "CALLED_OFF",
            Self::WentBack => "WENT_BACK",
        }
    }
}

/// Closed refusals of the strike reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StrikeReadingError {
    /// A field the reading writes, or the names a strike's end can have, are undeclared or declared otherwise.
    FieldDeclaration(&'static str),
    /// A workplace or household node did not resolve.
    Node(MaterialStaffingError),
    /// A receipt names a site no staffing binding owns.
    UnknownWorkplace(SiteId),
    /// A receipt names a household no node binding owns.
    UnknownHousehold(FinalDemandPrincipalId),
    Graph(GraphError),
    /// A `STRIKE` tie holds no one workplace with its household groups.
    Shape(HyperedgeId),
    /// A stored value of a strike is not one this step writes.
    Stored(&'static str),
    /// A strike still standing was not out in the period before.
    Gap(HyperedgeId),
    /// More strikes stand at once than the campaign declares room for.
    Full(u64),
    /// A workforce is larger than the strike that could hold all of it.
    Crew {
        members: usize,
        room: u64,
    },
    /// The hours of a strike leave their exact range.
    Arithmetic,
    Effect {
        code: Option<EvalCode>,
        message: String,
    },
    Audit(ContractError),
}

impl std::fmt::Display for StrikeReadingError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "strike reading refused: {self:?}")
    }
}

impl std::error::Error for StrikeReadingError {}

impl From<EvalError> for StrikeReadingError {
    fn from(error: EvalError) -> Self {
        Self::Effect {
            code: error.code,
            message: error.message,
        }
    }
}

impl From<GraphError> for StrikeReadingError {
    fn from(error: GraphError) -> Self {
        Self::Graph(error)
    }
}

impl From<MaterialStaffingError> for StrikeReadingError {
    fn from(error: MaterialStaffingError) -> Self {
        Self::Node(error)
    }
}

type Result<T> = StdResult<T, StrikeReadingError>;

/// How many strikes a campaign's graph may hold, and how many members one may have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrikeRoom {
    strikes: u64,
    members: u64,
}

impl StrikeRoom {
    /// The room a scenario declares, if it declares any.
    #[must_use]
    pub fn declared(manifest: &Manifest) -> Option<Self> {
        let row = manifest.row(STRIKE_TYPE)?;
        Some(Self {
            strikes: row.ceiling,
            members: row.max_members?,
        })
    }

    /// Refuse a campaign in which a whole workforce could come out and not fit in one strike: found when the
    /// campaign is made, never by the turn it happens in.
    ///
    /// # Errors
    /// `Crew` for a workforce over the declared members.
    pub fn admit(self, graph: &impl GraphSubstrate) -> Result<()> {
        for workforce in graph.hyperedges(WORKFORCE) {
            let members = graph.members_of(workforce)?.len();
            if u64::try_from(members).map_or(true, |members| members > self.members) {
                return Err(StrikeReadingError::Crew {
                    members,
                    room: self.members,
                });
            }
        }
        Ok(())
    }
}

/// What the reading of one closed period needs from its books.
#[derive(Clone, Copy)]
pub struct StrikeBooks<'a> {
    /// The period the receipts are of.
    pub period: u64,
    pub withheld: &'a [WithheldReceipt],
    /// How the strike that was out at a workplace in the period before ended, asked only where nobody is out
    /// now or where it was won: [`how_it_ended`] of the register the period opened with.
    pub ended: &'a dyn Fn(SiteId) -> StrikeEnd,
    /// The period in which the strike that stands at a workplace was first called, wherever that was: [`first_called`] of
    /// the same register. Asked only where people come out anew.
    pub called: &'a dyn Fn(SiteId) -> Option<u64>,
    /// The hours each group worked at a workplace in the period, asked only where people are out.
    pub worked: &'a dyn Fn(SiteId) -> HoursByHome,
    /// The hours each group's members gave to contacts at a workplace in the period before, whose meeting closed after
    /// this step last ran ([`helped`] of the opening register). Asked only of a strike that was out then.
    pub helped: &'a dyn Fn(SiteId) -> HoursByHome,
}

/// Hours by household group; a group with none is left out.
pub type HoursByHome = BTreeMap<FinalDemandPrincipalId, u64>;

/// The recorded writes, their audit receipts and the ties made and cut; all empty where no one struck and no
/// strike ended.
#[derive(Debug, Default)]
pub struct StrikeReading {
    writes: Vec<WriteRecord>,
    audit_receipts: Vec<AuditReceipt>,
    shape: Option<MintedStems>,
}

impl StrikeReading {
    #[must_use]
    pub fn writes(&self) -> &[WriteRecord] {
        &self.writes
    }

    /// The audit receipts, and the ties made and cut, for the tick that keeps both.
    #[must_use]
    pub fn into_parts(self) -> (Vec<AuditReceipt>, Option<MintedStems>) {
        (self.audit_receipts, self.shape)
    }
}

/// How the strike that was out at `site` ended, from what the register holds as `period` opens, the period after
/// the strike's last.
///
/// An employer that gives way leaves a contract that holds from this period on or, where the organization keeps
/// no contracts, the order that raises the rate. A withdrawal ends only the strike at the named workplace.
/// With the call still standing, or none ever put, the people went back on their own.
#[must_use]
pub fn how_it_ended(opening: &MaterialWorldRegister, site: SiteId, period: u64) -> StrikeEnd {
    let (Some(config), Some(state)) = (opening.organizer_config(), opening.organizer_state())
    else {
        return StrikeEnd::WentBack;
    };
    if state.organization.as_ref().is_some_and(|book| {
        book.contracts
            .iter()
            .any(|row| row.site_id == site.as_bytes() && row.from_period == period)
    }) {
        return StrikeEnd::Won;
    }
    if material_world::strike_calls(config, state)
        .iter()
        .any(|call| call.site_id == site)
    {
        return StrikeEnd::WentBack;
    }
    // An employer can concede on the same close as the withdrawal. A win
    // takes precedence even in campaigns without a book of contracts.
    if opening
        .pay_fight()
        .and_then(|section| section.orders())
        .is_some_and(|orders| {
            orders.period == period && orders.rates.iter().any(|order| order.site_id == site)
        })
    {
        return StrikeEnd::Won;
    }
    // WithdrawStrike names no workplace: it calls the strike off wherever it stood (ADR506). It stood here where a call
    // was put here since the last withdrawal, and nobody gave way, which is told above.
    let Some(journal) = opening.organizer_journal() else {
        return StrikeEnd::WentBack;
    };
    if !journal.latest().is_some_and(|entries| {
        entries.period.checked_add(1) == Some(period)
            && entries
                .receipts()
                .any(|row| row.outcome == OrganizerOutcome::StrikeWithdrawn)
    }) {
        return StrikeEnd::WentBack;
    }
    let called_here = |row: &OrganizerReceipt| match (row.choice, row.outcome) {
        (OrganizerChoice::CallStrike { workplace, .. }, OrganizerOutcome::StrikeCalled) => {
            babylon_practice_contract::workplace_of(config, workplace)
                .is_some_and(|terms| terms.site_id == site.as_bytes())
        }
        _ => false,
    };
    let earlier = journal.periods.iter().rev().skip(1);
    let of_this_strike = earlier.take_while(|entries| {
        let mut receipts = entries.receipts();
        !receipts.any(|row| row.outcome == OrganizerOutcome::StrikeWithdrawn)
    });
    if of_this_strike
        .flat_map(OrganizerPeriodJournalEntries::receipts)
        .any(called_here)
    {
        return StrikeEnd::CalledOff;
    }
    StrikeEnd::WentBack
}

/// The period in which the strike that stands at `site` as the period opens was first called (ADR506). None where the
/// organization has no call there.
#[must_use]
pub fn first_called(opening: &MaterialWorldRegister, site: SiteId) -> Option<u64> {
    let (config, state) = (opening.organizer_config()?, opening.organizer_state()?);
    material_world::strike_calls(config, state)
        .iter()
        .any(|call| call.site_id == site)
        .then(|| state.standing_strike_began())?
}

/// The hours each group's members gave to contacts at `site` in the last period `opening` holds: those who work there and
/// those sent there from other workplaces (ADR506 R7).
#[must_use]
pub fn helped(opening: &MaterialWorldRegister, site: SiteId) -> HoursByHome {
    let mut given = HoursByHome::new();
    let meeting = opening
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .and_then(|entries| entries.meeting.as_ref());
    for contacts in meeting
        .into_iter()
        .flat_map(|meeting| &meeting.member_contacts)
    {
        let there = !contacts.at_doors
            && !contacts.on_common_land
            && !contacts.standing
            && contacts.at_prison.is_none();
        if there && contacts.workplace.site_id == site.as_bytes() {
            for row in &contacts.hours {
                let hours = given
                    .entry(FinalDemandPrincipalId::from_bytes(row.household))
                    .or_default();
                *hours = hours.saturating_add(row.hours);
            }
        }
    }
    given
}

/// A material rule cannot add or remove any of the engine's strikes.
pub(crate) fn strike_ids(graph: &impl GraphSubstrate) -> Vec<HyperedgeId> {
    let mut ids = graph.hyperedges(STRIKE);
    ids.sort_unstable();
    ids
}

/// One group's part in a strike.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Part {
    hours: u64,
    turns_out: u64,
    helped: u64,
    through: u64,
}

impl Part {
    /// Its four numbers with the field that holds each.
    const fn fields(self) -> [(&'static str, u64); 4] {
        [
            (HOURS, self.hours),
            (TURNS_OUT, self.turns_out),
            (HELPED, self.helped),
            (THROUGH, self.through),
        ]
    }

    /// Whether it is one this step could have written in a strike of `turns` periods.
    const fn sound(self, turns: u64) -> bool {
        (self.hours == 0) == (self.turns_out == 0)
            && self.turns_out <= turns
            && (self.hours > 0 || self.helped > 0 || self.through > 0)
    }
}

/// What a strike's tie says.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Strike {
    workplace: NodeId,
    began: u64,
    called: u64,
    turns: u64,
    end: StrikeEnd,
    parts: BTreeMap<NodeId, Part>,
}

/// One workplace's walkout across all participating households.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Walkout {
    /// First period with hours withheld.
    pub began: u64,
    /// Consecutive periods out.
    pub turns: u64,
    /// Hours withheld over the entire walkout.
    pub hours: u64,
    pub end: StrikeEnd,
}

/// Read the last walkout at each workplace independently of any current call.
pub(crate) fn latest_walkouts(
    graph: &impl GraphSubstrate,
    enums: &EnumRegistry,
) -> Result<BTreeMap<NodeId, Walkout>> {
    let mut latest = BTreeMap::<NodeId, Walkout>::new();
    let ids = strike_ids(graph);
    if ids.is_empty() {
        return Ok(latest);
    }
    let names = EndNames::read(enums)?;
    let mut seen = BTreeSet::new();
    for id in ids {
        let strike = read_strike(graph, &names, id)?;
        if !seen.insert((strike.workplace, strike.began))
            || strike.parts.values().all(|part| part.hours == 0)
            || !strike.parts.values().all(|part| part.sound(strike.turns))
        {
            return Err(StrikeReadingError::Shape(id));
        }
        let hours = strike
            .parts
            .values()
            .try_fold(0_u64, |sum, part| sum.checked_add(part.hours))
            .ok_or(StrikeReadingError::Arithmetic)?;
        if latest
            .get(&strike.workplace)
            .is_none_or(|old| strike.began > old.began)
        {
            latest.insert(
                strike.workplace,
                Walkout {
                    began: strike.began,
                    turns: strike.turns,
                    hours,
                    end: strike.end,
                },
            );
        }
    }
    Ok(latest)
}

/// Read one closed period's strikes onto the graph.
///
/// # Errors
/// Refuses undeclared fields, unresolved nodes, a stored strike this step could not have written, more strikes
/// standing at once than there is room for, or a refused effect.
pub fn apply_strike_reading(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    room: Option<StrikeRoom>,
    books: StrikeBooks<'_>,
) -> Result<StrikeReading> {
    let Some(room) = room else {
        return Ok(StrikeReading::default());
    };
    let names = EndNames::read(context.enums)?;
    let strikes = graph
        .hyperedges(STRIKE)
        .into_iter()
        .map(|id| Ok((id, read_strike(graph, &names, id)?)))
        .collect::<Result<Vec<_>>>()?;
    let standing = strikes
        .iter()
        .any(|(_, row)| row.end == StrikeEnd::Standing);
    if !standing && books.withheld.iter().all(|row| row.withheld_hours == 0) {
        return Ok(StrikeReading::default());
    }
    validate_fields(context)?;
    let places = Places::read(graph, context, composition)?;
    let out = places.out(books.withheld)?;
    let effects = plan(&strikes, out, room, books, &places, &names)?;
    apply(graph, context, room, effects, &names)
}

struct StrikePlan {
    cut: Vec<HyperedgeId>,
    made: Vec<Strike>,
    fields: Vec<PendingWrite>,
}

/// What the period does to the graph: the ties cut first, so that each leaves its room to the ones made.
fn plan(
    strikes: &[(HyperedgeId, Strike)],
    mut out: Crews,
    room: StrikeRoom,
    books: StrikeBooks<'_>,
    places: &Places,
    names: &EndNames,
) -> Result<StrikePlan> {
    let mut over = BTreeSet::new();
    let mut read = BTreeMap::new();
    let mut standing = 0_usize;
    for (id, strike) in strikes {
        if strike.end != StrikeEnd::Standing {
            over.insert((strike.began, *id));
            continue;
        }
        if strike.began.checked_add(strike.turns) != Some(books.period) {
            return Err(StrikeReadingError::Gap(*id));
        }
        let site = places.site(strike.workplace)?;
        let mut next = strike.clone();
        for (home, hours) in places.homes_of(&(books.helped)(site))? {
            let part = next.parts.entry(home).or_default();
            part.helped = more(part.helped, hours)?;
        }
        let end = (books.ended)(site);
        // A win ends it even if people are out again at once: that is the next strike.
        let crew = if end == StrikeEnd::Won {
            None
        } else {
            out.remove(&strike.workplace)
        };
        if let Some(crew) = crew {
            standing += 1;
            next.turns = more(next.turns, 1)?;
            stand(&mut next, &crew, &places.homes_of(&(books.worked)(site))?)?;
        } else {
            next.end = end;
            over.insert((strike.began, *id));
        }
        read.insert(*id, (strike, next));
    }
    let mut cut = Vec::new();
    let mut made = Vec::new();
    for (workplace, crew) in out {
        if u64::try_from(over.len() + standing).map_or(true, |held| held >= room.strikes) {
            // The oldest strike that is over makes way.
            let (_, oldest) = over
                .pop_first()
                .ok_or(StrikeReadingError::Full(room.strikes))?;
            read.remove(&oldest);
            cut.push(oldest);
        }
        standing += 1;
        let site = places.site(workplace)?;
        let mut strike = Strike {
            workplace,
            began: books.period,
            called: (books.called)(site).unwrap_or(books.period),
            turns: 1,
            end: StrikeEnd::Standing,
            parts: BTreeMap::new(),
        };
        stand(&mut strike, &crew, &places.homes_of(&(books.worked)(site))?)?;
        made.push(strike);
    }
    let mut fields = Vec::new();
    let mut remade = Vec::new();
    for (id, (before, after)) in read {
        if after.parts.len() == before.parts.len() {
            changes(id, before, &after, names, &mut fields)?;
        } else {
            // A tie's members never change: with more of them it is made again, whole, in the same place.
            cut.push(id);
            remade.push(after);
        }
    }
    remade.append(&mut made);
    Ok(StrikePlan {
        cut,
        made: remade,
        fields,
    })
}

/// The hours each group gave or withheld, by workplace and then group.
type Crews = BTreeMap<NodeId, BTreeMap<NodeId, u64>>;

/// Add a period in which `crew` was out while `worked` worked beside it.
fn stand(
    strike: &mut Strike,
    crew: &BTreeMap<NodeId, u64>,
    worked: &BTreeMap<NodeId, u64>,
) -> Result<()> {
    for (home, hours) in crew {
        let part = strike.parts.entry(*home).or_default();
        part.hours = more(part.hours, *hours)?;
        part.turns_out = more(part.turns_out, 1)?;
    }
    for (home, hours) in worked {
        let part = strike.parts.entry(*home).or_default();
        part.through = more(part.through, *hours)?;
    }
    Ok(())
}

/// The writes that take the tie `id` from `before` to `after`, which holds the same groups.
fn changes(
    id: HyperedgeId,
    before: &Strike,
    after: &Strike,
    names: &EndNames,
    fields: &mut Vec<PendingWrite>,
) -> Result<()> {
    let tie = WriteTarget::Hyperedge(id);
    if after.turns != before.turns {
        fields.push(set(tie.clone(), TURNS, exact(after.turns)?));
    }
    if after.end != before.end {
        fields.push(set(tie, END, names.ordinal(after.end)?));
    }
    for (member, part) in &after.parts {
        let was = before.parts[member].fields();
        for ((field, value), (_, old)) in part.fields().into_iter().zip(was) {
            if value != old {
                let target = WriteTarget::Membership {
                    hyperedge: id,
                    member: *member,
                };
                fields.push(set(target, field, exact(value)?));
            }
        }
    }
    Ok(())
}

fn more(value: u64, by: u64) -> Result<u64> {
    value.checked_add(by).ok_or(StrikeReadingError::Arithmetic)
}

fn exact(value: u64) -> Result<f64> {
    material_staffing::exact_real(value).map_err(|_| StrikeReadingError::Arithmetic)
}

fn set(target: WriteTarget, field: &str, value: f64) -> PendingWrite {
    PendingWrite {
        target,
        field: field.to_owned(),
        op: UpdateOp::Set,
        operand: WriteOperand::Real(value),
    }
}

/// The native writer supplies the complete membership on creation. Rules cannot
/// mint a tie with membership fields. Its name follows the same allocator as a rule's.
fn tie(
    graph: &mut impl GraphSubstrate,
    strike: &Strike,
    names: &EndNames,
    room: StrikeRoom,
) -> Result<HyperedgeId> {
    let mut members: Vec<_> = strike.parts.keys().copied().collect();
    members.push(strike.workplace);
    if u64::try_from(members.len()).map_or(true, |n| n > room.members) {
        return Err(StrikeReadingError::Crew {
            members: members.len(),
            room: room.members,
        });
    }
    members.sort_unstable();
    let id = graph.add_hyperedge(STRIKE, &members)?;
    graph.update_hyperedge_attribute(id, BEGAN, exact(strike.began)?)?;
    graph.update_hyperedge_attribute(id, CALLED, exact(strike.called)?)?;
    graph.update_hyperedge_attribute(id, TURNS, exact(strike.turns)?)?;
    graph.update_hyperedge_attribute(id, END, names.ordinal(strike.end)?)?;
    for (member, part) in &strike.parts {
        for (field, value) in part.fields() {
            graph.update_membership_attribute(id, *member, field, exact(value)?)?;
        }
    }
    Ok(id)
}

fn apply(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    room: StrikeRoom,
    plan: StrikePlan,
    names: &EndNames,
) -> Result<StrikeReading> {
    let changed = !plan.cut.is_empty() || !plan.made.is_empty();
    let mut stems = MintedStems::default();
    let mut writes = Vec::new();
    for id in plan.cut {
        graph.remove_hyperedge(id)?;
        writes.push(Write::HyperedgeRemoved { id });
    }
    for strike in plan.made {
        let id = tie(graph, &strike, names, room)?;
        stems.hyperedges.insert(id, "strike".to_owned());
        writes.push(Write::HyperedgeAdded {
            id,
            hyperedge_type: STRIKE.to_owned(),
        });
    }
    let mut log = CollectingWriteLog::new();
    let mut executor =
        EffectExecutor::observed(context.types, context.enums, STRIKE_READING_ID, &mut log);
    for update in plan.fields {
        executor.apply_pending_write(&update, graph)?;
    }
    // Cuts and additions precede the continuing strikes' writes in the one audit sequence.
    let records = writes
        .into_iter()
        .chain(log.records.into_iter().map(|record| record.write))
        .enumerate()
        .map(|(n, write)| {
            Ok(WriteRecord {
                rule: STRIKE_READING_ID.to_owned(),
                ordinal: u32::try_from(n).map_err(|_| StrikeReadingError::Arithmetic)?,
                write,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let contract = RuleContract {
        rule_id: STRIKE_READING_ID.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    let audit_receipts = causal_contract::reduce_audit_receipts(&contract, &[], &records)
        .map_err(StrikeReadingError::Audit)?;
    Ok(StrikeReading {
        writes: records,
        audit_receipts,
        shape: changed.then_some(stems),
    })
}

fn read_strike(graph: &impl GraphSubstrate, names: &EndNames, id: HyperedgeId) -> Result<Strike> {
    let mut workplace = None;
    let mut parts = BTreeMap::new();
    for node in graph.members_of(id)? {
        match graph.node_type_of(node)? {
            HOUSEHOLD => {
                let read = |field| whole(graph.membership_attribute(id, node, field)?, field);
                let part = Part {
                    hours: read(HOURS)?,
                    turns_out: read(TURNS_OUT)?,
                    helped: read(HELPED)?,
                    through: read(THROUGH)?,
                };
                parts.insert(node, part);
            }
            BUSINESS if workplace.is_none() => workplace = Some(node),
            _ => return Err(StrikeReadingError::Shape(id)),
        }
    }
    let read = |field| whole(graph.hyperedge_attribute(id, field)?, field);
    Ok(Strike {
        workplace: workplace.ok_or(StrikeReadingError::Shape(id))?,
        began: read(BEGAN)?,
        called: read(CALLED)?,
        turns: read(TURNS)?,
        end: names.end(graph.hyperedge_attribute(id, END)?)?,
        parts,
    })
}

fn whole(value: f64, field: &'static str) -> Result<u64> {
    if value < 0.0 || value.fract() != 0.0 {
        return Err(StrikeReadingError::Stored(field));
    }
    format!("{value:.0}")
        .parse()
        .map_err(|_| StrikeReadingError::Stored(field))
}

/// The numbers the graph stores for the names of a strike's end.
struct EndNames([(StrikeEnd, f64); 4]);

impl EndNames {
    fn read(enums: &EnumRegistry) -> Result<Self> {
        let undeclared = StrikeReadingError::FieldDeclaration(STRIKE_END);
        let Some(names) = enums.resolve(STRIKE_END) else {
            return Err(undeclared);
        };
        let mut ordinals = [(StrikeEnd::Standing, 0.0); 4];
        for (slot, end) in ordinals.iter_mut().zip(StrikeEnd::ALL) {
            let Some(ordinal) = enums.ordinal(names, end.member()) else {
                return Err(undeclared);
            };
            *slot = (end, f64::from(ordinal));
        }
        Ok(Self(ordinals))
    }

    fn ordinal(&self, end: StrikeEnd) -> Result<f64> {
        self.0
            .iter()
            .find_map(|(name, ordinal)| (*name == end).then_some(*ordinal))
            .ok_or(StrikeReadingError::FieldDeclaration(STRIKE_END))
    }

    fn end(&self, stored: f64) -> Result<StrikeEnd> {
        self.0
            .iter()
            .find_map(|(name, ordinal)| (ordinal.to_bits() == stored.to_bits()).then_some(*name))
            .ok_or(StrikeReadingError::Stored(END))
    }
}

/// The nodes of the campaign's workplaces and households, by the names its receipts use.
struct Places {
    sites: BTreeMap<SiteId, NodeId>,
    workplaces: BTreeMap<NodeId, SiteId>,
    homes: BTreeMap<FinalDemandPrincipalId, NodeId>,
}

impl Places {
    fn read(
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        composition: &StaffingComposition,
    ) -> Result<Self> {
        let mut places = Self {
            sites: BTreeMap::new(),
            workplaces: BTreeMap::new(),
            homes: BTreeMap::new(),
        };
        for row in composition.bindings() {
            let node = material_staffing::resolve_node(graph, context, row.subject(), BUSINESS)?;
            places.sites.insert(row.pool().site_id(), node);
            places.workplaces.insert(node, row.pool().site_id());
        }
        for row in composition.households() {
            let node = material_staffing::resolve_node(graph, context, row.subject(), HOUSEHOLD)?;
            places.homes.insert(row.principal(), node);
        }
        Ok(places)
    }

    fn site(&self, workplace: NodeId) -> Result<SiteId> {
        self.workplaces
            .get(&workplace)
            .copied()
            .ok_or(StrikeReadingError::Node(MaterialStaffingError::NodeBinding))
    }

    /// `hours` by the graph's nodes.
    fn homes_of(&self, hours: &HoursByHome) -> Result<BTreeMap<NodeId, u64>> {
        hours
            .iter()
            .filter(|(_, hours)| **hours > 0)
            .map(|(home, hours)| {
                let node = self.homes.get(home);
                let node = node.ok_or(StrikeReadingError::UnknownHousehold(*home))?;
                Ok((*node, *hours))
            })
            .collect()
    }

    /// The hours each household group withheld at each workplace; a receipt of no hours is nobody out.
    fn out(&self, withheld: &[WithheldReceipt]) -> Result<Crews> {
        let mut out = Crews::new();
        for row in withheld.iter().filter(|row| row.withheld_hours > 0) {
            let workplace = *self
                .sites
                .get(&row.site_id)
                .ok_or(StrikeReadingError::UnknownWorkplace(row.site_id))?;
            let home = *self
                .homes
                .get(&row.payee)
                .ok_or(StrikeReadingError::UnknownHousehold(row.payee))?;
            let hours = out.entry(workplace).or_default().entry(home).or_default();
            *hours = more(*hours, row.withheld_hours)?;
        }
        Ok(out)
    }
}

fn validate_fields(context: StaffingEffectContext<'_>) -> Result<()> {
    let on_members: BTreeSet<&str> = [HOURS, TURNS_OUT, HELPED, THROUGH].into();
    for field in FIELDS {
        let declared = context.types.fields.get(field);
        let typed = if field == END {
            context.enums.resolve(STRIKE_END).is_some_and(|names| {
                declared.is_some_and(|declaration| declaration.ty == BslType::Enum(names))
            })
        } else {
            declared.is_some_and(|declaration| {
                declaration.ty == BslType::Int && declaration.kind == FieldKind::Extensive
            })
        };
        let member = context
            .types
            .membership_fields
            .get(field)
            .map(String::as_str);
        if !typed || member != on_members.contains(field).then_some(HOUSEHOLD) {
            return Err(StrikeReadingError::FieldDeclaration(field));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "strike_reading_tests.rs"]
mod tests;
