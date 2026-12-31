//! Buyers of a period service dealt to its providers in proportion to the persons at work there.
//!
//! The engine holds one provider a buyer and service, so the compiler decides who is given to whom. The
//! dealing reads no price and no want amount, and of a recipe only whether a trade buys the service at all.
use super::markets::{self, Preferences, ProviderLocations, Providers};
use super::routes::{self, Network};
use super::ways::Ways;
use super::{ActorContext, Builder, NationalOpeningError, Result};
use crate::national_economy::{GameCommodity, NationalGamePolicy};
use crate::national_transport::CargoClass;

use crate::economic_catalog::EconomicOpening;
use babylon_kernel::economic_identity::{EconomicFunction, TradeSet};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::{
    AccountId, CommodityKind, FinalDemandPrincipalId, GoodId, ReplenishmentPolicy, SiteId, UnitId,
};
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet};

/// A buyer's whole kind is `2^32` parts.
const WHOLE: u128 = 1 << 32;

/// One buyer of one product among buyers of its kind: where it is and how much it counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Custom {
    pub buyer: AccountId,
    pub location: EconomicLocation,
    pub weight: u64,
}

/// One seller of the product: where it is and its persons at work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stall {
    pub site: SiteId,
    pub location: EconomicLocation,
    pub employed: u64,
}

/// The provider each domestic buyer was dealt, by good, unit and buyer.
pub(super) type Dealt = BTreeMap<(GoodId, UnitId, AccountId), SiteId>;

/// The shares dealt so far to each stall, with the stalls they are dealt to.
struct Ledger<'a> {
    stalls: &'a [Stall],
    dealt: Vec<u128>,
}

impl<'a> Ledger<'a> {
    fn new(stalls: &'a [Stall]) -> Result<Self> {
        if stalls.iter().any(|stall| stall.employed == 0) {
            return Err(NationalOpeningError::Policy);
        }
        Ok(Self {
            stalls,
            dealt: vec![0; stalls.len()],
        })
    }

    /// Whether the stall `a` is better than `b` for a share: a smaller ratio after it, then a stall at the
    /// buyer's own location, then the lower site id.
    fn better(&self, share: u128, at: EconomicLocation, a: usize, b: usize) -> bool {
        let after = |i: usize| self.dealt[i] + share;
        let left = after(a) * u128::from(self.stalls[b].employed);
        let right = after(b) * u128::from(self.stalls[a].employed);
        let key = |i: usize| (self.stalls[i].location != at, self.stalls[i].site);
        left.cmp(&right).then_with(|| key(a).cmp(&key(b))) == Ordering::Less
    }

    fn smallest(
        &self,
        share: u128,
        at: EconomicLocation,
        mut candidates: impl Iterator<Item = usize>,
    ) -> Option<usize> {
        let mut best = candidates.next()?;
        for index in candidates {
            if self.better(share, at, index, best) {
                best = index;
            }
        }
        Some(best)
    }
}

/// A kind's buyers in order, largest weight first and then by account, each with its share of the kind's
/// whole weight in parts of `2^32`, rounded down.
fn ordered(kind: &[Custom]) -> Vec<(Custom, u128)> {
    let mut buyers = kind.to_vec();
    buyers.sort_unstable_by_key(|custom| (Reverse(custom.weight), custom.buyer));
    let whole: u128 = buyers.iter().map(|custom| u128::from(custom.weight)).sum();
    buyers
        .into_iter()
        .map(|custom| {
            let share = (u128::from(custom.weight) * WHOLE)
                .checked_div(whole)
                .unwrap_or(0);
            (custom, share)
        })
        .collect()
}

fn give(
    ledger: &mut Ledger<'_>,
    map: &mut BTreeMap<AccountId, SiteId>,
    custom: Custom,
    share: u128,
    index: usize,
) {
    ledger.dealt[index] += share;
    map.insert(custom.buyer, ledger.stalls[index].site);
}

/// Deals the buyer to the stall of smallest ratio after it, among all the stalls.
fn deal_over_all(
    ledger: &mut Ledger<'_>,
    map: &mut BTreeMap<AccountId, SiteId>,
    custom: Custom,
    share: u128,
) -> Result<()> {
    let index = ledger
        .smallest(share, custom.location, 0..ledger.stalls.len())
        .ok_or(NationalOpeningError::Policy)?;
    give(ledger, map, custom, share, index);
    Ok(())
}

/// Deals whole buyers to sellers so that each seller's custom is in proportion to its persons at work.
/// `kinds` are dealt one after another; inside a kind the buyers in order of weight, largest first, then by
/// account. A buyer counts as its share of its own kind's whole weight, in parts of 2^32 rounded down. Each
/// goes to the seller for which `(shares dealt to it so far, over every kind, + this share) / employed` is
/// smallest (compared by cross-multiplying in u128), among equals a seller at the buyer's own location
/// first, then the lower site id. A stall with nobody at work is `Policy`. With no stall the map is empty:
/// the caller decides.
pub(super) fn deal(kinds: &[Vec<Custom>], stalls: &[Stall]) -> Result<BTreeMap<AccountId, SiteId>> {
    let mut ledger = Ledger::new(stalls)?;
    let mut map = BTreeMap::new();
    if stalls.is_empty() {
        return Ok(map);
    }
    for kind in kinds {
        for (custom, share) in ordered(kind) {
            deal_over_all(&mut ledger, &mut map, custom, share)?;
        }
    }
    Ok(map)
}

/// The state a stall or a buyer is in: `None` outside the counties.
pub(super) fn state(location: EconomicLocation) -> Option<[u8; 2]> {
    match location {
        EconomicLocation::County(county) => Some(county.geoid().state_fips()),
        _ => None,
    }
}

/// D5: deals a country service over every domestic provider, at home first. Kinds one after another, shares
/// carried as in `deal`. For a kind, the national level is (the shares already dealt to every stall + the
/// shares of this kind) over every stall's persons at work. Inside the kind, the buyers in `deal`'s order: a
/// buyer goes to the stall of its own state for which `deal`'s ratio after it is smallest (ties as in `deal`)
/// when that stall's ratio BEFORE it is under the national level (`dealt x all employed < level shares x
/// employed`, in u128), the buyer carrying it past the level if it must (E1); else it waits. Only that one
/// stall is tested: the buyer waits even when another stall of its state is under the level. Then the
/// buyers of the kind that waited, in the same order, are dealt over every stall by `deal`'s rule, shares
/// carried. A buyer whose location is not a county has no own state and waits. The same refusals as `deal`.
pub(super) fn deal_at_home_first(
    kinds: &[Vec<Custom>],
    stalls: &[Stall],
) -> Result<BTreeMap<AccountId, SiteId>> {
    let mut ledger = Ledger::new(stalls)?;
    let mut map = BTreeMap::new();
    if stalls.is_empty() {
        return Ok(map);
    }
    let all_employed: u128 = stalls.iter().map(|stall| u128::from(stall.employed)).sum();
    let mut by_state = BTreeMap::<[u8; 2], Vec<usize>>::new();
    for (index, stall) in stalls.iter().enumerate() {
        if let Some(own) = state(stall.location) {
            by_state.entry(own).or_default().push(index);
        }
    }
    for kind in kinds {
        let buyers = ordered(kind);
        let kind_shares: u128 = buyers.iter().map(|(_, share)| share).sum();
        let level = ledger.dealt.iter().sum::<u128>() + kind_shares;
        let mut waiting = Vec::new();
        for (custom, share) in buyers {
            let home = state(custom.location).and_then(|own| by_state.get(&own));
            let chosen = home
                .and_then(|indices| {
                    ledger.smallest(share, custom.location, indices.iter().copied())
                })
                .filter(|&index| {
                    ledger.dealt[index] * all_employed < level * u128::from(stalls[index].employed)
                });
            match chosen {
                Some(index) => give(&mut ledger, &mut map, custom, share, index),
                None => waiting.push((custom, share)),
            }
        }
        for (custom, share) in waiting {
            deal_over_all(&mut ledger, &mut map, custom, share)?;
        }
    }
    Ok(map)
}

/// Deals a service of the country: the households by their persons, and the workplaces of every trade together by
/// the units each asks for, the biggest first. Each of the two is dealt by `deal_at_home_first` from nothing, so that
/// each is in proportion to the providers' persons at work. Dealt trade by trade, each trade's custom counted as much
/// as any other's, and a provider given all of a small trade's stood without orders
/// (D261231-orders-follow-what-a-workplace-asks).
fn deal_country(
    households: &[Custom],
    workplaces: Vec<Custom>,
    stalls: &[Stall],
) -> Result<BTreeMap<AccountId, SiteId>> {
    let mut map = deal_at_home_first(&[households.to_vec()], stalls)?;
    map.extend(deal_at_home_first(&[workplaces], stalls)?);
    Ok(map)
}

/// A buyer's share at one maker: `part` of `whole`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Share {
    pub maker: SiteId,
    pub part: u128,
    pub whole: u128,
}

fn as_signed(value: u128) -> Result<i128> {
    i128::try_from(value).map_err(|_| NationalOpeningError::Arithmetic)
}

/// A stall's room: `employed x whole weight - taken x all stalls' employed`, exact in `i128`, an overflow
/// is `Arithmetic`.
fn room_of(stall: &Stall, taken: i128, weight: i128, all: i128) -> Result<i128> {
    i128::from(stall.employed)
        .checked_mul(weight)
        .zip(taken.checked_mul(all))
        .and_then(|(have, used)| have.checked_sub(used))
        .ok_or(NationalOpeningError::Arithmetic)
}

/// The stall with the most room left, among those not yet used by this buyer: the lower site id on a tie.
fn most_room(
    stalls: &[Stall],
    taken: &[i128],
    used: &[bool],
    weight: i128,
    all: i128,
) -> Result<Option<(usize, i128)>> {
    let mut best: Option<(usize, i128)> = None;
    for index in (0..stalls.len()).filter(|&index| !used[index]) {
        let room = room_of(&stalls[index], taken[index], weight, all)?;
        let better = best.is_none_or(|(held, held_room)| {
            (room, Reverse(stalls[index].site)) > (held_room, Reverse(stalls[held].site))
        });
        if better {
            best = Some((index, room));
        }
    }
    Ok(best)
}

