//! People looking for work in a place are one list, whichever workplace let them go (A14 of ADR314, ADR494).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::members::MemberChances;
use super::{
    StaffingError, StaffingMemberBinding, StaffingMemberState, StaffingPoolBinding, StaffingPoolId,
    StaffingPoolState, StaffingReceipt, StaffingState, StaffingTransition,
};
use crate::financial::LayoffRecord;
use crate::{
    FinalDemandPrincipalId, LaborCapacityRow, MaterialCircuitError, MemberLaborCapacityRow,
    PayStepReceipt, PeriodOrderError, PlaceMoveReceipt, SiteId, StaffingMemberId,
    StaffingMemberReceipt, StaffingWorkRequest, StopReceipt, WorkplaceStanding,
};

/// The pools whose people look for work at one another: one place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaffingPlace {
    /// The pools of the place, in site order.
    pub pools: Vec<StaffingPoolId>,
}

/// A pool's members: one for each household of its place, in member order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolMembers {
    /// The pool.
    pub pool_id: StaffingPoolId,
    /// Its members.
    pub members: Vec<StaffingMemberState>,
}

/// The staffing of a closed period by the rules of the catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceStaffing {
    /// The staffing of the next period, each pool with the labor force it has after the moves.
    pub state: StaffingState,
    /// Every pool's members after the moves, in the order they were given.
    pub members: Vec<PoolMembers>,
    /// The hours of each pool in the next period: its employed persons at its hours a person.
    pub labor: Vec<LaborCapacityRow>,
    /// The hours of each member in the next period.
    pub member_labor: Vec<MemberLaborCapacityRow>,
    /// The engine's own decision, pool by pool and member by member, before any move.
    pub receipts: Vec<StaffingReceipt>,
    /// The engine's own decision for each member, before any move.
    pub member_receipts: Vec<StaffingMemberReceipt>,
    /// Every move of persons from one pool's reserve to a host.
    pub moves: Vec<PlaceMoveReceipt>,
    /// What the rules remember of each workplace after this close; the standing given, unchanged, when the
    /// catalog does not ask for the stop rule.
    pub standing: WorkplaceStanding,
    /// What the stop rule decided of each workplace, in site order; empty when the catalog does not ask.
    pub(crate) stops: Vec<StopReceipt>,
    /// The record of layoffs each member must hold after the close (the non-empty ones), when a program
    /// that pays after a layoff has recipients.
    pub(crate) records: Option<Vec<(StaffingMemberId, Vec<u64>)>>,
    /// The persons each pool still lacks for the hours it asked for, after the moves (A15, PF4). Built and used
    /// inside the close; not published.
    pub(crate) short: BTreeMap<StaffingPoolId, u64>,
    /// What employers decided of their pay at this close (PF4), in site and unit order; empty unless the catalog
    /// asks for `employers_move_pay`. `finish_with_place_staffing` applies them.
    pub(crate) pay_steps: Vec<PayStepReceipt>,
}

impl PlaceStaffing {
    /// What employers decided of their pay at this close by A15 (ADR323, PF4), in site and unit order: each
    /// workplace's old rate, its new rate and why. `finish_with_place_staffing` sets the new rates in the next
    /// state. Empty unless the catalog asks for `employers_move_pay`.
    #[must_use]
    pub fn pay_steps(&self) -> &[PayStepReceipt] {
        &self.pay_steps
    }
}

/// Why `staff_in_places` refused: the circuit's own refusal or the staffing's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaceStaffingError {
    /// The circuit refused.
    Circuit(MaterialCircuitError),
    /// The staffing refused.
    Staffing(StaffingError),
    /// An order of the period was refused by the staffing (ADR323).
    Order(PeriodOrderError),
}
impl From<PeriodOrderError> for PlaceStaffingError {
    fn from(error: PeriodOrderError) -> Self {
        Self::Order(error)
    }
}
impl From<MaterialCircuitError> for PlaceStaffingError {
    fn from(error: MaterialCircuitError) -> Self {
        Self::Circuit(error)
    }
}
impl From<StaffingError> for PlaceStaffingError {
    fn from(error: StaffingError) -> Self {
        Self::Staffing(error)
    }
}

/// The parts of `HouseholdChances`: this many are the chance of anyone whose household has none.
pub const ORDINARY_CHANCE: u64 = 10_000;

/// How often a household's people are taken on and let go beside anyone else's, in ten-thousandths of theirs: the average
/// over its people (ADR482). The circuit knows no reason for it. Whoever staffs the period says what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HouseholdChances {
    /// For those who looked for work as the period opened.
    pub taken_on: u64,
    /// For those let go in it, who look for work from then on.
    pub taken_on_again: u64,
    /// Of being let go.
    pub let_go: u64,
}

impl Default for HouseholdChances {
    fn default() -> Self {
        Self {
            taken_on: ORDINARY_CHANCE,
            taken_on_again: ORDINARY_CHANCE,
            let_go: ORDINARY_CHANCE,
        }
    }
}

/// The households whose people have not the same chance as everyone else.
pub type ChancesByHousehold = BTreeMap<FinalDemandPrincipalId, HouseholdChances>;

/// What the closed state says about pay and layoffs.
pub(crate) struct PlaceRules<'a> {
    /// The households that a program pays after a layoff.
    pub(crate) recipients: &'a BTreeSet<FinalDemandPrincipalId>,
    /// The members that can hold a record of layoffs: those whose employment term is a wage and whose payee is
    /// a recipient household of a program that pays after a layoff.
    pub(crate) holders: &'a BTreeSet<StaffingMemberId>,
    /// The periods a record of layoffs keeps; 0 when no program pays after a layoff.
    pub(crate) window: usize,
    /// The records of layoffs at the close.
    pub(crate) records: &'a [LayoffRecord],
    /// The largest wage of each site's employment terms, in millionths of a dollar.
    pub(crate) wages: &'a BTreeMap<SiteId, i128>,
    /// The most persons each limited workplace may employ after the close (the stop rule).
    pub(crate) limits: &'a BTreeMap<SiteId, u64>,
    /// The households whose people have not the same chance of work as everyone else.
    pub(crate) chances: &'a ChancesByHousehold,
}

impl PlaceRules<'_> {
    fn chances_of(&self, household: FinalDemandPrincipalId) -> HouseholdChances {
        self.chances.get(&household).copied().unwrap_or_default()
    }
}

/// One member of one pool, through the engine's decision and the moves.
struct Slot {
    /// The engine's own decision for the member.
    engine: StaffingMemberReceipt,
    /// The people looking for work that no record of layoffs covers, still there to be taken.
    uncovered: u64,
    /// The people the record covers, by the periods since they were laid off, still there to be taken.
    covered: Vec<u64>,
    /// The persons of this household that the pool took on from another pool.
    gained: u64,
    /// The persons of it taken by another pool.
    left: u64,
}

/// One pool through the period.
struct PoolWork {
    receipt: StaffingReceipt,
    /// Its place and its position in it.
    place: usize,
    position: usize,
    slots: Vec<Slot>,
    /// The place in `slots` of the first slot of each household.
    by_household: BTreeMap<FinalDemandPrincipalId, usize>,
    /// How many persons it lacks for the hours it asked for.
    need: u64,
}