/// Deals buyers' weights over stalls by room alone. A stall's room is its persons at work over all stalls'
/// times the buyers' whole weight, kept exact as `employed x whole weight - taken x all stalls' employed`.
/// Buyers in order of weight, largest first, then by account; each takes from the stalls with the MOST room
/// left first (the lower site id on a tie), as much as each has left (rounded up to a whole unit), up to
/// `most` stalls; the last of them takes whatever is left, past its room if it must. A share's `part` is the
/// weight taken there and its `whole` the buyer's weight. A stall with nobody at work is `Policy`; no stall
/// gives an empty map.
pub(super) fn deal_by_most_room(
    custom: &[Custom],
    stalls: &[Stall],
    most: usize,
) -> Result<BTreeMap<AccountId, Vec<Share>>> {
    if stalls.iter().any(|stall| stall.employed == 0) {
        return Err(NationalOpeningError::Policy);
    }
    let mut map = BTreeMap::new();
    if stalls.is_empty() {
        return Ok(map);
    }
    let all: i128 = stalls.iter().map(|stall| i128::from(stall.employed)).sum();
    let weight = as_signed(custom.iter().map(|c| u128::from(c.weight)).sum())?;
    let mut taken = vec![0_i128; stalls.len()];
    let mut buyers = custom.to_vec();
    buyers.sort_unstable_by_key(|c| (Reverse(c.weight), c.buyer));
    for buyer in buyers.into_iter().filter(|c| c.weight > 0) {
        let whole = u128::from(buyer.weight);
        let mut remaining = i128::from(buyer.weight);
        let mut used = vec![false; stalls.len()];
        let mut shares = Vec::<Share>::new();
        while remaining > 0 {
            let Some((index, room)) = most_room(stalls, &taken, &used, weight, all)? else {
                return Err(NationalOpeningError::Policy);
            };
            let last = shares.len() + 1 >= most.max(1) || used.iter().filter(|u| !**u).count() == 1;
            let own = if room > 0 {
                (room + all - 1) / all
            } else {
                remaining
            };
            let part = if last { remaining } else { remaining.min(own) };
            used[index] = true;
            taken[index] += part;
            remaining -= part;
            shares.push(Share {
                maker: stalls[index].site,
                part: u128::try_from(part).map_err(|_| NationalOpeningError::Arithmetic)?,
                whole,
            });
        }
        map.insert(buyer.buyer, shares);
    }
    Ok(map)
}

/// Gives, among the locations offered, the nearest to a buyer's location: the network's own nearness.
type Nearest<'a> = dyn FnMut(EconomicLocation, &BTreeSet<EconomicLocation>) -> Result<Option<EconomicLocation>>
    + 'a;

/// One buyer's turn at the makers: what it still needs, and the makers it has used and the shares it holds.
struct Turn {
    remaining: i128,
    used: Vec<bool>,
    shares: Vec<Share>,
}

/// The makers a buyer may still take from, by location, each location's makers by site id: those not used by
/// this buyer and not the buyer itself.
fn open_locations(
    stalls: &[Stall],
    by_location: &BTreeMap<EconomicLocation, Vec<usize>>,
    turn: &Turn,
    buyer: AccountId,
) -> BTreeMap<EconomicLocation, Vec<usize>> {
    by_location
        .iter()
        .filter_map(|(location, indices)| {
            let open: Vec<usize> = indices
                .iter()
                .copied()
                .filter(|&index| !turn.used[index] && AccountId::Site(stalls[index].site) != buyer)
                .collect();
            (!open.is_empty()).then_some((*location, open))
        })
        .collect()
}

/// The maker a buyer takes from next: the nearest location that has room left, else the nearest location that
/// has any maker left; inside it the first maker by site id with room, else the first.
fn pick(
    open: &BTreeMap<EconomicLocation, Vec<usize>>,
    room: &dyn Fn(usize) -> Result<i128>,
    buyer_at: EconomicLocation,
    nearest: &mut Nearest<'_>,
) -> Result<Option<(usize, i128)>> {
    let mut with_room = BTreeSet::new();
    for (location, indices) in open {
        for &index in indices {
            if room(index)? > 0 {
                with_room.insert(*location);
                break;
            }
        }
    }
    let mut found = if with_room.is_empty() {
        None
    } else {
        nearest(buyer_at, &with_room)?
    };
    if found.is_none() {
        let every: BTreeSet<_> = open.keys().copied().collect();
        if !every.is_empty() {
            found = nearest(buyer_at, &every)?;
        }
    }
    let Some(location) = found else {
        return Ok(None);
    };
    let indices = open.get(&location).ok_or(NationalOpeningError::Route)?;
    for &index in indices {
        let left = room(index)?;
        if left > 0 {
            return Ok(Some((index, left)));
        }
    }
    let index = *indices.first().ok_or(NationalOpeningError::Route)?;
    Ok(Some((index, room(index)?)))
}

/// Which maker a buyer at its limit of makers takes the rest from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Last {
    /// The next as any other, past its room if it must.
    Next,
    /// The nearest with room for all of the rest, else the one with the most room left.
    WithRoom,
}

/// The maker with room for `units` at the nearest location that has one, the lowest site id inside it; where no
/// maker has, the maker with the most room left that `nearest` reaches (ties to the lower site id).
fn pick_with_room(
    open: &BTreeMap<EconomicLocation, Vec<usize>>,
    room: &dyn Fn(usize) -> Result<i128>,
    (buyer_at, units): (EconomicLocation, i128),
    nearest: &mut Nearest<'_>,
) -> Result<Option<(usize, i128)>> {
    let mut fitting = BTreeMap::<EconomicLocation, (usize, i128)>::new();
    let mut by_room = Vec::new();
    for (location, indices) in open {
        for &index in indices {
            let left = room(index)?;
            if left >= units {
                fitting.entry(*location).or_insert((index, left));
            }
            by_room.push((Reverse(left), by_room.len(), *location, index));
        }
    }
    if !fitting.is_empty() {
        let offered: BTreeSet<_> = fitting.keys().copied().collect();
        if let Some(found) = nearest(buyer_at, &offered)? {
            return Ok(fitting.get(&found).copied());
        }
    }
    by_room.sort_unstable();
    for (Reverse(left), _, location, index) in by_room {
        if nearest(buyer_at, &BTreeSet::from([location]))?.is_some() {
            return Ok(Some((index, left)));
        }
    }
    Ok(None)
}

/// Deals buyers' weights over makers by nearness and room. A maker's room is its persons at work over all
/// makers' times the buyers' whole weight, kept exact as `employed x whole weight` against `weight x all
/// makers' employed`. Buyers in order of weight, largest first, then by account; each takes room from the
/// makers of the nearest location (`nearest` gives it, among the locations offered) that has room left, inside
/// a location the makers by site id, then the next nearest, up to `most` makers; the last, chosen as `last` says,
/// takes whatever is left, past its room if it must. A buyer is never dealt itself. A buyer that `nearest` gives no location
/// gets no entry. A maker with nobody at work is `Policy`; no maker gives an empty map.
pub(super) fn deal_by_room(
    custom: &[Custom],
    stalls: &[Stall],
    (most, last_maker): (usize, Last),
    nearest: &mut Nearest<'_>,
) -> Result<BTreeMap<AccountId, Vec<Share>>> {
    if stalls.iter().any(|stall| stall.employed == 0) {
        return Err(NationalOpeningError::Policy);
    }
    let mut map = BTreeMap::new();
    if stalls.is_empty() {
        return Ok(map);
    }
    let mut by_location = BTreeMap::<EconomicLocation, Vec<usize>>::new();
    for (index, stall) in stalls.iter().enumerate() {
        by_location.entry(stall.location).or_default().push(index);
    }
    for indices in by_location.values_mut() {
        indices.sort_unstable_by_key(|&index| stalls[index].site);
    }
    let all: i128 = stalls.iter().map(|stall| i128::from(stall.employed)).sum();
    let weight = as_signed(custom.iter().map(|c| u128::from(c.weight)).sum())?;
    let mut taken = vec![0_i128; stalls.len()];
    let mut buyers = custom.to_vec();
    buyers.sort_unstable_by_key(|c| (Reverse(c.weight), c.buyer));
    for buyer in buyers.into_iter().filter(|c| c.weight > 0) {
        let mut turn = Turn {
            remaining: i128::from(buyer.weight),
            used: vec![false; stalls.len()],
            shares: Vec::new(),
        };
        while turn.remaining > 0 && turn.shares.len() < most.max(1) {
            let open = open_locations(stalls, &by_location, &turn, buyer.buyer);
            let room = |index: usize| room_of(&stalls[index], taken[index], weight, all);
            let last = turn.shares.len() + 1 >= most.max(1);
            let found = if last && last_maker == Last::WithRoom {
                let rest = turn
                    .remaining
                    .checked_mul(all)
                    .ok_or(NationalOpeningError::Arithmetic)?;
                pick_with_room(&open, &room, (buyer.location, rest), nearest)?
            } else {
                pick(&open, &room, buyer.location, nearest)?
            };
            let Some((index, left)) = found else {
                break;
            };
            let part = if last || left <= 0 {
                turn.remaining
            } else {
                turn.remaining.min((left + all - 1) / all)
            };
            turn.used[index] = true;
            taken[index] += part;
            turn.remaining -= part;
            turn.shares.push(Share {
                maker: stalls[index].site,
                part: u128::try_from(part).map_err(|_| NationalOpeningError::Arithmetic)?,
                whole: u128::from(buyer.weight),
            });
        }
        if turn.remaining > 0 {
            if let Some(share) = turn.shares.last_mut() {
                let more =
                    u128::try_from(turn.remaining).map_err(|_| NationalOpeningError::Arithmetic)?;
                share.part += more;
                if let Some(index) = stalls.iter().position(|stall| stall.site == share.maker) {
                    taken[index] += turn.remaining;
                }
            }
        }
        if !turn.shares.is_empty() {
            map.insert(buyer.buyer, turn.shares);
        }
    }
    Ok(map)
}

/// Whether `routes::add_stage` would build a route from `from` to `to` for this cargo: a path exists, and its
/// links have a travel time above 0 and a pool. The same test `add_stage` makes; a location is its own route.
pub(super) fn routable(
    builder: &Builder<'_>,
    network: &mut Network<'_>,
    from: EconomicLocation,
    to: EconomicLocation,
    cargo: CargoClass,
) -> Result<bool> {
    routes::buildable(builder, network, from, to, cargo)
}

/// A cap dealt over shares by largest remainder (equal remainders to the lower site id), so that the parts
/// sum to `cap`; a part that comes to 0 gives no row. The rows come in the order of the shares.
pub(super) fn caps(cap: u64, shares: &[Share]) -> Result<Vec<(SiteId, u64)>> {
    let total: u128 = shares.iter().map(|share| share.part).sum();
    if total == 0 {
        return Ok(Vec::new());
    }
    let mut rows: Vec<(SiteId, u128, u128)> = shares
        .iter()
        .map(|share| {
            let scaled = u128::from(cap) * share.part;
            (share.maker, scaled / total, scaled % total)
        })
        .collect();
    let given: u128 = rows.iter().map(|row| row.1).sum();
    let mut left = u128::from(cap) - given;
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_unstable_by_key(|&index| (Reverse(rows[index].2), rows[index].0));
    for index in order {
        if left == 0 {
            break;
        }
        rows[index].1 += 1;
        left -= 1;
    }
    rows.into_iter()
        .filter(|row| row.1 > 0)
        .map(|(maker, part, _)| {
            Ok((
                maker,
                u64::try_from(part).map_err(|_| NationalOpeningError::Arithmetic)?,
            ))
        })
        .collect()
}

/// The foreign regions holding a provider of a product with persons at work, in location order: the list
/// `ProviderLocations::secondary_candidates` rotates for a county buyer (dependencies are not in it).
///
/// # Errors
/// The region, for a foreign region whose every site making the product has nobody at work: a stop, named.
pub fn crossing_regions(
    opening: &EconomicOpening,
    good: GoodId,
    unit: UnitId,
) -> std::result::Result<Vec<EconomicLocation>, EconomicLocation> {
    let recipes: BTreeSet<_> = opening
        .recipes
        .iter()
        .filter(|recipe| (recipe.output.good_id, recipe.output.unit_id) == (good, unit))
        .map(|recipe| recipe.id)
        .collect();
    let mut work = BTreeMap::<SiteId, u64>::new();
    for pool in &opening.staffing {
        *work.entry(pool.pool.site_id()).or_default() += pool
            .members
            .iter()
            .map(|member| member.employed)
            .sum::<u64>();
    }
    let mut regions = BTreeMap::<EconomicLocation, u64>::new();
    for site in &opening.sites {
        let makes = site
            .processes
            .iter()
            .any(|process| recipes.contains(&process.recipe));
        if makes && matches!(site.location, EconomicLocation::Foreign(_)) {
            *regions.entry(site.location).or_default() +=
                work.get(&site.site_id).copied().unwrap_or(0);
        }
    }
    if let Some((&region, _)) = regions.iter().find(|(_, persons)| **persons == 0) {
        return Err(region);
    }
    Ok(regions.into_keys().collect())
}

/// A domestic buyer's region abroad: `regions[u32::from_be_bytes(first four bytes of the site id) %
/// regions.len()]`, the first location of `secondary_candidates`' rotation; `None` with no region. Reads no
/// number.
#[must_use]
pub fn crossing_region(regions: &[EconomicLocation], buyer: SiteId) -> Option<EconomicLocation> {
    let bytes = buyer.as_bytes();
    let turn =
        usize::try_from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])).ok()?;
    regions.get(turn.checked_rem(regions.len())?).copied()
}

/// The provider abroad of a domestic buying site of a crossing service: at `crossing_region`'s region, its
/// largest provider (the location's first site, `ProviderLocations::new`'s order). Reads no number of the
/// scenario. A buyer that is not in a county has none.
#[allow(
    clippy::unnecessary_wraps,
    reason = "the plan fixes this signature, as every function of the dealing returns `Result`"
)]
pub(super) fn provider_abroad(
    providers: &ProviderLocations,
    buyer: SiteId,
    location: EconomicLocation,
) -> Result<Option<SiteId>> {
    if state(location).is_none() {
        return Ok(None);
    }
    Ok(crossing_region(providers.regions(), buyer)
        .and_then(|region| providers.at(region).first().copied()))
}

/// The buyers that one set of providers serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    /// A service of the place: the providers at one location.
    Place(EconomicLocation),
    /// Any other service: the providers of one state.
    State([u8; 2]),
    /// A service of the country: every domestic provider.
    Country,
}

/// The group a domestic buyer at `location` belongs to for the service `key`; `None` for a buyer that is not
/// in a county, or a service of the place that nobody in its state makes.
fn group(
    policy: &NationalGamePolicy,
    providers: &ProviderLocations,
    network: &mut Network<'_>,
    key: &str,
    location: EconomicLocation,
) -> Result<Option<Group>> {
    let Some(own) = state(location) else {
        return Ok(None);
    };
    if policy.country_services.iter().any(|k| k == key) {
        return Ok(Some(Group::Country));
    }
    if !policy.place_services.iter().any(|k| k == key) {
        return Ok(Some(Group::State(own)));
    }
    if !providers.at(location).is_empty() {
        return Ok(Some(Group::Place(location)));
    }
    let candidates = providers
        .locations()
        .map(|(candidate, _)| candidate)
        .filter(|&candidate| state(candidate) == Some(own));
    Ok(network
        .nearest(location, CargoClass::General, candidates)?
        .map(Group::Place))
}

/// The providers of a group.
fn members(providers: &ProviderLocations, group: Group) -> Vec<SiteId> {
    match group {
        Group::Place(at) => providers.at(at).to_vec(),
        Group::State(own) => providers
            .locations()
            .filter(|&(location, _)| state(location) == Some(own))
            .flat_map(|(_, sites)| sites.iter().copied())
            .collect(),
        Group::Country => providers
            .locations()
            .filter(|&(location, _)| state(location).is_some())
            .flat_map(|(_, sites)| sites.iter().copied())
            .collect(),
    }
}

/// The providers a domestic buyer at `location` may be dealt for the service `key`: those at its own
/// location for a service of the place (`policy.place_services`); every domestic provider for a service of
/// the country (`policy.country_services`); those of its own state for any other. Where its own location has
/// none, a service of the place takes those of the nearest location of its state that has one, which is the
/// location `service_provider` reads today.
pub(super) fn reach(
    policy: &NationalGamePolicy,
    providers: &ProviderLocations,
    network: &mut Network<'_>,
    key: &str,
    location: EconomicLocation,
) -> Result<Vec<SiteId>> {
    Ok(group(policy, providers, network, key, location)?
        .map(|group| members(providers, group))
        .unwrap_or_default())
}

/// Whether a buyer at `location` is dealt its providers under the policy: the twelve trades, domestic buyers.
pub(super) fn applies(policy: &NationalGamePolicy, location: EconomicLocation) -> bool {
    policy.trades == TradeSet::Twelve && state(location).is_some()
}

/// The buyers of each service, by kind: the households first, then the buying sites of each trade.
#[derive(Default)]
struct Buyers {
    households: BTreeMap<String, Vec<Custom>>,
    sites: BTreeMap<String, BTreeMap<EconomicFunction, Vec<Custom>>>,
}

/// Who buys which period service: a household account that is not carved from another buys each service its
/// needs or wants name, a site buys each service its trade's recipe names. A site counts as its persons at work,
/// and for a service of the country as the units it asks for in period 1, whatever its trade.
fn buyers(
    builder: &Builder<'_>,
    services: &BTreeSet<String>,
    carved: &BTreeSet<FinalDemandPrincipalId>,
) -> Result<Buyers> {
    let mut found = Buyers::default();
    for household in &builder.opening.households {
        if carved.contains(&household.principal_id) || state(household.location).is_none() {
            continue;
        }
        for row in markets::purchases(builder, household)? {
            if services.contains(&row.key) {
                found.households.entry(row.key).or_default().push(Custom {
                    buyer: AccountId::Household(household.principal_id),
                    location: household.location,
                    weight: household.persons,
                });
            }
        }
    }
    for actor in builder.actors.values() {
        if actor.process_id.is_none() || state(actor.location).is_none() {
            continue;
        }
        let recipe = builder
            .policy
            .recipes
            .get(&actor.function)
            .ok_or(NationalOpeningError::Policy)?;
        for key in recipe.inputs.keys().filter(|key| services.contains(*key)) {
            let weight = if builder.policy.country_services.contains(key) {
                super::quantity(actor.planned_batches, recipe.inputs[key])?
            } else {
                actor.force
            };
            found
                .sites
                .entry(key.clone())
                .or_default()
                .entry(actor.function)
                .or_default()
                .push(Custom {
                    buyer: AccountId::Site(actor.site_id),
                    location: actor.location,
                    weight,
                });
        }
    }
    Ok(found)
}

/// A group's representative buyer location and its kinds in order.
type Grouped = (EconomicLocation, Vec<Vec<Custom>>);

/// Splits the kinds of one service by group, each group holding its kinds in order.
fn grouped(
    builder: &Builder<'_>,
    locations: &ProviderLocations,
    network: &mut Network<'_>,
    key: &str,
    kinds: Vec<Vec<Custom>>,
) -> Result<BTreeMap<Group, Grouped>> {
    let mut cache = BTreeMap::<EconomicLocation, Option<Group>>::new();
    let mut groups = BTreeMap::<Group, Grouped>::new();
    for kind in kinds {
        let mut split = BTreeMap::<Group, (EconomicLocation, Vec<Custom>)>::new();
        for custom in kind {
            let found = if let Some(found) = cache.get(&custom.location) {
                *found
            } else {
                let found = group(builder.policy, locations, network, key, custom.location)?;
                cache.insert(custom.location, found);
                found
            };
            if let Some(found) = found {
                split
                    .entry(found)
                    .or_insert_with(|| (custom.location, Vec::new()))
                    .1
                    .push(custom);
            }
        }
        for (found, (representative, customs)) in split {
            groups
                .entry(found)
                .or_insert_with(|| (representative, Vec::new()))
                .1
                .push(customs);
        }
    }
    Ok(groups)
}