fn refuse(error: StaffingError) -> PlaceStaffingError {
    PlaceStaffingError::Staffing(error)
}

/// Where each pool of the opening stands: its place and its position there. A pool in no place, in two, or a
/// place's pool the state does not hold is refused.
fn positions(
    opening: &StaffingState,
    places: &[StaffingPlace],
) -> Result<BTreeMap<StaffingPoolId, (usize, usize)>, PlaceStaffingError> {
    let mut at = BTreeMap::new();
    for (place, row) in places.iter().enumerate() {
        for (position, pool) in row.pools.iter().enumerate() {
            if at.insert(*pool, (place, position)).is_some() {
                return Err(refuse(StaffingError::DuplicatePool));
            }
        }
    }
    let known: BTreeSet<StaffingPoolId> = opening
        .pools()
        .iter()
        .map(|pool| pool.binding().pool_id())
        .collect();
    if at.len() != known.len() || at.keys().any(|pool| !known.contains(pool)) {
        return Err(refuse(StaffingError::PopulationInvariant));
    }
    Ok(at)
}

/// One slot for each member of a pool, in member order, from the engine's decision for the pool.
fn slots_of(
    receipt: &StaffingReceipt,
    members: &[StaffingMemberState],
    rules: &PlaceRules<'_>,
    records: &BTreeMap<StaffingMemberId, &LayoffRecord>,
    hires: Option<&[u64]>,
) -> Result<Vec<Slot>, PlaceStaffingError> {
    let chances = MemberChances {
        let_go: &|household| rules.chances_of(household).let_go,
        hires,
    };
    let rows = super::members::distribute_by_chances(receipt, members, &chances)?;
    let mut slots = Vec::with_capacity(rows.len());
    for engine in rows {
        let covered = if rules.window > 0 && rules.holders.contains(&engine.member.member_id()) {
            let held = records
                .get(&engine.member.member_id())
                .map_or(&[][..], |record| record.cohorts.as_slice());
            crate::financial::advance_layoffs_evenly(held, rules.window, &engine)?
        } else {
            Vec::new()
        };
        let looking_covered = covered.iter().try_fold(0_u64, |n, c| {
            n.checked_add(*c).ok_or(StaffingError::Arithmetic)
        })?;
        let uncovered = engine
            .closing_reserve
            .checked_sub(looking_covered)
            .ok_or_else(|| refuse(StaffingError::PopulationInvariant))?;
        slots.push(Slot {
            engine,
            uncovered,
            covered,
            gained: 0,
            left: 0,
        });
    }
    Ok(slots)
}

/// Every pool through the engine's decision, with who looks for work and who is lacking.
fn pools_decided(
    decided: &[StaffingReceipt],
    members: &[PoolMembers],
    at: &BTreeMap<StaffingPoolId, (usize, usize)>,
    rules: &PlaceRules<'_>,
    hires: &BTreeMap<StaffingPoolId, Vec<u64>>,
) -> Result<Vec<PoolWork>, PlaceStaffingError> {
    if members.len() != decided.len() {
        return Err(refuse(StaffingError::PopulationInvariant));
    }
    let mut pools = Vec::with_capacity(decided.len());
    // The first row of each pool and the first record of each member, found once for the call.
    let mut rows_of: BTreeMap<StaffingPoolId, &PoolMembers> = BTreeMap::new();
    for row in members {
        rows_of.entry(row.pool_id).or_insert(row);
    }
    let mut records: BTreeMap<StaffingMemberId, &LayoffRecord> = BTreeMap::new();
    for record in rules.records {
        records.entry(record.member_id).or_insert(record);
    }
    for receipt in decided {
        let binding = receipt.binding();
        let row = rows_of
            .get(&binding.pool_id())
            .ok_or_else(|| refuse(StaffingError::PopulationInvariant))?;
        let (place, position) = *at
            .get(&binding.pool_id())
            .ok_or_else(|| refuse(StaffingError::PopulationInvariant))?;
        let hours = binding.policy().hours_per_person();
        let asked = receipt.current_unretained_hours();
        let mut people = asked
            .div_ceil(hours)
            .saturating_sub(receipt.closing_employed());
        if let Some(limit) = rules.limits.get(&binding.site_id()) {
            people = people.min(limit.saturating_sub(receipt.closing_employed()));
        }
        let hires = hires.get(&binding.pool_id()).map(Vec::as_slice);
        let slots = slots_of(receipt, &row.members, rules, &records, hires)?;
        let mut by_household = BTreeMap::new();
        for (at, slot) in slots.iter().enumerate() {
            by_household
                .entry(slot.engine.member.household_id())
                .or_insert(at);
        }
        pools.push(PoolWork {
            receipt: receipt.clone(),
            place,
            position,
            slots,
            by_household,
            need: people,
        });
    }
    Ok(pools)
}

/// The pools of each place, in site order, as indices of `pools`.
fn place_pools(pools: &[PoolWork]) -> BTreeMap<usize, Vec<usize>> {
    let mut rows: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, pool) in pools.iter().enumerate() {
        rows.entry(pool.place).or_default().push(index);
    }
    for row in rows.values_mut() {
        row.sort_by_key(|&index| pools[index].position);
    }
    rows
}

/// The people of one household who look for work anywhere in a place and have a part in its openings.
struct Seekers {
    household: FinalDemandPrincipalId,
    /// How many of them are still to be taken on.
    left: u64,
    /// The lists they stand on, as pool, slot and how many of them leave it, in the order of the place.
    from: VecDeque<ListRow>,
}

/// A row of one list: its pool, its slot there and how many persons.
type ListRow = (usize, usize, u64);

fn total(rows: impl IntoIterator<Item = u64>) -> Result<u64, StaffingError> {
    rows.into_iter()
        .try_fold(0_u64, u64::checked_add)
        .ok_or(StaffingError::Arithmetic)
}

/// Everyone who looks for work in a place is one list (A14 of ADR314, ADR494): of the openings of the place each
/// household has the part that it has of the people looking, whichever workplace let them go, and so has each list
/// a household stands on. `wanted` is what each workplace would take on from its own list, and what it would still
/// lack. The rows are the persons of each slot of `pools` who find work. Where the people of some households are taken
/// on less often, each person looking counts for their chance, and no household gets more openings than it has people
/// looking (ADR482).
fn openings_shared(
    wanted: &[PoolWork],
    pools: &[usize],
    rules: &PlaceRules<'_>,
) -> Result<BTreeMap<FinalDemandPrincipalId, Vec<ListRow>>, StaffingError> {
    let mut looking: BTreeMap<_, Vec<ListRow>> = BTreeMap::new();
    let mut weights: BTreeMap<_, u64> = BTreeMap::new();
    for &pool in pools {
        for (slot, row) in wanted[pool].slots.iter().enumerate() {
            let persons = row
                .engine
                .closing_reserve
                .checked_add(row.engine.hires)
                .ok_or(StaffingError::Arithmetic)?;
            if persons > 0 {
                let household = row.engine.member.household_id();
                let chances = rules.chances_of(household);
                looking
                    .entry(household)
                    .or_default()
                    .push((pool, slot, persons));
                let since = row.engine.separations;
                let weight = (persons - since)
                    .checked_mul(chances.taken_on)
                    .zip(since.checked_mul(chances.taken_on_again))
                    .and_then(|(before, since)| before.checked_add(since))
                    .ok_or(StaffingError::Arithmetic)?;
                let held = weights.entry(household).or_default();
                *held = held.checked_add(weight).ok_or(StaffingError::Arithmetic)?;
            }
        }
    }
    let households = looking
        .values()
        .map(|rows| total(rows.iter().map(|row| row.2)))
        .collect::<Result<Vec<_>, _>>()?;
    let asked = pools
        .iter()
        .flat_map(|&pool| [wanted[pool].receipt.hires(), wanted[pool].need]);
    let openings = total(asked)?.min(total(households.iter().copied())?);
    let weights: Vec<u64> = weights.into_values().collect();
    let shares = super::members::capped_shares(openings, &weights, &households)?;
    for (rows, share) in looking.values_mut().zip(shares) {
        let lists: Vec<u64> = rows.iter().map(|row| row.2).collect();
        for (row, persons) in rows
            .iter_mut()
            .zip(super::proportional_shares(share, &lists)?)
        {
            row.2 = persons;
        }
    }
    Ok(looking)
}