/// The stalls of a group's providers.
fn stalls(builder: &Builder<'_>, sites: &[SiteId]) -> Result<Vec<Stall>> {
    sites
        .iter()
        .map(|site| {
            let actor = builder
                .actors
                .get(site)
                .ok_or(NationalOpeningError::Identity)?;
            Ok(Stall {
                site: *site,
                location: actor.location,
                employed: actor.employed,
            })
        })
        .collect()
}

/// The accounts carved from another, by parent: the aid donors and recipients and the support claimant.
pub(super) fn carved_parents(
    builder: &Builder<'_>,
) -> BTreeMap<FinalDemandPrincipalId, Vec<FinalDemandPrincipalId>> {
    let mut parents = BTreeMap::<FinalDemandPrincipalId, Vec<FinalDemandPrincipalId>>::new();
    for child in &builder.aid.children {
        parents
            .entry(child.parent)
            .or_default()
            .push(child.principal);
    }
    if let Some(claimant) = &builder.support_claimant {
        parents
            .entry(claimant.parent)
            .or_default()
            .push(claimant.principal);
    }
    parents
}

/// Deals every domestic household account its shop: the accounts of one location over the location's shops (every
/// site with a merchant role and persons at work, of either part), as one kind, an account's weight its persons
/// and a shop's its persons at work. An account carved from another takes its parent's shop. A location with no
/// shop, and a foreign or dependency account, are left out.
pub(super) fn deal_shops(
    builder: &Builder<'_>,
) -> Result<BTreeMap<FinalDemandPrincipalId, SiteId>> {
    let mut map = BTreeMap::new();
    if builder.policy.trades != TradeSet::Twelve {
        return Ok(map);
    }
    let parents = carved_parents(builder);
    let carved: BTreeSet<_> = parents.values().flatten().copied().collect();
    let mut shops = BTreeMap::<EconomicLocation, Vec<Stall>>::new();
    for actor in builder.actors.values().filter(|actor| {
        actor.employed > 0
            && actor.function == EconomicFunction::DistributionTransport
            && state(actor.location).is_some()
    }) {
        shops.entry(actor.location).or_default().push(Stall {
            site: actor.site_id,
            location: actor.location,
            employed: actor.employed,
        });
    }
    let mut accounts = BTreeMap::<EconomicLocation, Vec<Custom>>::new();
    for household in &builder.opening.households {
        if carved.contains(&household.principal_id) || !shops.contains_key(&household.location) {
            continue;
        }
        accounts
            .entry(household.location)
            .or_default()
            .push(Custom {
                buyer: AccountId::Household(household.principal_id),
                location: household.location,
                weight: household.persons,
            });
    }
    for (location, kind) in accounts {
        for (buyer, site) in deal(&[kind], &shops[&location])? {
            if let AccountId::Household(principal) = buyer {
                map.insert(principal, site);
                for child in parents.get(&principal).into_iter().flatten() {
                    map.insert(*child, site);
                }
            }
        }
    }
    Ok(map)
}

/// Deals every domestic buyer of every period service its provider, under the twelve trades. An account carved
/// from another (an aid donor or recipient, the support claimant) is not dealt: it takes its parent's provider.
/// Under any other trades the map is empty and `service_provider` decides, as before.
pub(super) fn deal_services(
    builder: &Builder<'_>,
    providers: &Providers,
    network: &mut Network<'_>,
) -> Result<Dealt> {
    let mut dealt = Dealt::new();
    if builder.policy.trades != TradeSet::Twelve {
        return Ok(dealt);
    }
    let parents = carved_parents(builder);
    let carved: BTreeSet<_> = parents.values().flatten().copied().collect();
    let services: BTreeMap<String, (GoodId, UnitId)> = builder
        .policy
        .commodities
        .iter()
        .filter(|(_, good)| matches!(good.kind, CommodityKind::PeriodService { .. }))
        .filter(|(_, good)| providers.contains_key(&(good.good_id, good.unit_id)))
        .map(|(key, good)| (key.clone(), (good.good_id, good.unit_id)))
        .collect();
    let names: BTreeSet<String> = services.keys().cloned().collect();
    let mut found = buyers(builder, &names, &carved)?;
    for (key, (good, unit)) in &services {
        let locations = &providers[&(*good, *unit)];
        let households = found.households.remove(key).unwrap_or_default();
        let sites = found.sites.remove(key).unwrap_or_default().into_values();
        if builder.policy.country_services.contains(key) {
            let stalls = stalls(builder, &members(locations, Group::Country))?;
            for (buyer, site) in deal_country(&households, sites.flatten().collect(), &stalls)? {
                dealt.insert((*good, *unit, buyer), site);
            }
            continue;
        }
        let mut kinds = vec![households];
        kinds.extend(sites);
        kinds.retain(|kind| !kind.is_empty());
        for (_, (representative, group_kinds)) in grouped(builder, locations, network, key, kinds)?
        {
            let sites = reach(builder.policy, locations, network, key, representative)?;
            let stalls = stalls(builder, &sites)?;
            dealt.extend(
                deal(&group_kinds, &stalls)?
                    .into_iter()
                    .map(|(buyer, site)| ((*good, *unit, buyer), site)),
            );
        }
    }
    let given: Vec<_> = dealt
        .iter()
        .filter_map(|(&(good, unit, buyer), &site)| match buyer {
            AccountId::Household(parent) => parents
                .get(&parent)
                .map(|children| (good, unit, children, site)),
            _ => None,
        })
        .collect();
    for (good, unit, children, site) in given {
        for child in children {
            dealt.insert((good, unit, AccountId::Household(*child)), site);
        }
    }
    Ok(dealt)
}

/// One buyer's need of a stored good, kept until every need of the good is known and the good's makers are
/// dealt together (schema 8).
#[derive(Debug, Clone)]
pub(super) struct Need {
    pub buyer: SiteId,
    pub key: String,
    pub required: u64,
    /// What it asks for in period 1, of `required`: what the dealing weighs it by.
    pub on_day_one: u64,
    /// What the buyer holds and has on its way, in basis points of a period's use.
    pub target_bps: u64,
}

/// The domestic makers of a good as stalls: every county site with persons at work.
pub(super) fn domestic_makers(
    builder: &Builder<'_>,
    locations: &ProviderLocations,
) -> Result<Vec<Stall>> {
    let sites: Vec<SiteId> = locations
        .locations()
        .filter(|&(location, _)| state(location).is_some())
        .flat_map(|(_, sites)| sites.iter().copied())
        .collect();
    stalls(builder, &sites)
}

/// `deal_by_room`, with nearness the network's own among the locations from which a route can be built to the
/// buyer (decision 5): the nearest offered location, and where its route cannot be built the next.
pub(super) fn deal_makers(
    builder: &Builder<'_>,
    network: &mut Network<'_>,
    cargo: CargoClass,
    custom: &[Custom],
    stalls: &[Stall],
    most: (usize, Last),
) -> Result<BTreeMap<AccountId, Vec<Share>>> {
    let mut memo = BTreeMap::<(EconomicLocation, EconomicLocation), bool>::new();
    let mut nearest = |at: EconomicLocation, offered: &BTreeSet<EconomicLocation>| {
        let mut left = offered.clone();
        loop {
            let Some(found) = network.nearest(at, cargo, left.iter().copied())? else {
                return Ok(None);
            };
            let ok = if let Some(known) = memo.get(&(found, at)) {
                *known
            } else {
                let known = routable(builder, network, found, at, cargo)?;
                memo.insert((found, at), known);
                known
            };
            if ok {
                return Ok(Some(found));
            }
            left.remove(&found);
        }
    };
    deal_by_room(custom, stalls, most, &mut nearest)
}

/// The most makers a buyer at home is dealt. A buyer abroad (a whole region's trade) has no limit of makers: it
/// takes room from the nearest maker, then the next, until its cap is dealt.
const MOST_AT_HOME: usize = 3;

/// The makers that are stalls of the dealing of the buyers abroad: those from whose location a route can be
/// built to at least one buyer abroad. A maker that reaches none holds room nobody could take.
fn reachable_makers(
    builder: &Builder<'_>,
    network: &mut Network<'_>,
    cargo: CargoClass,
    makers: &[Stall],
    buyers: &[Custom],
) -> Result<Vec<Stall>> {
    let targets: BTreeSet<EconomicLocation> = buyers.iter().map(|c| c.location).collect();
    let mut memo = BTreeMap::<EconomicLocation, bool>::new();
    let mut stalls = Vec::new();
    for maker in makers {
        let reaches = if let Some(known) = memo.get(&maker.location) {
            *known
        } else {
            let mut found = false;
            for &to in &targets {
                if routable(builder, network, maker.location, to, cargo)? {
                    found = true;
                    break;
                }
            }
            memo.insert(maker.location, found);
            found
        };
        if reaches {
            stalls.push(*maker);
        }
    }
    Ok(stalls)
}

/// A buyer's total weight over all its needs, by buyer.
pub(super) fn customs(
    builder: &Builder<'_>,
    weights: impl Iterator<Item = (SiteId, u64)>,
) -> Result<Vec<Custom>> {
    let mut totals = BTreeMap::<SiteId, u64>::new();
    for (buyer, weight) in weights {
        let total = totals.entry(buyer).or_default();
        *total = total
            .checked_add(weight)
            .ok_or(NationalOpeningError::Arithmetic)?;
    }
    totals
        .into_iter()
        .map(|(buyer, weight)| {
            Ok(Custom {
                buyer: AccountId::Site(buyer),
                location: builder
                    .actors
                    .get(&buyer)
                    .ok_or(NationalOpeningError::Identity)?
                    .location,
                weight,
            })
        })
        .collect()
}