/// Move `persons` of slot `(from, slot)` to the host's member of their household. Whether a record of layoffs
/// covers them, and since when, decides nothing: each cohort and the uncovered lose the part they have (ADR494).
fn take(
    pools: &mut [PoolWork],
    period: u64,
    host: usize,
    (from, slot): (usize, usize),
    persons: u64,
    moves: &mut Vec<PlaceMoveReceipt>,
) -> Result<(), PlaceStaffingError> {
    let source = &mut pools[from].slots[slot];
    let household = source.engine.member.household_id();
    let from_member = source.engine.member.member_id();
    let from_pool = source.engine.pool_id;
    let before = source.covered.clone();
    let uncovered = crate::financial::take_evenly(&mut source.covered, source.uncovered, persons)?;
    source.uncovered -= uncovered;
    source.left += persons;
    let mut leave = vec![(uncovered, None)];
    for (age, (was, is)) in before.iter().zip(&source.covered).enumerate() {
        leave.push((was - is, u8::try_from(age).ok()));
    }
    let host = &mut pools[host];
    let at = host
        .by_household
        .get(&household)
        .copied()
        .ok_or_else(|| refuse(StaffingError::PopulationInvariant))?;
    let slot = &mut host.slots[at];
    slot.gained += persons;
    moves.extend(
        leave
            .into_iter()
            .filter(|row| row.0 > 0)
            .map(|(persons, covered_age)| PlaceMoveReceipt {
                period,
                host_pool: host.receipt.binding().pool_id(),
                host_member: slot.engine.member.member_id(),
                from_pool,
                from_member,
                household_id: household,
                persons,
                covered_age,
            }),
    );
    Ok(())
}

/// Fill the host's lack from the people of its place who still have a part in its openings, each household by what
/// it has left.
fn fill(
    pools: &mut [PoolWork],
    period: u64,
    host: usize,
    seekers: &mut [Seekers],
    moves: &mut Vec<PlaceMoveReceipt>,
) -> Result<(), PlaceStaffingError> {
    let left: Vec<u64> = seekers.iter().map(|row| row.left).collect();
    let persons = pools[host].need.min(left.iter().sum());
    let shares = super::proportional_shares(persons, &left).map_err(refuse)?;
    pools[host].need -= persons;
    for (row, mut share) in seekers.iter_mut().zip(shares) {
        row.left -= share;
        while share > 0 {
            let (pool, slot, waiting) = row
                .from
                .front_mut()
                .ok_or_else(|| refuse(StaffingError::PopulationInvariant))?;
            debug_assert_eq!(
                pools[*pool].slots[*slot].engine.member.household_id(),
                row.household
            );
            let persons = share.min(*waiting);
            take(pools, period, host, (*pool, *slot), persons, moves)?;
            share -= persons;
            *waiting -= persons;
            if *waiting == 0 {
                row.from.pop_front();
            }
        }
    }
    Ok(())
}

/// A member's persons after the period, with the moves.
fn member_after(slot: &Slot) -> Result<StaffingMemberState, StaffingError> {
    let e = &slot.engine;
    let employed = e
        .closing_employed
        .checked_add(slot.gained)
        .ok_or(StaffingError::Arithmetic)?;
    let reserve = e
        .closing_reserve
        .checked_sub(slot.left)
        .ok_or(StaffingError::PopulationInvariant)?;
    let binding = StaffingMemberBinding::from_living_force(
        e.member.member_id(),
        e.member.household_id(),
        e.member.residence(),
        employed + reserve,
    );
    StaffingMemberState::try_new(binding, employed, reserve)
}

/// Staff a closed period whose people look for work in their place.
///
/// The engine first says how many persons each workplace wants, from its own list and beyond it. The openings are then
/// shared over everyone who looks for work in the place (`openings_shared`). A workplace takes on those of its own
/// list who have a part in them, and where it wants more it takes the rest from the other lists, the best-paying
/// workplace first.
///
/// # Errors
/// `Staffing(..)` for a pool in no place or in two, members that are not the pool's people, or arithmetic;
/// the circuit's refusal of a record of layoffs.
pub(crate) fn staff_places(
    opening: &StaffingState,
    requests: &[StaffingWorkRequest],
    members: &[PoolMembers],
    places: &[StaffingPlace],
    rules: &PlaceRules<'_>,
) -> Result<PlaceStaffing, PlaceStaffingError> {
    let at = positions(opening, places)?;
    let stop = |binding: &StaffingPoolBinding| rules.limits.get(&binding.site_id()).copied();
    let decided = super::advance_staffing_limited(opening, requests, stop)?;
    let wanted = pools_decided(decided.receipts(), members, &at, rules, &BTreeMap::new())?;
    let mut shared = Vec::new();
    // What each hiring pool employs once it has taken on those of its own list who have a part in the openings.
    let mut own: BTreeMap<StaffingPoolId, u64> = BTreeMap::new();
    // Whom it takes on of each household, where not everyone looking has the same chance.
    let mut chosen: BTreeMap<StaffingPoolId, Vec<u64>> = BTreeMap::new();
    for place in place_pools(&wanted).into_values() {
        let rows = openings_shared(&wanted, &place, rules).map_err(refuse)?;
        let alike = rows
            .keys()
            .all(|household| !rules.chances.contains_key(household));
        for &(pool, slot, persons) in rows.values().flatten() {
            let list = &wanted[pool];
            let id = list.receipt.binding().pool_id();
            *own.entry(id).or_default() += persons;
            if !alike {
                chosen
                    .entry(id)
                    .or_insert_with(|| vec![0; list.slots.len()])[slot] = persons;
            }
        }
        shared.push((place, rows));
    }
    let limits: BTreeMap<StaffingPoolId, u64> = decided
        .receipts()
        .iter()
        .filter(|receipt| receipt.hires() > 0)
        .map(|receipt| {
            let pool = receipt.binding().pool_id();
            let part = own.get(&pool).copied().unwrap_or(0);
            (pool, receipt.opening_employed() + part.min(receipt.hires()))
        })
        .collect();
    let decided = super::advance_staffing_limited(opening, requests, |binding| {
        limits
            .get(&binding.pool_id())
            .copied()
            .or_else(|| stop(binding))
    })?;
    let mut pools = pools_decided(decided.receipts(), members, &at, rules, &chosen)?;
    for (pool, wanted) in pools.iter_mut().zip(&wanted) {
        pool.need = (wanted.receipt.closing_employed() + wanted.need)
            .saturating_sub(pool.receipt.closing_employed());
    }
    let mut moves = Vec::new();
    for (place, rows) in shared {
        // A list whose own workplace still lacks people has given it everyone with a part in the openings.
        let mut seekers: Vec<Seekers> = rows
            .into_iter()
            .map(|(household, rows)| {
                let from: VecDeque<_> = rows
                    .into_iter()
                    .filter(|row| pools[row.0].need == 0)
                    .map(|(pool, slot, persons)| {
                        let hired = pools[pool].slots[slot].engine.hires;
                        (pool, slot, persons.saturating_sub(hired))
                    })
                    .filter(|row| row.2 > 0)
                    .collect();
                Seekers {
                    household,
                    left: from.iter().map(|row| row.2).sum(),
                    from,
                }
            })
            .collect();
        for host in hosts_of(&pools, &place, rules) {
            fill(&mut pools, opening.period(), host, &mut seekers, &mut moves)?;
        }
    }
    conclude(&decided, members, &pools, moves, rules)
}