/// Deals the needs' buyers their makers by what each asks for on day one: `rows` holds each need's buyer, the cap of
/// its rows and what of that it asks for in period 1. A buyer that asks for nothing on day one is dealt by its cap,
/// apart, so that it takes no room from the others.
fn deal_day_one(
    builder: &Builder<'_>,
    network: &mut Network<'_>,
    cargo: CargoClass,
    rows: &[(SiteId, u64, u64)],
    (makers, most): (&[Stall], usize),
) -> Result<BTreeMap<AccountId, Vec<Share>>> {
    let asking = customs(builder, rows.iter().map(|row| (row.0, row.2)))?;
    let silent: BTreeSet<AccountId> = asking
        .iter()
        .filter(|custom| custom.weight == 0)
        .map(|custom| custom.buyer)
        .collect();
    let mut by_cap = customs(builder, rows.iter().map(|row| (row.0, row.1)))?;
    by_cap.retain(|custom| silent.contains(&custom.buyer));
    let limit = (most, Last::WithRoom);
    let mut dealt = deal_makers(builder, network, cargo, &asking, makers, limit)?;
    dealt.extend(deal_makers(
        builder, network, cargo, &by_cap, makers, limit,
    )?);
    Ok(dealt)
}

/// The part of a need's day one that falls on `cap` of its `required`, rounded down.
fn day_one_of(need: &Need, cap: u64) -> Result<u64> {
    let part = (u128::from(need.on_day_one) * u128::from(cap))
        .checked_div(u128::from(need.required))
        .unwrap_or(0);
    u64::try_from(part).map_err(|_| NationalOpeningError::Arithmetic)
}

/// The restocking rows of one need over the makers its buyer was dealt: `cap` over the shares.
fn restock_rows(
    builder: &mut Builder<'_>,
    need: &Need,
    good: &GameCommodity,
    cap: u64,
    shares: Option<&Vec<Share>>,
) -> Result<()> {
    let Some(shares) = shares else {
        return Ok(());
    };
    let target = super::stock_for(need.required, need.target_bps)?;
    let floor = markets::payroll(builder, need.buyer)?;
    for (maker, part) in caps(cap, shares)? {
        builder.add_procurement(ReplenishmentPolicy {
            buyer_site_id: need.buyer,
            supplier_site_id: maker,
            good_id: good.good_id,
            unit_id: good.unit_id,
            target_stock: target,
            maximum_purchase: part,
            cash_floor: floor,
        })?;
    }
    Ok(())
}

/// What a need asks from home and from abroad.
struct Split {
    need: Need,
    /// A buyer at home: the units from its makers at home; a buyer abroad: the units from its own region.
    home: u64,
    /// A buyer at home: the units from abroad (written at once); a buyer abroad: the units from the country.
    country: u64,
    /// A buyer abroad: its own region's maker.
    own: Option<SiteId>,
}

/// The sellers abroad of a home buyer's need, each with the units it is asked for. A good whose real sellers are
/// named (`[markets.import_origins]`) comes from each of those regions at its part, the units a division leaves over
/// going to the largest remainders; any other from the one region the buyer's rotation gives. A region with no maker
/// or no route to the buyer sells nothing, and the buyer takes its part from home.
fn sellers_abroad(
    builder: &Builder<'_>,
    providers: &ProviderLocations,
    network: &mut Network<'_>,
    (need, location, cargo): (&Need, EconomicLocation, CargoClass),
) -> Result<Vec<(SiteId, u64)>> {
    let share = markets::foreign_share_bps(builder.policy, location, &need.key)?;
    let abroad = u64::try_from(u128::from(need.required) * u128::from(share) / 10_000)
        .map_err(|_| NationalOpeningError::Arithmetic)?;
    let Some(origins) = builder.policy.import_origins(&need.key) else {
        let supplier = markets::secondary_supplier(builder, providers, network, need.buyer, cargo)?;
        return Ok(supplier
            .into_iter()
            .map(|site| (site, abroad))
            .filter(|(_, units)| *units > 0)
            .collect());
    };
    let mut sellers = Vec::new();
    for (region, units) in parts_of(abroad, origins)? {
        let at = EconomicLocation::Foreign(region);
        let Some(&maker) = providers.at(at).first() else {
            continue;
        };
        if units > 0 && routable(builder, network, at, location, cargo)? {
            sellers.push((maker, units));
        }
    }
    Ok(sellers)
}

/// `units` over the regions of a good by their parts in ten thousand: the floors, then one more each to the largest
/// remainders, the first region in order on a tie.
fn parts_of(
    units: u64,
    origins: &BTreeMap<ForeignCounterpart, u16>,
) -> Result<Vec<(ForeignCounterpart, u64)>> {
    let mut parts = Vec::with_capacity(origins.len());
    let mut remainders = Vec::with_capacity(origins.len());
    let mut left = units;
    for (at, (region, bps)) in origins.iter().enumerate() {
        let product = u128::from(units) * u128::from(*bps);
        let whole =
            u64::try_from(product / 10_000).map_err(|_| NationalOpeningError::Arithmetic)?;
        left = left
            .checked_sub(whole)
            .ok_or(NationalOpeningError::Arithmetic)?;
        parts.push((*region, whole));
        remainders.push((Reverse(product % 10_000), at));
    }
    remainders.sort_unstable();
    for (_, at) in remainders {
        if left == 0 {
            break;
        }
        parts[at].1 += 1;
        left -= 1;
    }
    Ok(parts)
}

/// Splits a need as `markets::procure` does: a home buyer takes its import share from `sellers_abroad` and the
/// rest from home; a buyer abroad takes its export share from the country and the rest from its own region.
fn split(
    builder: &mut Builder<'_>,
    providers: &ProviderLocations,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
    good: &GameCommodity,
    need: Need,
) -> Result<Split> {
    let location = builder
        .actors
        .get(&need.buyer)
        .ok_or(NationalOpeningError::Identity)?
        .location;
    let cargo = good.cargo.ok_or(NationalOpeningError::Policy)?;
    if state(location).is_some() {
        let sellers = sellers_abroad(builder, providers, network, (&need, location, cargo))?;
        let mut abroad = 0;
        for (supplier, units) in sellers {
            builder.add_procurement(ReplenishmentPolicy {
                buyer_site_id: need.buyer,
                supplier_site_id: supplier,
                good_id: good.good_id,
                unit_id: good.unit_id,
                target_stock: super::stock_for(need.required, need.target_bps)?,
                maximum_purchase: units,
                cash_floor: markets::payroll(builder, need.buyer)?,
            })?;
            abroad += units;
        }
        return Ok(Split {
            home: need.required - abroad,
            country: abroad,
            own: None,
            need,
        });
    }
    let own =
        markets::primary_supplier(providers, network, preferences, location, need.buyer, good)?;
    let share = markets::foreign_share_bps(builder.policy, location, &need.key)?;
    let country = u64::try_from(u128::from(need.required) * u128::from(share) / 10_000)
        .map_err(|_| NationalOpeningError::Arithmetic)?;
    Ok(Split {
        home: need.required,
        country,
        own,
        need,
    })
}

/// Deals the stored goods that the compiler has gathered the needs of (`markets::procure` under the twelve
/// trades): one dealing for each good, the home buyers of it together and the buyers abroad together, each
/// against the makers' people afresh. A buyer's weight is what it asks for on day one of its home cap, or of its cap
/// from the country, summed over everything it buys the good for; the cap is the most it may ever buy, and the
/// biggest of those are not the ones that ask (D261231-orders-follow-what-a-workplace-asks). The rows are each need's cap dealt over the buyer's
/// shares by `caps`; each keeps its need's target stock and the buyer's cash floor.
pub(super) fn deal_goods(
    builder: &mut Builder<'_>,
    providers: &Providers,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
) -> Result<()> {
    let mut by_key = BTreeMap::<String, Vec<Need>>::new();
    for need in std::mem::take(&mut preferences.needs) {
        by_key.entry(need.key.clone()).or_default().push(need);
    }
    for (key, needs) in by_key {
        let good = builder.commodity(&key)?.clone();
        let cargo = good.cargo.ok_or(NationalOpeningError::Policy)?;
        let Some(locations) = providers.get(&(good.good_id, good.unit_id)) else {
            continue;
        };
        let mut home = Vec::new();
        let mut abroad = Vec::new();
        for need in needs {
            let split = split(builder, locations, network, preferences, &good, need)?;
            if state(builder.actors[&split.need.buyer].location).is_none() {
                abroad.push(split);
            } else {
                home.push(split);
            }
        }
        let makers = domestic_makers(builder, locations)?;
        let at_home = home
            .iter()
            .map(|row| Ok((row.need.buyer, row.home, day_one_of(&row.need, row.home)?)))
            .collect::<Result<Vec<_>>>()?;
        let dealt = deal_day_one(builder, network, cargo, &at_home, (&makers, MOST_AT_HOME))?;
        for row in &home {
            restock_rows(
                builder,
                &row.need,
                &good,
                row.home,
                dealt.get(&AccountId::Site(row.need.buyer)),
            )?;
        }
        ways_at_home(builder, (network, cargo), (&good, locations), &home, &dealt)?;
        let beyond = customs(
            builder,
            abroad.iter().map(|row| (row.need.buyer, row.country)),
        )?;
        let reached = reachable_makers(builder, network, cargo, &makers, &beyond)?;
        let beyond = abroad
            .iter()
            .map(|row| {
                let on_day_one = day_one_of(&row.need, row.country)?;
                Ok((row.need.buyer, row.country, on_day_one))
            })
            .collect::<Result<Vec<_>>>()?;
        let dealt = deal_day_one(builder, network, cargo, &beyond, (&reached, reached.len()))?;
        let partners = partners(builder, locations, &makers)?;
        for row in &abroad {
            let shares = dealt.get(&AccountId::Site(row.need.buyer));
            restock_rows(builder, &row.need, &good, row.country, shares)?;
            let own_cap = if shares.is_some() {
                row.home - row.country.min(row.home)
            } else {
                row.home
            };
            if let Some(supplier) = row.own.filter(|_| own_cap > 0) {
                let beside = partner_rows(
                    builder,
                    (network, cargo),
                    (&row.need, &good),
                    &partners,
                    own_cap,
                )?;
                builder.add_procurement(ReplenishmentPolicy {
                    buyer_site_id: row.need.buyer,
                    supplier_site_id: supplier,
                    good_id: good.good_id,
                    unit_id: good.unit_id,
                    target_stock: super::stock_for(row.need.required, row.need.target_bps)?,
                    maximum_purchase: own_cap - beside,
                    cash_floor: markets::payroll(builder, row.need.buyer)?,
                })?;
            }
        }
    }
    Ok(())
}