/// The workplaces of a place that lack people, the best-paying first, then the one that lacks most, then by site.
fn hosts_of(pools: &[PoolWork], place: &[usize], rules: &PlaceRules<'_>) -> Vec<usize> {
    let mut hosts: Vec<usize> = place
        .iter()
        .copied()
        .filter(|&pool| pools[pool].need > 0)
        .collect();
    hosts.sort_by_key(|&i| {
        let wage = rules
            .wages
            .get(&pools[i].receipt.binding().site_id())
            .copied()
            .unwrap_or(0);
        (
            std::cmp::Reverse(wage),
            std::cmp::Reverse(pools[i].need),
            pools[i].position,
        )
    });
    hosts
}

/// The next period's staffing, hours and receipts, after the moves.
fn conclude(
    decided: &StaffingTransition,
    members: &[PoolMembers],
    pools: &[PoolWork],
    moves: Vec<PlaceMoveReceipt>,
    rules: &PlaceRules<'_>,
) -> Result<PlaceStaffing, PlaceStaffingError> {
    let next = decided.state().period();
    let mut states = Vec::with_capacity(pools.len());
    let mut labor = Vec::with_capacity(pools.len());
    let mut member_labor = Vec::new();
    let mut after: BTreeMap<StaffingPoolId, Vec<StaffingMemberState>> = BTreeMap::new();
    let mut member_receipts = Vec::new();
    let mut records = Vec::new();
    let mut short = BTreeMap::new();
    for (work, closing) in pools.iter().zip(decided.state().pools()) {
        let binding = work.receipt.binding();
        short.insert(binding.pool_id(), work.need);
        let hours = binding.policy().hours_per_person();
        let mut rows = Vec::with_capacity(work.slots.len());
        for slot in &work.slots {
            let state = member_after(slot)?;
            member_labor.push(MemberLaborCapacityRow {
                member_id: slot.engine.member.member_id(),
                period: next,
                available_hours: state
                    .employed()
                    .checked_mul(hours)
                    .ok_or(StaffingError::Arithmetic)?,
            });
            member_receipts.push(slot.engine.clone());
            let mut record = slot.covered.clone();
            while record.last() == Some(&0) {
                record.pop();
            }
            if !record.is_empty() {
                records.push((slot.engine.member.member_id(), record));
            }
            rows.push(state);
        }
        let employed: u64 = rows.iter().map(StaffingMemberState::employed).sum();
        let force: u64 = rows.iter().map(|row| row.employed() + row.reserve()).sum();
        let rebound = StaffingPoolBinding::try_new(
            binding.pool_id(),
            binding.site_id(),
            binding.unit_id(),
            force,
            binding.policy(),
            binding.work_sources().to_vec(),
        )?;
        states.push(StaffingPoolState::try_new(
            rebound,
            employed,
            force - employed,
            closing.previous_unretained_hours(),
        )?);
        labor.push(LaborCapacityRow {
            site_id: binding.site_id(),
            unit_id: binding.unit_id(),
            period: next,
            available: employed
                .checked_mul(hours)
                .ok_or(StaffingError::Arithmetic)?,
        });
        after.insert(binding.pool_id(), rows);
    }
    labor.sort_unstable_by_key(|row| (row.site_id, row.unit_id));
    records.sort_by_key(|row: &(StaffingMemberId, Vec<u64>)| row.0);
    let kept = members
        .iter()
        .map(|row| {
            let rows = after
                .remove(&row.pool_id)
                .ok_or(StaffingError::PopulationInvariant)?;
            Ok(PoolMembers {
                pool_id: row.pool_id,
                members: rows,
            })
        })
        .collect::<Result<Vec<_>, StaffingError>>()?;
    Ok(PlaceStaffing {
        state: StaffingState::try_new(next, states)?,
        members: kept,
        labor,
        member_labor,
        receipts: decided.receipts().to_vec(),
        member_receipts,
        moves,
        standing: WorkplaceStanding::opening(),
        stops: Vec::new(),
        records: (rules.window > 0 && !rules.recipients.is_empty()).then_some(records),
        short,
        pay_steps: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::{
        staff_places, ChancesByHousehold, HouseholdChances, PlaceRules, PlaceStaffing,
        PlaceStaffingError, PoolMembers, StaffingPlace,
    };
    use crate::adjustment::{self, SiteTest, StopHold};
    use crate::financial::LayoffRecord;
    use crate::{
        FinalDemandPrincipalId, SiteId, StaffingError, StaffingMemberBinding, StaffingMemberId,
        StaffingMemberState, StaffingPolicy, StaffingPoolBinding, StaffingPoolId,
        StaffingPoolState, StaffingState, StaffingWorkRequest, StaffingWorkSource, UnitId,
    };
    use std::collections::{BTreeMap, BTreeSet};

    const PERIOD: u64 = 5;
    const HPP: u64 = 10;

    fn site(pool: u8) -> SiteId {
        SiteId::from_bytes([pool; 32])
    }
    fn pool_id(pool: u8) -> StaffingPoolId {
        StaffingPoolId::from_bytes([pool; 32])
    }
    fn household(h: u8) -> FinalDemandPrincipalId {
        FinalDemandPrincipalId::from_bytes([100 + h; 32])
    }
    /// The member of household `h` at pool `pool`; the pool's own household has the same number.
    fn member_id(pool: u8, h: u8) -> StaffingMemberId {
        StaffingMemberId::from_bytes([if pool == h { pool } else { 50 + 8 * h + pool }; 32])
    }

    /// One person-holding member: `employed` at work and `reserve` looking.
    fn member(pool: u8, h: u8, employed: u64, reserve: u64) -> StaffingMemberState {
        let binding = StaffingMemberBinding::from_living_force(
            member_id(pool, h),
            household(h),
            "county:26163".parse().expect("a county"),
            employed + reserve,
        );
        StaffingMemberState::try_new(binding, employed, reserve).expect("a member")
    }

    /// A pool of the given members, which together are its people. `previous` is the hours it asked before.
    fn pool(
        pool: u8,
        members: &[(u8, u64, u64)],
        previous: u64,
    ) -> (StaffingPoolState, PoolMembers) {
        let rows: Vec<StaffingMemberState> = members
            .iter()
            .map(|&(h, employed, reserve)| member(pool, h, employed, reserve))
            .collect();
        let employed: u64 = members.iter().map(|m| m.1).sum();
        let force: u64 = members.iter().map(|m| m.1 + m.2).sum();
        let binding = StaffingPoolBinding::try_new(
            pool_id(pool),
            site(pool),
            UnitId::from_bytes([200; 32]),
            force,
            StaffingPolicy::one_period(HPP).expect("a schedule"),
            vec![StaffingWorkSource::MerchantHandling(site(pool))],
        )
        .expect("a binding");
        let state = StaffingPoolState::try_new(binding, employed, force - employed, previous)
            .expect("pool");
        (
            state,
            PoolMembers {
                pool_id: pool_id(pool),
                members: rows,
            },
        )
    }

    fn request(pool: u8, hours: u64) -> StaffingWorkRequest {
        StaffingWorkRequest::new(
            PERIOD,
            pool_id(pool),
            StaffingWorkSource::MerchantHandling(site(pool)),
            site(pool),
            UnitId::from_bytes([200; 32]),
            hours,
        )
    }

    /// A pool's number, its members as (household, employed, reserve), the hours it asks and asked before.
    type PoolRow<'a> = (u8, &'a [(u8, u64, u64)], u64, u64);

    struct Case {
        state: StaffingState,
        members: Vec<PoolMembers>,
        requests: Vec<StaffingWorkRequest>,
        places: Vec<StaffingPlace>,
        recipients: BTreeSet<FinalDemandPrincipalId>,
        wages: BTreeMap<SiteId, i128>,
        limits: BTreeMap<SiteId, u64>,
        records: Vec<LayoffRecord>,
        chances: ChancesByHousehold,
    }

    /// `pools` as `(number, members as (household, employed, reserve), hours asked, hours asked before)`.
    fn case(pools: &[PoolRow<'_>], places: &[&[u8]]) -> Case {
        let mut states = Vec::new();
        let mut members = Vec::new();
        let mut requests = Vec::new();
        for &(number, rows, asked, previous) in pools {
            let (state, pool_members) = pool(number, rows, previous);
            states.push(state);
            members.push(pool_members);
            requests.push(request(number, asked));
        }
        Case {
            state: StaffingState::try_new(PERIOD, states).expect("a state"),
            members,
            requests,
            places: places
                .iter()
                .map(|numbers| StaffingPlace {
                    pools: numbers.iter().map(|&n| pool_id(n)).collect(),
                })
                .collect(),
            recipients: BTreeSet::new(),
            wages: BTreeMap::new(),
            limits: BTreeMap::new(),
            records: Vec::new(),
            chances: ChancesByHousehold::new(),
        }
    }

    fn run(case: &Case) -> Result<PlaceStaffing, PlaceStaffingError> {
        // Every member of a recipient household is paid a wage here.
        let holders: BTreeSet<StaffingMemberId> = case
            .members
            .iter()
            .flat_map(|pool| pool.members.iter())
            .filter(|m| case.recipients.contains(&m.binding().household_id()))
            .map(|m| m.binding().member_id())
            .collect();
        let rules = PlaceRules {
            recipients: &case.recipients,
            holders: &holders,
            window: if case.recipients.is_empty() { 0 } else { 7 },
            records: &case.records,
            wages: &case.wages,
            limits: &case.limits,
            chances: &case.chances,
        };
        staff_places(
            &case.state,
            &case.requests,
            &case.members,
            &case.places,
            &rules,
        )
    }

    fn force(state: &StaffingState) -> u64 {
        state
            .pools()
            .iter()
            .map(|p| p.binding().labor_force())
            .sum()
    }

    /// The persons of every pool are the persons of its members, and no person was made or lost.
    fn assert_kept(case: &Case, placed: &PlaceStaffing) {
        assert_eq!(force(&case.state), force(&placed.state), "people are kept");
        for pool in placed.state.pools() {
            let members = placed
                .members
                .iter()
                .find(|m| m.pool_id == pool.binding().pool_id())
                .expect("the pool's members");
            let employed: u64 = members
                .members
                .iter()
                .map(StaffingMemberState::employed)
                .sum();
            let reserve: u64 = members
                .members
                .iter()
                .map(StaffingMemberState::reserve)
                .sum();
            assert_eq!(employed, pool.employed(), "the members' employed");
            assert_eq!(reserve, pool.reserve(), "the members' reserve");
            assert_eq!(employed + reserve, pool.binding().labor_force());
        }
    }

    /// Households 1 and 2 are the places' two households. Pool 1 (a host: seven people at work, asks for 100
    /// hours, so lacks 3); pool 2 holds 2 of household 2 looking for work (uncovered) and 4 of household 1
    /// who have just been let go (covered, age 0).
    fn takes_case() -> Case {
        let mut case = case(
            &[
                (1, &[(1, 7, 0), (2, 0, 0)], 100, 100),
                (2, &[(2, 0, 2), (1, 4, 0)], 0, 0),
            ],
            &[&[1, 2]],
        );
        case.recipients.insert(household(1));
        case
    }

    /// Who moved in a close: from which pool, of which household, how many and how long ago they were laid off.
    fn moved(placed: &PlaceStaffing) -> Vec<(StaffingPoolId, u8, u64, Option<u8>)> {
        placed
            .moves
            .iter()
            .map(|m| {
                let household = m.household_id.as_bytes()[0] - 100;
                (m.from_pool, household, m.persons, m.covered_age)
            })
            .collect()
    }

    #[test]
    fn a_host_takes_each_household_by_how_many_of_it_look() {
        let case = takes_case();
        let placed = run(&case).expect("the place staffs");
        // Four of household 1 look and two of household 2, so of three openings they have two and one.
        assert_eq!(
            moved(&placed),
            [(pool_id(2), 1, 2, Some(0)), (pool_id(2), 2, 1, None)]
        );
        assert!(placed.moves.iter().all(|m| m.host_pool == pool_id(1)));
        assert_eq!(placed.moves[0].host_member, member_id(1, 1));
        assert_eq!(placed.moves[1].host_member, member_id(1, 2));
        assert_eq!(placed.moves[0].from_member, member_id(2, 1));
        assert_eq!(placed.moves[1].from_member, member_id(2, 2));
        let host = &placed.state.pools()[0];
        assert_eq!((host.employed(), host.binding().labor_force()), (10, 10));
        let source = &placed.state.pools()[1];
        assert_eq!((source.employed(), source.reserve()), (0, 3));
        assert_kept(&case, &placed);
    }

    /// Household 1's people at work and looking after a close, then household 2's.
    fn after(placed: &PlaceStaffing) -> [(u64, u64); 2] {
        [1, 2].map(|h| {
            let rows = placed.members.iter().flat_map(|pool| &pool.members);
            rows.filter(|row| row.binding().household_id() == household(h))
                .fold((0, 0), |(at_work, looking), row| {
                    (at_work + row.employed(), looking + row.reserve())
                })
        })
    }

    /// ADR482: a hundred of each household look for work. Those of the first are called back 74 times where the others
    /// are called back a hundred times.
    #[test]
    fn people_called_back_less_often_get_fewer_of_the_openings_and_never_change_how_many_there_are()
    {
        let play = |openings: u64, chances: HouseholdChances| {
            let mut case = case(
                &[
                    (1, &[(1, 0, 60), (2, 0, 30)], 0, 0),
                    (2, &[(1, 0, 40), (2, 0, 70)], openings * HPP, openings * HPP),
                ],
                &[&[1, 2]],
            );
            case.chances.insert(household(1), chances);
            let placed = run(&case).expect("the place staffs");
            assert_kept(&case, &placed);
            after(&placed).map(|row| row.0)
        };
        let seldom = HouseholdChances {
            taken_on: 7_400,
            ..HouseholdChances::default()
        };
        assert_eq!(play(40, HouseholdChances::default()), [20, 20]);
        assert_eq!(play(40, seldom), [17, 23]);
        assert_eq!(
            play(190, seldom),
            [90, 100],
            "where hands are short everybody works"
        );
        assert_eq!(play(250, seldom), [100, 100]);
    }

    #[test]
    fn people_let_go_more_often_lose_more_of_the_jobs_that_go() {
        let mut case = case(
            &[(1, &[(1, 100, 0), (2, 100, 0)], 172 * HPP, 172 * HPP)],
            &[&[1]],
        );
        let lost = |case: &Case| after(&run(case).expect("the place staffs")).map(|row| row.1);
        assert_eq!(lost(&case), [14, 14]);
        let often = HouseholdChances {
            let_go: 18_000,
            ..HouseholdChances::default()
        };
        case.chances.insert(household(1), often);
        assert_eq!(lost(&case), [18, 10]);
    }

    /// Workplace 1 lets twenty go. Workplace 2 has ten openings, and those just let go of household 1 are never called.
    #[test]
    fn those_just_let_go_have_a_chance_of_their_own() {
        let mut case = case(
            &[
                (1, &[(1, 20, 10), (2, 0, 0)], 0, 0),
                (2, &[(1, 0, 0), (2, 0, 10)], 10 * HPP, 10 * HPP),
            ],
            &[&[1, 2]],
        );
        let hired = |case: &Case| after(&run(case).expect("the place staffs")).map(|row| row.0);
        // Thirty and ten look: seven and a half against two and a half.
        assert_eq!(hired(&case), [8, 2]);
        let not_again = HouseholdChances {
            taken_on_again: 0,
            ..HouseholdChances::default()
        };
        case.chances.insert(household(1), not_again);
        assert_eq!(hired(&case), [5, 5]);
    }

    /// ADR494: the people looking for work in a place are one list. A workplace with openings and people of its own
    /// to call does not call them all while another workplace's people wait.
    #[test]
    fn a_workplace_s_own_people_do_not_stand_first() {
        let case = case(
            &[
                (1, &[(1, 5, 4), (2, 0, 0)], 90, 90),
                (2, &[(1, 0, 0), (2, 5, 4)], 50, 50),
            ],
            &[&[1, 2]],
        );
        let placed = run(&case).expect("the place staffs");
        // Pool 1 wants four more, and has four of its own looking. Four of each household look, so each has two.
        assert_eq!(placed.receipts[0].hires(), 2);
        assert_eq!(moved(&placed), [(pool_id(2), 2, 2, None)]);
        let after: Vec<_> = placed
            .state
            .pools()
            .iter()
            .map(|pool| (pool.employed(), pool.reserve()))
            .collect();
        assert_eq!(after, [(9, 2), (5, 2)]);
        assert_kept(&case, &placed);
    }

    /// Where a place asks for more people than look, everyone finds work, and the workplace that pays least is
    /// the one left short.
    #[test]
    fn where_openings_are_more_than_the_people_looking_everyone_finds_work() {
        let mut case = case(
            &[
                (1, &[(1, 5, 2), (2, 0, 0)], 90, 90),
                (2, &[(1, 0, 0), (2, 5, 1)], 90, 90),
            ],
            &[&[1, 2]],
        );
        case.wages.insert(site(1), 11_000_000);
        case.wages.insert(site(2), 10_000_000);
        let placed = run(&case).expect("the place staffs");
        assert_eq!(
            placed
                .state
                .pools()
                .iter()
                .map(StaffingPoolState::reserve)
                .sum::<u64>(),
            0
        );
        assert_eq!(placed.short.values().sum::<u64>(), 5);
        assert_kept(&case, &placed);
    }

    /// A workplace can take people from another list while some of its own still look. Those it gained were never on
    /// its own record of layoffs, so the record of its own people stays as it was.
    #[test]
    fn the_people_a_workplace_gains_leave_its_own_layoffs_as_they_are() {
        let mut case = case(
            &[
                (1, &[(1, 5, 4), (2, 0, 0)], 90, 90),
                (2, &[(1, 0, 4), (2, 5, 0)], 50, 50),
            ],
            &[&[1, 2]],
        );
        case.recipients.insert(household(1));
        case.records.push(LayoffRecord {
            member_id: member_id(1, 1),
            hours_per_person: HPP,
            cohorts: vec![4],
        });
        let placed = run(&case).expect("the place staffs");
        assert_eq!(moved(&placed), [(pool_id(2), 1, 2, None)]);
        // Two of its four came back, so its record holds the other two, and the two it gained are on none.
        let host = &placed.members[0].members[0];
        assert_eq!((host.employed(), host.reserve()), (9, 2));
        assert_eq!(placed.records, Some(vec![(member_id(1, 1), vec![0, 2])]));
        assert_kept(&case, &placed);
    }

    /// How the openings are shared changes who works and never how many: a place that asks for no more people than
    /// it has employs every one it asks for.
    #[test]
    fn a_place_employs_as_many_as_it_asks_for() {
        let mut draw = 7_u64;
        let mut next = |below: u64| {
            draw = draw
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (draw >> 33) % below
        };
        for round in 0..200 {
            let rows: Vec<Vec<(u8, u64, u64)>> = (1..=4)
                .map(|_| (1..=3).map(|h| (h, next(9), next(9))).collect())
                .collect();
            let asked: Vec<(u64, u64)> = rows
                .iter()
                .map(|_| (next(20) * HPP, next(20) * HPP))
                .collect();
            let pools: Vec<PoolRow<'_>> = (1_u8..)
                .zip(rows.iter().zip(&asked))
                .map(|(pool, (rows, &(now, before)))| (pool, rows.as_slice(), now, before))
                .collect();
            let mut case = case(&pools, &[&[1, 2, 3, 4]]);
            if round % 2 == 0 {
                case.recipients.insert(household(1));
            }
            let placed = run(&case).expect("the place staffs");
            let wanted: u64 = asked
                .iter()
                .zip(&rows)
                .map(|(&(now, before), rows)| {
                    let own: u64 = rows.iter().map(|row| row.1 + row.2).sum();
                    (now / HPP).max((before / HPP).min(own))
                })
                .sum();
            let employed: u64 = placed
                .state
                .pools()
                .iter()
                .map(StaffingPoolState::employed)
                .sum();
            assert_eq!(
                employed,
                wanted.min(force(&case.state)),
                "round {round}: {rows:?} {asked:?}"
            );
            assert_kept(&case, &placed);
        }
    }

    /// ADR494: of the people of one household on one list each has the same chance, however long ago they were laid off
    /// and whether a benefit is left to them, both at the workplace that let them go and at another.
    #[test]
    fn people_with_and_without_a_benefit_find_work_alike() {
        let shares = |own: bool| {
            let need = |here: bool| if here { 100 } else { 0 };
            let mut case = case(
                &[
                    (1, &[(1, 5, 200)], (need(own) + 5) * HPP, 5 * HPP),
                    (2, &[(1, 5, 0)], (need(!own) + 5) * HPP, 5 * HPP),
                ],
                &[&[1, 2]],
            );
            case.recipients.insert(household(1));
            case.records.push(LayoffRecord {
                member_id: member_id(1, 1),
                hours_per_person: HPP,
                cohorts: vec![80, 40],
            });
            let placed = run(&case).expect("the place staffs");
            assert_kept(&case, &placed);
            assert_eq!(placed.members[0].members[0].reserve(), 100);
            placed.records
        };
        // Of 200, 80 were laid off a period ago, 40 two periods ago and 80 have no benefit left: half of each go.
        let half = Some(vec![(member_id(1, 1), vec![0, 40, 20])]);
        assert_eq!(shares(true), half);
        assert_eq!(shares(false), half);
    }

    /// PER-371: the order in which a caller gives a pool's members decides nothing. The engine reads them in
    /// member order, so the tick (which keeps them by member id) and the country bench (which keeps a pool's
    /// own members first) staff alike.
    #[test]
    fn the_order_a_pool_s_members_are_given_in_decides_nothing() {
        let staffed = |source: &[(u8, u64, u64)]| {
            let case = case(
                &[(1, &[(1, 7, 0), (2, 0, 0)], 100, 100), (2, source, 0, 0)],
                &[&[1, 2]],
            );
            let placed = run(&case).expect("the place staffs");
            assert_kept(&case, &placed);
            placed
        };
        // The host lacks three; each household has two people looking for work at pool 2.
        let one = staffed(&[(1, 0, 2), (2, 0, 2)]);
        let other = staffed(&[(2, 0, 2), (1, 0, 2)]);
        assert_eq!(one, other);
        // Two of each look for three openings: the odd one goes to the household with the lower id.
        assert_eq!(
            moved(&one),
            [(pool_id(2), 1, 2, None), (pool_id(2), 2, 1, None)]
        );
        let ids: Vec<_> = one.members[1]
            .members
            .iter()
            .map(|m| m.binding().member_id())
            .collect();
        assert_eq!(
            ids,
            [member_id(2, 2), member_id(2, 1)],
            "rows in member order"
        );
    }

    #[test]
    fn the_highest_wage_is_served_first() {
        let mut case = case(
            &[
                (1, &[(1, 5, 0), (2, 0, 0), (3, 0, 0)], 70, 70),
                (2, &[(2, 5, 0), (1, 0, 0), (3, 0, 0)], 70, 70),
                (3, &[(3, 0, 3), (1, 0, 0), (2, 0, 0)], 0, 0),
            ],
            &[&[1, 2, 3]],
        );
        case.wages.insert(site(1), 10_000_000);
        case.wages.insert(site(2), 11_000_000);
        let placed = run(&case).expect("the place staffs");
        let taken = |host: u8| -> u64 {
            placed
                .moves
                .iter()
                .filter(|m| m.host_pool == pool_id(host))
                .map(|m| m.persons)
                .sum()
        };
        assert_eq!((taken(2), taken(1)), (2, 1));
        assert_kept(&case, &placed);
    }

    #[test]
    fn a_seeker_stays_in_their_place() {
        let case = case(
            &[(1, &[(1, 5, 0)], 70, 70), (2, &[(2, 0, 3)], 0, 0)],
            &[&[1], &[2]],
        );
        let placed = run(&case).expect("the places staff");
        assert_eq!(placed.moves.len(), 0);
        assert_eq!(placed.state.pools()[0].employed(), 5);
        assert_eq!(placed.state.pools()[1].reserve(), 3);
        assert_kept(&case, &placed);
    }

    #[test]
    fn a_move_keeps_every_person() {
        let case = takes_case();
        let placed = run(&case).expect("the place staffs");
        assert_kept(&case, &placed);
        assert_eq!(
            placed
                .member_receipts
                .iter()
                .map(|r| r.closing_employed + r.closing_reserve)
                .sum::<u64>(),
            force(&case.state),
            "the engine's own decision before any move"
        );
    }

    #[test]
    fn a_pool_in_no_place_is_refused() {
        let case = case(
            &[(1, &[(1, 5, 0)], 70, 70), (2, &[(2, 0, 3)], 0, 0)],
            &[&[1]],
        );
        assert_eq!(
            run(&case),
            Err(PlaceStaffingError::Staffing(
                StaffingError::PopulationInvariant
            ))
        );
    }

    #[test]
    fn a_pool_in_two_places_is_refused() {
        let case = case(
            &[(1, &[(1, 5, 0)], 70, 70), (2, &[(2, 0, 3)], 0, 0)],
            &[&[1, 2], &[2]],
        );
        assert_eq!(
            run(&case),
            Err(PlaceStaffingError::Staffing(StaffingError::DuplicatePool))
        );
    }

    #[test]
    fn a_limit_caps_what_a_host_takes() {
        let mut case = takes_case();
        // Pool 1 employs 7 and lacks 3; with room for one more person it takes one.
        case.limits.insert(site(1), 8);
        let placed = run(&case).expect("the place staffs");
        let taken: u64 = placed.moves.iter().map(|m| m.persons).sum();
        assert_eq!(taken, 1);
        assert_eq!(placed.state.pools()[0].employed(), 8);
        assert_kept(&case, &placed);
    }

    #[test]
    fn a_limit_below_the_employed_lets_people_go_to_the_reserve() {
        let mut case = case(&[(1, &[(1, 7, 0)], 70, 70)], &[&[1]]);
        case.limits.insert(site(1), 3);
        let placed = run(&case).expect("the place staffs");
        let pool = &placed.state.pools()[0];
        assert_eq!((pool.employed(), pool.reserve()), (3, 4));
        assert_kept(&case, &placed);
    }

    fn test_of(attended: u64, unattended: u64) -> SiteTest {
        SiteTest {
            available: attended + unattended,
            attended,
            unattended,
            bill: 0,
            cash: 0,
            employed: 5,
            hours_per_person: 8,
            rate: 10_000_000,
        }
    }

    #[test]
    fn a_workplace_that_could_not_pay_keeps_whom_it_paid() {
        let verdict = adjustment::judge(StopHold::Free, &test_of(20, 20)).expect("a verdict");
        assert!(verdict.could_not_pay);
        assert_eq!(verdict.hold, StopHold::Held);
        assert_eq!(verdict.limit, Some(3));
    }

    #[test]
    fn a_held_workplace_that_paid_everyone_is_free() {
        let verdict = adjustment::judge(StopHold::Held, &test_of(40, 0)).expect("a verdict");
        assert!(!verdict.could_not_pay);
        assert_eq!(verdict.hold, StopHold::Free);
        assert_eq!(verdict.limit, None);
    }

    #[test]
    fn a_held_workplace_hires_only_as_far_as_its_money() {
        let test = SiteTest {
            available: 0,
            bill: 400_000_000,
            cash: 500_000_000,
            ..test_of(0, 0)
        };
        let verdict = adjustment::judge(StopHold::Held, &test).expect("a verdict");
        assert!(!verdict.could_not_pay);
        assert_eq!(verdict.hold, StopHold::Held);
        assert_eq!(verdict.limit, Some(6));
    }

    #[test]
    fn a_free_workplace_that_paid_has_no_limit() {
        let verdict = adjustment::judge(StopHold::Free, &test_of(40, 0)).expect("a verdict");
        assert_eq!(verdict.hold, StopHold::Free);
        assert_eq!(verdict.limit, None);
    }

    #[test]
    fn a_held_workplace_that_owes_its_own_wages_hires_nobody() {
        let test = SiteTest {
            available: 0,
            bill: 600_000_000,
            cash: 500_000_000,
            ..test_of(0, 0)
        };
        let verdict = adjustment::judge(StopHold::Held, &test).expect("a verdict");
        assert_eq!(verdict.limit, Some(5));
    }

    #[test]
    fn the_stop_rule_neither_frees_nor_holds_on_struck_hours() {
        let test = |employed, available, attended, unattended| SiteTest {
            available,
            attended,
            unattended,
            bill: 0,
            cash: 0,
            employed,
            hours_per_person: 10,
            rate: 10_000_000,
        };
        // Two of four struck; of the other twenty hours ten were paid: the two it paid and the two struck.
        let partly =
            adjustment::judge_struck(StopHold::Free, &test(4, 20, 10, 10), 2).expect("a verdict");
        assert_eq!(
            (partly.could_not_pay, partly.hold, partly.limit),
            (true, StopHold::Held, Some(3))
        );
        assert_eq!(
            adjustment::judge(StopHold::Free, &test(4, 20, 10, 10))
                .expect("a verdict")
                .limit,
            Some(1)
        );
        // All struck, free before: still free and not limited.
        let all =
            adjustment::judge_struck(StopHold::Free, &test(4, 0, 0, 0), 4).expect("a verdict");
        assert_eq!(
            (all.could_not_pay, all.hold, all.limit),
            (false, StopHold::Free, None)
        );
        // All struck, held before: still held, and its money's hires come on top of the four struck.
        let held = adjustment::judge_struck(
            StopHold::Held,
            &SiteTest {
                cash: 500_000_000,
                ..test(4, 0, 0, 0)
            },
            4,
        )
        .expect("a verdict");
        assert_eq!(
            (held.could_not_pay, held.hold, held.limit),
            (false, StopHold::Held, Some(9))
        );
        // More struck than employed is refused.
        assert!(adjustment::judge_struck(StopHold::Free, &test(4, 0, 0, 0), 5).is_err());
    }

    /// The size test of the staffing in places. Its pools and members are numbered from a `u32`.
    mod size {
        use super::*;

        const POOLS: u32 = 2_000;
        const HOUSEHOLDS: u8 = 20;

        /// An id of a kind, made from two numbers; big-endian, so that ids sort as the numbers do.
        fn bytes(kind: u8, first: u32, second: u32) -> [u8; 32] {
            let mut bytes = [kind; 32];
            bytes[..4].copy_from_slice(&first.to_be_bytes());
            bytes[4..8].copy_from_slice(&second.to_be_bytes());
            bytes
        }

        fn big_site(pool: u32) -> SiteId {
            SiteId::from_bytes(bytes(1, pool, 0))
        }

        fn big_pool_id(pool: u32) -> StaffingPoolId {
            StaffingPoolId::from_bytes(bytes(2, pool, 0))
        }

        fn big_member_id(pool: u32, household: u8) -> StaffingMemberId {
            StaffingMemberId::from_bytes(bytes(3, pool, u32::from(household)))
        }

        fn member_of(
            pool: u32,
            household_number: u8,
            employed: u64,
            reserve: u64,
        ) -> StaffingMemberState {
            let binding = StaffingMemberBinding::from_living_force(
                big_member_id(pool, household_number),
                household(household_number),
                "county:26163".parse().expect("a county"),
                employed + reserve,
            );
            StaffingMemberState::try_new(binding, employed, reserve).expect("a member")
        }

        /// A pool whose people are one member for each household: all at work (a host, which asks for
        /// three more persons than it has) or all looking (a source, which asks for nothing).
        fn big_pool(
            pool: u32,
            host: bool,
        ) -> (StaffingPoolState, PoolMembers, StaffingWorkRequest) {
            let (employed, reserve, asked, previous) =
                if host { (1, 0, 230, 200) } else { (0, 1, 0, 0) };
            let rows: Vec<StaffingMemberState> = (0..HOUSEHOLDS)
                .map(|number| member_of(pool, number, employed, reserve))
                .collect();
            let force = u64::from(HOUSEHOLDS) * (employed + reserve);
            let binding = StaffingPoolBinding::try_new(
                big_pool_id(pool),
                big_site(pool),
                UnitId::from_bytes([200; 32]),
                force,
                StaffingPolicy::one_period(HPP).expect("a schedule"),
                vec![StaffingWorkSource::MerchantHandling(big_site(pool))],
            )
            .expect("a binding");
            let state = StaffingPoolState::try_new(
                binding,
                u64::from(HOUSEHOLDS) * employed,
                u64::from(HOUSEHOLDS) * reserve,
                previous,
            )
            .expect("a pool");
            let request = StaffingWorkRequest::new(
                PERIOD,
                big_pool_id(pool),
                StaffingWorkSource::MerchantHandling(big_site(pool)),
                big_site(pool),
                UnitId::from_bytes([200; 32]),
                asked,
            );
            (
                state,
                PoolMembers {
                    pool_id: big_pool_id(pool),
                    members: rows,
                },
                request,
            )
        }

        /// A guard against a square coming back: 2,000 pools of one place, half of them hosts that lack
        /// three persons and half of them holding people who look for work, with a record of layoffs for each
        /// of the people who look. It times nothing; it sees that the place staffs and every person is kept.
        #[test]
        fn many_pools_of_one_place_staff_in_place() {
            let mut states = Vec::new();
            let mut members = Vec::new();
            let mut requests = Vec::new();
            let mut records = Vec::new();
            for pool in 0..POOLS {
                let host = pool % 2 == 0;
                let (state, pool_members, request) = big_pool(pool, host);
                if !host {
                    records.extend(pool_members.members.iter().map(|m| LayoffRecord {
                        member_id: m.binding().member_id(),
                        hours_per_person: HPP,
                        cohorts: vec![1],
                    }));
                }
                states.push(state);
                members.push(pool_members);
                requests.push(request);
            }
            let case = Case {
                state: StaffingState::try_new(PERIOD, states).expect("a state"),
                members,
                requests,
                places: vec![StaffingPlace {
                    pools: (0..POOLS).map(big_pool_id).collect(),
                }],
                recipients: (0..HOUSEHOLDS).map(household).collect(),
                wages: BTreeMap::new(),
                limits: BTreeMap::new(),
                records,
                chances: ChancesByHousehold::new(),
            };
            let placed = run(&case).expect("the place staffs");
            let taken: u64 = placed.moves.iter().map(|m| m.persons).sum();
            assert_eq!(taken, u64::from(POOLS / 2) * 3, "every host takes three");
            assert_kept(&case, &placed);
        }
    }
}