/// A supply way from each buyer at home to its nearest makers of the good at home, beside the makers it was dealt
/// (ADR392 B13). A way carries nothing by itself: restocking asks its maker only for what nearer ones did not send.
/// None without the adjusted economy.
fn ways_at_home(
    builder: &mut Builder<'_>,
    (network, cargo): (&mut Network<'_>, CargoClass),
    (good, locations): (&GameCommodity, &ProviderLocations),
    rows: &[Split],
    dealt: &BTreeMap<AccountId, Vec<Share>>,
) -> Result<()> {
    let Some(mut ways) = Ways::of_goods(builder) else {
        return Ok(());
    };
    let buyers: BTreeSet<SiteId> = rows
        .iter()
        .filter(|row| row.home > 0)
        .map(|row| row.need.buyer)
        .collect();
    for buyer in buyers {
        let own: Vec<SiteId> = dealt
            .get(&AccountId::Site(buyer))
            .into_iter()
            .flatten()
            .map(|share| share.maker)
            .collect();
        let actor = &builder.actors[&buyer];
        let to = actor.location;
        for maker in ways.beside(builder, network, (locations, cargo), actor, &own)? {
            let from = builder.actors[&maker].location;
            let way = routes::supply_way((maker, from), (buyer, to), good, cargo);
            builder.opening.logistics.supplier_routes.push(way);
        }
    }
    Ok(())
}

/// The makers a buyer outside the counties can turn to when its own place runs short.
struct Partners {
    /// Every region's makers, in location order (ADR378).
    regions: Vec<Stall>,
    /// For a buyer in a dependency, the counties' makers too, the most people at work first (ADR395).
    counties: Vec<Stall>,
}

/// The partners of a good's buyers, each with people at work. None without the adjusted economy.
fn partners(
    builder: &Builder<'_>,
    locations: &ProviderLocations,
    makers: &[Stall],
) -> Result<Partners> {
    if !builder.policy.economy_adjustment {
        return Ok(Partners {
            regions: Vec::new(),
            counties: Vec::new(),
        });
    }
    let sites: Vec<SiteId> = locations
        .regions()
        .iter()
        .flat_map(|&region| locations.at(region).iter().copied())
        .collect();
    let mut counties = makers.to_vec();
    counties.sort_unstable_by_key(|maker| (Reverse(maker.employed), maker.site));
    Ok(Partners {
        regions: stalls(builder, &sites)?,
        counties,
    })
}

/// A row of one unit a period from each partner that a route reaches: every maker in another region, and for a
/// buyer in a dependency first as many county makers as a buyer at home may have. A partner is ordered from in
/// earnest only by what the buyer's own maker could not fill. Gives the units written, which come out of
/// `own_cap`, the units the buyer takes from its own place; a buyer that takes no more than that many from it
/// gets no partner.
fn partner_rows(
    builder: &mut Builder<'_>,
    (network, cargo): (&mut Network<'_>, CargoClass),
    (need, good): (&Need, &GameCommodity),
    partners: &Partners,
    own_cap: u64,
) -> Result<u64> {
    let at = builder
        .actors
        .get(&need.buyer)
        .ok_or(NationalOpeningError::Identity)?
        .location;
    let from_counties = match at {
        EconomicLocation::County(_) => return Ok(0),
        EconomicLocation::Foreign(_) => 0,
        EconomicLocation::Dependency(_) => MOST_AT_HOME,
    };
    let mut chosen = Vec::new();
    for maker in &partners.counties {
        if chosen.len() == from_counties {
            break;
        }
        if routable(builder, network, maker.location, at, cargo)? {
            chosen.push(maker);
        }
    }
    for maker in &partners.regions {
        if maker.location != at && routable(builder, network, maker.location, at, cargo)? {
            chosen.push(maker);
        }
    }
    let target = super::stock_for(need.required, need.target_bps)?;
    let floor = markets::payroll(builder, need.buyer)?;
    let mut written = 0;
    for partner in chosen {
        if written + 1 >= own_cap {
            break;
        }
        builder.add_procurement(ReplenishmentPolicy {
            buyer_site_id: need.buyer,
            supplier_site_id: partner.site,
            good_id: good.good_id,
            unit_id: good.unit_id,
            target_stock: target,
            maximum_purchase: 1,
            cash_floor: floor,
        })?;
        written += 1;
    }
    Ok(written)
}

/// What each buyer abroad (or in a dependency) of a crossing service takes from the domestic providers, by
/// good, unit and buyer: the rows of its export part.
pub(super) type Exports = BTreeMap<(GoodId, UnitId, SiteId), Vec<(SiteId, u64)>>;

/// `floor(required x share / 10_000)`.
fn part_of(required: u64, share: u16) -> Result<u64> {
    u64::try_from(u128::from(required) * u128::from(share) / 10_000)
        .map_err(|_| NationalOpeningError::Arithmetic)
}

/// A region abroad whose every site making the service has nobody at work is a stop (decision 4b).
fn check_regions(builder: &Builder<'_>, key: &str) -> Result<()> {
    let mut persons = BTreeMap::<EconomicLocation, u64>::new();
    for actor in builder.actors.values() {
        let makes = actor.process_id.is_some()
            && matches!(actor.location, EconomicLocation::Foreign(_))
            && builder
                .policy
                .recipes
                .get(&actor.function)
                .is_some_and(|recipe| recipe.output == key);
        if makes {
            *persons.entry(actor.location).or_default() += actor.employed;
        }
    }
    if persons.values().any(|&employed| employed == 0) {
        return Err(NationalOpeningError::Policy);
    }
    Ok(())
}

/// Deals the export part of every buyer abroad of each crossing service over the domestic providers by room,
/// one dealing a service over all those buyers together. A buyer with no provider at its own location, or no
/// export, has no row.
pub(super) fn exports(
    builder: &Builder<'_>,
    providers: &Providers,
    network: &mut Network<'_>,
    preferences: &mut Preferences,
) -> Result<Exports> {
    let mut exported = Exports::new();
    for key in &builder.policy.crossing_services {
        let good = builder.commodity(key)?;
        let (good_id, unit_id) = (good.good_id, good.unit_id);
        let Some(locations) = providers.get(&(good_id, unit_id)) else {
            continue;
        };
        check_regions(builder, key)?;
        let sites: Vec<SiteId> = locations
            .locations()
            .filter(|&(location, _)| state(location).is_some())
            .flat_map(|(_, sites)| sites.iter().copied())
            .collect();
        let stalls = stalls(builder, &sites)?;
        let mut customs = Vec::new();
        for actor in builder.actors.values() {
            let buys = actor.process_id.is_some()
                && state(actor.location).is_none()
                && builder
                    .policy
                    .recipes
                    .get(&actor.function)
                    .is_some_and(|recipe| recipe.inputs.contains_key(key));
            if !buys {
                continue;
            }
            let required = markets::required_input(builder, actor, key)?;
            let export = part_of(
                required,
                markets::foreign_share_bps(builder.policy, actor.location, key)?,
            )?;
            let own = markets::service_provider(
                providers,
                network,
                preferences,
                actor.location,
                good_id,
                unit_id,
            )?;
            if export > 0 && own.is_some() {
                customs.push(Custom {
                    buyer: AccountId::Site(actor.site_id),
                    location: actor.location,
                    weight: export,
                });
            }
        }
        for (buyer, shares) in deal_by_most_room(&customs, &stalls, stalls.len())? {
            let (AccountId::Site(site), Some(share)) = (buyer, shares.first()) else {
                return Err(NationalOpeningError::Identity);
            };
            let rows = caps(
                u64::try_from(share.whole).map_err(|_| NationalOpeningError::Arithmetic)?,
                &shares,
            )?;
            exported.insert((good_id, unit_id, site), rows);
        }
    }
    Ok(exported)
}

/// The rows a buying site holds of the service `key`, as (provider, cap): `home` is the provider it is dealt
/// at its own side of the border. A service that does not cross gives one row at its provider, of the whole
/// requirement. A crossing service gives a domestic site its home row at `required - abroad` and one more at
/// its provider abroad at `abroad`; a site abroad its own provider at `required - export` and its export rows.
pub(super) fn service_rows(
    builder: &Builder<'_>,
    providers: &Providers,
    exported: &Exports,
    actor: &ActorContext,
    key: &str,
    home: Option<SiteId>,
    required: u64,
) -> Result<Vec<(SiteId, u64)>> {
    let policy = builder.policy;
    if !policy.crossing_services.iter().any(|k| k == key) {
        return Ok(home
            .map(|provider| (provider, required))
            .into_iter()
            .collect());
    }
    let good = builder.commodity(key)?;
    let locations = providers.get(&(good.good_id, good.unit_id));
    let mut rows = Vec::new();
    if state(actor.location).is_some() {
        // A domestic buyer with no provider at home is skipped whole, as before the crossing.
        if home.is_none() {
            return Ok(rows);
        }
        let abroad = locations
            .map(|locations| provider_abroad(locations, actor.site_id, actor.location))
            .transpose()?
            .flatten()
            .map(|provider| {
                markets::foreign_share_bps(policy, actor.location, key)
                    .and_then(|share| part_of(required, share))
                    .map(|cap| (provider, cap))
            })
            .transpose()?
            .filter(|&(_, cap)| cap > 0);
        let home_cap = required - abroad.map_or(0, |(_, cap)| cap);
        rows.extend(
            home.filter(|_| home_cap > 0)
                .map(|provider| (provider, home_cap)),
        );
        rows.extend(abroad);
    } else if let Some(provider) = home {
        let export = exported
            .get(&(good.good_id, good.unit_id, actor.site_id))
            .map_or(&[][..], Vec::as_slice);
        let sent: u64 = export.iter().map(|&(_, cap)| cap).sum();
        let home_cap = required
            .checked_sub(sent)
            .ok_or(NationalOpeningError::Arithmetic)?;
        rows.extend((home_cap > 0).then_some((provider, home_cap)));
        rows.extend(export.iter().copied());
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_kernel::economic_location::ForeignCounterpart;
    use babylon_kernel::geography::CountyGeoid;

    fn county(code: &str) -> EconomicLocation {
        EconomicLocation::domestic_county(CountyGeoid::try_from(code).expect("a county"))
            .expect("a domestic county")
    }

    fn account(id: u8) -> AccountId {
        AccountId::Site(SiteId::from_bytes([id; 32]))
    }

    fn stall(id: u8, code: &str, employed: u64) -> Stall {
        Stall {
            site: SiteId::from_bytes([id; 32]),
            location: county(code),
            employed,
        }
    }

    fn custom(id: u8, code: &str, weight: u64) -> Custom {
        Custom {
            buyer: account(id),
            location: county(code),
            weight,
        }
    }

    fn site(id: u8) -> SiteId {
        SiteId::from_bytes([id; 32])
    }

    #[test]
    fn whole_buyers_are_dealt_in_proportion() {
        let stalls = [
            stall(1, "26163", 60),
            stall(2, "26163", 30),
            stall(3, "26163", 10),
        ];
        let kind: Vec<_> = (10..20).map(|id| custom(id, "26163", 10)).collect();
        let map = deal(&[kind], &stalls).expect("deals");
        let count = |id: u8| map.values().filter(|&&s| s == site(id)).count();
        assert_eq!((count(1), count(2), count(3)), (6, 3, 1));

        let stalls = [stall(1, "26163", 50), stall(2, "26163", 50)];
        let map = deal(
            &[vec![custom(10, "26163", 70), custom(11, "26163", 30)]],
            &stalls,
        )
        .expect("deals");
        assert_ne!(map[&account(10)], map[&account(11)]);

        let map = deal(
            &[vec![custom(10, "26163", 70), custom(11, "26163", 30)]],
            &stalls[..1],
        )
        .expect("deals");
        assert!(map.values().all(|&s| s == site(1)));
    }

    #[test]
    fn equal_ratios_go_to_the_buyers_own_location_then_the_lower_site() {
        let stalls = [stall(1, "26163", 10), stall(2, "17031", 10)];
        let map = deal(&[vec![custom(10, "17031", 10)]], &stalls).expect("deals");
        assert_eq!(map[&account(10)], site(2));
        let map = deal(&[vec![custom(10, "36061", 10)]], &stalls).expect("deals");
        assert_eq!(map[&account(10)], site(1));
        assert_eq!(
            deal(&[vec![custom(10, "26163", 10)]], &[stall(1, "26163", 0)]),
            Err(NationalOpeningError::Policy)
        );
        assert_eq!(
            deal(&[vec![custom(10, "26163", 10)]], &[]),
            Ok(BTreeMap::new())
        );
    }

    #[test]
    fn a_later_kind_goes_where_room_is_left() {
        let stalls = [stall(1, "26163", 60), stall(2, "26163", 40)];
        let kinds = [vec![custom(10, "26163", 5)], vec![custom(11, "26163", 5)]];
        let map = deal(&kinds, &stalls).expect("deals");
        assert_eq!(map[&account(10)], site(1));
        assert_eq!(map[&account(11)], site(2));
    }

    fn rotated<T: Clone>(rows: &[T], turn: usize) -> Vec<T> {
        let mut rows = rows.to_vec();
        let turn = turn % rows.len();
        rows.rotate_left(turn);
        rows.reverse();
        rows
    }

    #[test]
    fn a_country_service_counts_the_units_and_not_the_trades() {
        // One trade asks for 90 units and three for 2 to 4 each. Counted trade by trade, each of the four is as much
        // as any other, and the provider dealt the small trades stands without orders.
        let stalls = [stall(1, "26163", 50), stall(2, "26163", 50)];
        let big: Vec<Custom> = (10..19).map(|byte| custom(byte, "26163", 10)).collect();
        let small = [
            vec![custom(30, "26163", 4)],
            vec![custom(31, "26163", 4)],
            vec![custom(32, "26163", 2)],
        ];
        let units = |map: &BTreeMap<AccountId, SiteId>, at: u8| -> u64 {
            big.iter()
                .chain(small.iter().flatten())
                .filter(|c| map[&c.buyer] == site(at))
                .map(|c| c.weight)
                .sum()
        };
        let together: Vec<Custom> = big.iter().chain(small.iter().flatten()).copied().collect();
        let map = deal_country(&[], together, &stalls).expect("deals");
        assert_eq!((units(&map, 1), units(&map, 2)), (50, 50));
        let mut kinds = vec![big.clone()];
        kinds.extend(small.iter().cloned());
        let map = deal_at_home_first(&kinds, &stalls).expect("deals");
        assert_ne!((units(&map, 1), units(&map, 2)), (50, 50));
    }

    #[test]
    fn households_and_workplaces_are_each_dealt_in_proportion() {
        let stalls = [stall(1, "26163", 60), stall(2, "26163", 30)];
        let households = [custom(10, "26163", 20), custom(11, "26163", 10)];
        let workplaces = vec![custom(20, "26163", 4_000), custom(21, "26163", 2_000)];
        let map = deal_country(&households, workplaces, &stalls).expect("deals");
        assert_eq!(map[&account(10)], site(1));
        assert_eq!(map[&account(11)], site(2));
        assert_eq!(map[&account(20)], site(1));
        assert_eq!(map[&account(21)], site(2));
    }

    #[test]
    fn the_dealing_is_the_same_in_any_order() {
        let stalls = [
            stall(1, "26163", 60),
            stall(2, "26163", 20),
            stall(3, "22033", 20),
            stall(4, "22033", 35),
        ];
        let first = vec![
            custom(10, "26163", 50),
            custom(11, "26163", 20),
            custom(12, "22033", 30),
            custom(13, "22033", 10),
            custom(14, "22033", 10),
        ];
        let second = vec![custom(20, "26163", 3), custom(21, "22033", 3)];
        let kinds = [first.clone(), second.clone()];
        let home = deal_at_home_first(&kinds, &stalls).expect("deals");
        let plain = deal(&kinds, &stalls).expect("deals");
        for turn in 1..5 {
            let kinds = [rotated(&first, turn), rotated(&second, turn)];
            let stalls = rotated(&stalls, turn);
            assert_eq!(deal_at_home_first(&kinds, &stalls).expect("deals"), home);
            assert_eq!(deal(&kinds, &stalls).expect("deals"), plain);
        }
        let country = deal_country(&second, first.clone(), &stalls).expect("deals");
        let mut nearest = walk(&[("26163", 0), ("22033", 3)]);
        let limit = (2, Last::WithRoom);
        let makers = deal_by_room(&first, &stalls, limit, &mut nearest).expect("deals");
        for turn in 1..5 {
            let (first, second) = (rotated(&first, turn), rotated(&second, turn));
            let stalls = rotated(&stalls, turn);
            assert_eq!(
                deal_country(&second, first.clone(), &stalls).expect("deals"),
                country
            );
            assert_eq!(
                deal_by_room(&first, &stalls, limit, &mut nearest).expect("deals"),
                makers
            );
        }
    }

    #[test]
    fn a_country_service_is_bought_at_home_first() {
        let stalls = [
            stall(1, "26163", 60),
            stall(2, "26163", 20),
            stall(3, "22033", 20),
        ];
        let kind = vec![
            custom(50, "26163", 50),
            custom(20, "26163", 20),
            custom(30, "22033", 30),
            custom(10, "22033", 10),
        ];
        let map = deal_at_home_first(std::slice::from_ref(&kind), &stalls).expect("deals");
        assert_eq!(
            map,
            BTreeMap::from([
                (account(50), site(1)),
                (account(30), site(3)),
                (account(20), site(2)),
                (account(10), site(1)),
            ])
        );
        // Each state dealt on its own, as a service that is not of the country is.
        let own = |code: &str| -> Vec<Custom> {
            kind.iter()
                .filter(|c| c.location == county(code))
                .copied()
                .collect()
        };
        let mut by_state = deal(&[own("26163")], &stalls[..2]).expect("deals");
        by_state.extend(deal(&[own("22033")], &stalls[2..]).expect("deals"));
        assert_eq!(
            by_state,
            BTreeMap::from([
                (account(50), site(1)),
                (account(20), site(2)),
                (account(30), site(3)),
                (account(10), site(3)),
            ])
        );
        let abroad = Custom {
            buyer: account(60),
            location: EconomicLocation::Foreign(ForeignCounterpart::Canada),
            weight: 10,
        };
        let map = deal_at_home_first(&[vec![abroad]], &stalls).expect("deals");
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn only_the_nearest_ratio_is_tested() {
        let stalls = [
            stall(1, "26163", 100),
            stall(2, "26163", 5),
            stall(3, "22033", 95),
        ];
        let kind = vec![
            custom(100, "26163", 100),
            custom(10, "26163", 10),
            custom(90, "22033", 90),
        ];
        let map = deal_at_home_first(&[kind], &stalls).expect("deals");
        assert_eq!(
            map,
            BTreeMap::from([
                (account(100), site(1)),
                (account(90), site(3)),
                (account(10), site(3)),
            ])
        );
    }

    fn share(id: u8, part: u128, whole: u128) -> Share {
        Share {
            maker: site(id),
            part,
            whole,
        }
    }

    #[test]
    fn caps_sum_to_the_cap() {
        let shares = [share(1, 1, 3), share(2, 1, 3), share(3, 1, 3)];
        assert_eq!(
            caps(10, &shares),
            Ok(vec![(site(1), 4), (site(2), 3), (site(3), 3)])
        );
        // The remainder goes to the lowest site id whatever the order of the shares.
        let shares = [share(3, 1, 3), share(2, 1, 3), share(1, 1, 3)];
        assert_eq!(
            caps(10, &shares),
            Ok(vec![(site(3), 3), (site(2), 3), (site(1), 4)])
        );
        // A part that comes to 0 gives no row.
        let shares = [share(1, 9, 10), share(2, 1, 10)];
        assert_eq!(caps(5, &shares), Ok(vec![(site(1), 5)]));
        let sum: u64 = caps(
            1_000_003,
            &[share(1, 7, 20), share(2, 5, 20), share(3, 8, 20)],
        )
        .expect("deals")
        .iter()
        .map(|row| row.1)
        .sum();
        assert_eq!(sum, 1_000_003);
        assert_eq!(caps(7, &[]), Ok(Vec::new()));
    }

    #[test]
    fn the_most_room_goes_first() {
        let stalls = [
            stall(1, "26163", 60),
            stall(2, "26163", 30),
            stall(3, "26163", 10),
        ];
        let buyers = [
            custom(10, "26163", 50),
            custom(11, "26163", 30),
            custom(12, "26163", 20),
        ];
        let map = deal_by_most_room(&buyers, &stalls, 3).expect("deals");
        assert_eq!(map[&account(10)], vec![share(1, 50, 50)]);
        assert_eq!(map[&account(11)], vec![share(2, 30, 30)]);
        assert_eq!(map[&account(12)], vec![share(1, 10, 20), share(3, 10, 20)]);
        // With one stall at most, the 20 takes all of A: 70 asked of a room of 60.
        let map = deal_by_most_room(&buyers, &stalls, 1).expect("deals");
        assert_eq!(map[&account(12)], vec![share(1, 20, 20)]);
        assert_eq!(
            deal_by_most_room(&buyers, &[stall(1, "26163", 0)], 3),
            Err(NationalOpeningError::Policy)
        );
        assert_eq!(deal_by_most_room(&buyers, &[], 3), Ok(BTreeMap::new()));
    }

    fn walk(
        near: &'static [(&'static str, u16)],
    ) -> impl FnMut(EconomicLocation, &BTreeSet<EconomicLocation>) -> Result<Option<EconomicLocation>>
    {
        move |_, offered| {
            Ok(offered
                .iter()
                .filter_map(|&location| {
                    near.iter()
                        .find(|(code, _)| county(code) == location)
                        .map(|(_, hops)| (*hops, location))
                })
                .min()
                .map(|(_, location)| location))
        }
    }

    #[test]
    fn buyers_take_the_nearest_room() {
        let stalls = [stall(1, "26163", 40), stall(2, "26125", 60)];
        let buyers = [custom(10, "26163", 50), custom(11, "26163", 50)];
        let mut nearest = walk(&[("26163", 0), ("26125", 3)]);
        let map = deal_by_room(&buyers, &stalls, (3, Last::Next), &mut nearest).expect("deals");
        assert_eq!(map[&account(10)], vec![share(1, 40, 50), share(2, 10, 50)]);
        assert_eq!(map[&account(11)], vec![share(2, 50, 50)]);
        // With one maker at most each takes one maker, the first the near one.
        let map = deal_by_room(&buyers, &stalls, (1, Last::Next), &mut nearest).expect("deals");
        assert_eq!(map[&account(10)], vec![share(1, 50, 50)]);
        assert_eq!(map[&account(11)], vec![share(2, 50, 50)]);
        // A buyer that no location is offered for gets no share; a maker is never dealt itself.
        let mut none = |_: EconomicLocation, _: &BTreeSet<EconomicLocation>| Ok(None);
        assert_eq!(
            deal_by_room(&buyers, &stalls, (3, Last::Next), &mut none),
            Ok(BTreeMap::new())
        );
        let itself = [custom(1, "26163", 20), custom(10, "26163", 20)];
        let map = deal_by_room(&itself, &stalls, (3, Last::Next), &mut nearest).expect("deals");
        assert!(map[&account(1)].iter().all(|s| s.maker != site(1)));
        assert_eq!(
            deal_by_room(
                &buyers,
                &[stall(1, "26163", 0)],
                (3, Last::Next),
                &mut nearest
            ),
            Err(NationalOpeningError::Policy)
        );
    }

    #[test]
    fn the_last_maker_is_one_with_room_for_the_rest() {
        // The near maker is full after 40 and the next has room for 10 of the 60 left: the third has it all.
        let stalls = [
            stall(1, "26163", 40),
            stall(2, "26125", 10),
            stall(3, "22033", 100),
        ];
        let buyers = [custom(10, "26163", 100), custom(11, "22033", 50)];
        let mut nearest = walk(&[("26163", 0), ("26125", 3), ("22033", 9)]);
        let map = deal_by_room(&buyers, &stalls, (2, Last::Next), &mut nearest).expect("deals");
        assert_eq!(
            map[&account(10)],
            vec![share(1, 40, 100), share(2, 60, 100)]
        );
        let with_room = (2, Last::WithRoom);
        let map = deal_by_room(&buyers, &stalls, with_room, &mut nearest).expect("deals");
        assert_eq!(
            map[&account(10)],
            vec![share(1, 40, 100), share(3, 60, 100)]
        );
        // Where no maker has room for all of it, the one with the most room takes it.
        let stalls = [
            stall(1, "26163", 40),
            stall(2, "26125", 10),
            stall(3, "22033", 30),
            stall(4, "22033", 20),
        ];
        let one = [custom(10, "26163", 100)];
        let map = deal_by_room(&one, &stalls, with_room, &mut nearest).expect("deals");
        assert_eq!(
            map[&account(10)],
            vec![share(1, 40, 100), share(3, 60, 100)]
        );
    }

    fn actor_at(id: u8, location: EconomicLocation, employed: u64) -> (SiteId, ActorContext) {
        use babylon_kernel::currency::Currency;
        (
            site(id),
            ActorContext {
                site_id: site(id),
                function: EconomicFunction::BusinessServices,
                source_ownership: None,
                location,
                employed,
                employee_persons: employed,
                force: employed,
                wage: Currency::from_micro_units(1),
                price_scale_bps: 10_000,
                planned_batches: 1,
                process_id: None,
            },
        )
    }

    fn providers_abroad(rows: &[(u8, ForeignCounterpart, u64)]) -> ProviderLocations {
        let actors: BTreeMap<_, _> = rows
            .iter()
            .map(|&(id, region, employed)| {
                actor_at(id, EconomicLocation::Foreign(region), employed)
            })
            .collect();
        let mut sites = BTreeMap::<EconomicLocation, Vec<SiteId>>::new();
        for &(id, region, _) in rows {
            sites
                .entry(EconomicLocation::Foreign(region))
                .or_default()
                .push(site(id));
        }
        ProviderLocations::new(sites, &actors)
    }

    fn buyer_id(first: u32) -> SiteId {
        let mut bytes = [0_u8; 32];
        bytes[..4].copy_from_slice(&first.to_be_bytes());
        SiteId::from_bytes(bytes)
    }

    #[test]
    fn a_named_goods_units_are_dealt_whole_over_its_regions() {
        use ForeignCounterpart::{Canada, LatinAmericaCaribbean, Mexico, SubSaharanAfrica};
        let origins = BTreeMap::from([
            (Canada, 1_951),
            (Mexico, 539),
            (LatinAmericaCaribbean, 7_154),
            (SubSaharanAfrica, 356),
        ]);
        let of = |units| -> BTreeMap<ForeignCounterpart, u64> {
            parts_of(units, &origins)
                .expect("a division")
                .into_iter()
                .collect()
        };
        let hundred = of(100);
        assert_eq!(hundred[&LatinAmericaCaribbean], 72);
        assert_eq!(hundred[&Canada], 19);
        assert_eq!(hundred[&Mexico], 5);
        assert_eq!(hundred[&SubSaharanAfrica], 4);
        for units in [0, 1, 2, 3, 7, 99, 10_000, 123_457] {
            assert_eq!(of(units).values().sum::<u64>(), units);
        }
        assert_eq!(of(1)[&LatinAmericaCaribbean], 1);
    }

    #[test]
    fn the_provider_abroad_reads_no_number() {
        let (a, b, c) = (
            EconomicLocation::Foreign(ForeignCounterpart::Canada),
            EconomicLocation::Foreign(ForeignCounterpart::Mexico),
            EconomicLocation::Foreign(ForeignCounterpart::China),
        );
        let regions = [a, b, c];
        assert_eq!(crossing_region(&regions, buyer_id(4)), Some(b));
        assert_eq!(crossing_region(&regions, buyer_id(5)), Some(c));
        assert_eq!(crossing_region(&[], buyer_id(5)), None);
        let rows = [
            (1, ForeignCounterpart::Canada, 5),
            (2, ForeignCounterpart::Mexico, 7),
            (3, ForeignCounterpart::Mexico, 9),
            (4, ForeignCounterpart::China, 1),
        ];
        let wayne = county("26163");
        let providers = providers_abroad(&rows);
        // A location with two providers gives the one with more at work (3 over 2 in Mexico).
        for (buyer, provider) in [(3, 1), (4, 3), (5, 4)] {
            assert_eq!(
                provider_abroad(&providers, buyer_id(buyer), wayne),
                Ok(Some(site(provider)))
            );
        }
        // The same whatever the order the providers were given in.
        let mut turned = rows;
        turned.reverse();
        assert_eq!(
            provider_abroad(&providers_abroad(&turned), buyer_id(4), wayne),
            Ok(Some(site(3)))
        );
        // A buyer outside the counties has none; neither does a country without a provider abroad.
        assert_eq!(provider_abroad(&providers, buyer_id(4), a), Ok(None));
        let none = ProviderLocations::new(BTreeMap::new(), &BTreeMap::new());
        assert_eq!(provider_abroad(&none, buyer_id(4), wayne), Ok(None));
        // `crossing_region` is the first location the rotation of a county buyer's candidates gives.
        assert_eq!(providers.regions(), &regions[..]);
        for first in 0..7 {
            let buyer = buyer_id(first);
            let rotated = providers
                .secondary_candidates(wayne, buyer)
                .expect("rotates")
                .next();
            assert_eq!(crossing_region(providers.regions(), buyer), rotated);
        }
    }
}
