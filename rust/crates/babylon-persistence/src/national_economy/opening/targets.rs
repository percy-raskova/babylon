//! The dealing of a service of the country over its area by each place's own day-one demand (Task 13, item 6 of
//! the plan of 27 November 2026): every seller of an area is asked the same share of its reach; a place whose own
//! sellers cannot make its households' demand takes the rest from the places of the area with room.
//!
//! Whole numbers only: floors for a target, largest remainder for a split, ties to the lower seller id or the lower
//! place key; no hash-map order decides anything.
use super::custom::{Candidate, WHOLE};
use super::{dealing, fund, NationalOpeningError, Result};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::SiteId;
use std::collections::{BTreeMap, BTreeSet};

/// Gives, among the places offered, the nearest to a buyer's place: the network's own nearness, none where no
/// place has a route.
pub(super) type Nearest<'a> = dyn FnMut(EconomicLocation, &BTreeSet<EconomicLocation>) -> Result<Option<EconomicLocation>>
    + 'a;

/// One place of an area: its sellers of the product (each of a reach above 0, in seller order) and its row of the
/// table, the units its households were asked for.
#[derive(Clone, Debug, Default)]
pub(super) struct PlaceInput {
    pub sellers: Vec<Candidate>,
    pub demand: u64,
}

/// What the dealing of one area gives.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Dealt {
    /// The parts each place's households hold at each seller, in seller order, before they are made weights: units
    /// where the place is short or just served, in proportion to what is left where it has room.
    pub shares: BTreeMap<EconomicLocation, Vec<(SiteId, u64)>>,
    /// The weights of an account of each place with a row above 0, in seller order, summing to `WHOLE`.
    pub weights: BTreeMap<EconomicLocation, Vec<(SiteId, u64)>>,
    /// What is left of each seller's capacity once other places have taken at it.
    pub left: BTreeMap<SiteId, u64>,
}

fn overflow() -> NationalOpeningError {
    NationalOpeningError::Arithmetic
}

/// Each seller's capacity for households, `C_s = T_s - W_s` never below 0, with `T_s = floor(reach_s x (D + W) /
/// R)`: `D`, `W` and `R` over the whole area. An area with no reach has none.
fn capacities(places: &BTreeMap<EconomicLocation, PlaceInput>) -> Result<BTreeMap<SiteId, u64>> {
    let sellers = || places.values().flat_map(|place| &place.sellers);
    let reach: u128 = sellers().map(|c| u128::from(c.reach)).sum();
    let asks: u128 = sellers().map(|c| u128::from(c.ask)).sum();
    let demand: u128 = places.values().map(|p| u128::from(p.demand)).sum();
    let mut found = BTreeMap::new();
    if reach == 0 {
        return Ok(found);
    }
    for c in sellers() {
        let target = u128::from(c.reach)
            .checked_mul(demand + asks)
            .ok_or_else(overflow)?
            / reach;
        let target = u64::try_from(target).map_err(|_| overflow())?;
        found.insert(c.site, target.saturating_sub(c.ask));
    }
    Ok(found)
}

/// What a place's sellers can take for households, `K_p`.
fn capacity_of(place: &PlaceInput, capacity: &BTreeMap<SiteId, u64>) -> Result<u64> {
    place.sellers.iter().try_fold(0_u64, |sum, c| {
        sum.checked_add(capacity.get(&c.site).copied().unwrap_or(0))
            .ok_or_else(overflow)
    })
}

/// What the turns laid.
#[derive(Default)]
struct Laid {
    /// What other places took at each seller.
    at: BTreeMap<SiteId, u64>,
    /// What other places took in each place.
    inside: BTreeMap<EconomicLocation, u64>,
    /// What each short place took, by seller.
    taken: BTreeMap<EconomicLocation, BTreeMap<SiteId, u64>>,
    /// What each short place could take nowhere.
    stay: BTreeMap<EconomicLocation, u64>,
}

/// The state of the turns: capacity left at each seller and room left at each place.
struct Room {
    left: BTreeMap<SiteId, u64>,
    place: BTreeMap<EconomicLocation, u64>,
}

/// Lays `units` on a place's sellers one at a time, the largest capacity left first (ties to the lower seller id),
/// each up to what it has left: the fewest rows.
fn lay(
    place: &PlaceInput,
    units: u64,
    room: &mut Room,
    taken: &mut BTreeMap<SiteId, u64>,
) -> Result<()> {
    let mut order: Vec<(u64, SiteId)> = place
        .sellers
        .iter()
        .map(|c| (room.left.get(&c.site).copied().unwrap_or(0), c.site))
        .collect();
    order.sort_unstable_by_key(|&(left, site)| (std::cmp::Reverse(left), site));
    let mut more = units;
    for (left, site) in order {
        let part = more.min(left);
        if part == 0 {
            continue;
        }
        let kept = room.left.entry(site).or_default();
        *kept = kept.checked_sub(part).ok_or_else(overflow)?;
        let at = taken.entry(site).or_default();
        *at = at.checked_add(part).ok_or_else(overflow)?;
        more = more.checked_sub(part).ok_or_else(overflow)?;
    }
    Ok(())
}

/// The places a short place may still take from, the places of its own state first: those of the area with room
/// left, the nearest first (repeated); a place nothing reaches comes last, by key.
fn next_place(
    own: EconomicLocation,
    room: &Room,
    nearest: &mut Nearest<'_>,
) -> Result<Option<EconomicLocation>> {
    let open = |same_state: bool| -> BTreeSet<EconomicLocation> {
        room.place
            .iter()
            .filter(|&(place, &left)| {
                left > 0 && (dealing::state(*place) == dealing::state(own)) == same_state
            })
            .map(|(place, _)| *place)
            .collect()
    };
    for same_state in [true, false] {
        let candidates = open(same_state);
        if candidates.is_empty() {
            continue;
        }
        return Ok(Some(match nearest(own, &candidates)? {
            Some(chosen) => chosen,
            None => *candidates.first().ok_or(NationalOpeningError::Route)?,
        }));
    }
    Ok(None)
}

/// The short places take turns, the largest lack first, ties to the lower place key.
fn take_turns(
    places: &BTreeMap<EconomicLocation, PlaceInput>,
    capacity: &BTreeMap<SiteId, u64>,
    nearest: &mut Nearest<'_>,
) -> Result<(Laid, Room)> {
    let mut room = Room {
        left: capacity.clone(),
        place: BTreeMap::new(),
    };
    let mut short = Vec::new();
    for (&at, place) in places {
        let capacity = capacity_of(place, capacity)?;
        if place.demand > capacity {
            short.push((std::cmp::Reverse(place.demand - capacity), at));
        } else {
            room.place.insert(at, capacity - place.demand);
        }
    }
    short.sort_unstable();
    let mut laid = Laid::default();
    for (std::cmp::Reverse(lack), own) in short {
        let mut more = lack;
        while more > 0 {
            let Some(from) = next_place(own, &room, nearest)? else {
                break;
            };
            let give = more.min(room.place.get(&from).copied().unwrap_or(0));
            let place = places.get(&from).ok_or(NationalOpeningError::Identity)?;
            let taken = laid.taken.entry(own).or_default();
            lay(place, give, &mut room, taken)?;
            let left = room.place.entry(from).or_default();
            *left = left.checked_sub(give).ok_or_else(overflow)?;
            let inside = laid.inside.entry(from).or_default();
            *inside = inside.checked_add(give).ok_or_else(overflow)?;
            more = more.checked_sub(give).ok_or_else(overflow)?;
        }
        laid.stay.insert(own, more);
    }
    for taken in laid.taken.values() {
        for (&site, &units) in taken {
            let at = laid.at.entry(site).or_default();
            *at = at.checked_add(units).ok_or_else(overflow)?;
        }
    }
    Ok((laid, room))
}

/// What stays with a short place: its own sellers in proportion to `C`, where those are all 0 in proportion to
/// their reach, and where the place has no seller the sellers of the nearest place of the area that has one, in
/// proportion to their reach.
fn stayed(
    own: EconomicLocation,
    units: u64,
    places: &BTreeMap<EconomicLocation, PlaceInput>,
    capacity: &BTreeMap<SiteId, u64>,
    nearest: &mut Nearest<'_>,
) -> Result<Vec<(SiteId, u64)>> {
    if units == 0 {
        return Ok(Vec::new());
    }
    let sellers = &places
        .get(&own)
        .ok_or(NationalOpeningError::Identity)?
        .sellers;
    let by_capacity: Vec<(SiteId, u64)> = sellers
        .iter()
        .map(|c| (c.site, capacity.get(&c.site).copied().unwrap_or(0)))
        .collect();
    let weights = if by_capacity.iter().any(|row| row.1 > 0) {
        by_capacity
    } else if !sellers.is_empty() {
        sellers.iter().map(|c| (c.site, c.reach)).collect()
    } else {
        let with_sellers: BTreeSet<EconomicLocation> = places
            .iter()
            .filter(|(place, input)| **place != own && !input.sellers.is_empty())
            .map(|(place, _)| *place)
            .collect();
        let Some(&lowest) = with_sellers.first() else {
            return Ok(Vec::new());
        };
        let chosen = nearest(own, &with_sellers)?.unwrap_or(lowest);
        let there = places.get(&chosen).ok_or(NationalOpeningError::Identity)?;
        there.sellers.iter().map(|c| (c.site, c.reach)).collect()
    };
    let numbers: Vec<u64> = weights.iter().map(|row| row.1).collect();
    Ok(weights
        .iter()
        .zip(fund::deal_units(units, &numbers)?)
        .map(|(row, part)| (row.0, part))
        .collect())
}

/// Parts merged by seller, in seller order, those of 0 dropped.
fn merged(parts: impl Iterator<Item = (SiteId, u64)>) -> Result<Vec<(SiteId, u64)>> {
    let mut by_seller = BTreeMap::<SiteId, u64>::new();
    for (site, part) in parts {
        let held = by_seller.entry(site).or_default();
        *held = held.checked_add(part).ok_or_else(overflow)?;
    }
    Ok(by_seller.into_iter().filter(|row| row.1 > 0).collect())
}

/// The weights of a row's parts: `WHOLE` dealt in proportion to them, largest remainder, ties to the lower seller.
fn weights_of(parts: &[(SiteId, u64)]) -> Result<Vec<(SiteId, u64)>> {
    let numbers: Vec<u64> = parts.iter().map(|row| row.1).collect();
    Ok(parts
        .iter()
        .zip(fund::deal_units(WHOLE, &numbers)?)
        .filter(|(_, weight)| *weight > 0)
        .map(|(row, weight)| (row.0, weight))
        .collect())
}

/// Deals one area. Every place with a row above 0 gets weights: each seller of the place for what it has left (a
/// place that is short, or just served, holds all it has; a place with room holds its sellers in proportion to
/// what they have left), each seller elsewhere for what the place took at it, and what stayed. A place whose row is
/// 0 has none (it keeps Task 12's weights), and neither has an area with no reach.
///
/// # Errors
/// `Arithmetic` on overflow; `Identity` for a place the area does not hold.
pub(super) fn deal_area(
    places: &BTreeMap<EconomicLocation, PlaceInput>,
    nearest: &mut Nearest<'_>,
) -> Result<Dealt> {
    let capacity = capacities(places)?;
    let mut dealt = Dealt::default();
    if capacity.is_empty() {
        return Ok(dealt);
    }
    let (laid, room) = take_turns(places, &capacity, nearest)?;
    for (&at, place) in places.iter().filter(|(_, place)| place.demand > 0) {
        let own = place.sellers.iter().map(|c| {
            (
                c.site,
                capacity.get(&c.site).copied().unwrap_or(0)
                    - laid.at.get(&c.site).copied().unwrap_or(0),
            )
        });
        let held = capacity_of(place, &capacity)? - laid.inside.get(&at).copied().unwrap_or(0);
        let parts = if held >= place.demand {
            merged(own)?
        } else {
            let more = laid
                .taken
                .get(&at)
                .into_iter()
                .flatten()
                .map(|(s, u)| (*s, *u));
            let stay = stayed(
                at,
                laid.stay.get(&at).copied().unwrap_or(0),
                places,
                &capacity,
                nearest,
            )?;
            merged(own.chain(more).chain(stay))?
        };
        if parts.is_empty() {
            continue;
        }
        dealt.weights.insert(at, weights_of(&parts)?);
        dealt.shares.insert(at, parts);
    }
    dealt.left = room.left;
    Ok(dealt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_kernel::geography::CountyGeoid;

    fn site(byte: u8) -> SiteId {
        SiteId::from_bytes([byte; 32])
    }

    fn county(geoid: &str) -> EconomicLocation {
        EconomicLocation::domestic_county(CountyGeoid::try_from(geoid).expect("a geoid"))
            .expect("a domestic county")
    }

    /// A seller whose reach is its capacity (no workplace asks it anything, a target equal to the reach).
    fn seller(byte: u8, reach: u64) -> Candidate {
        Candidate {
            site: site(byte),
            reach,
            net: reach,
            ask: 0,
        }
    }

    /// The nearest place is the one of the lowest key, always.
    #[allow(clippy::unnecessary_wraps, reason = "the shape `Nearest` takes")]
    fn lowest(
        _: EconomicLocation,
        offered: &BTreeSet<EconomicLocation>,
    ) -> Result<Option<EconomicLocation>> {
        Ok(offered.first().copied())
    }

    fn asked(dealt: &Dealt, seller: SiteId) -> u64 {
        dealt
            .shares
            .values()
            .flatten()
            .filter(|row| row.0 == seller)
            .map(|row| row.1)
            .sum()
    }

    #[test]
    fn a_short_place_takes_what_it_lacks_from_a_place_with_room() {
        // p: sellers of capacity 60 and 40 and a demand of 120; q: one seller of capacity 50 and a demand of 30.
        // The area's reach is 150 and its demand 150, so every target equals its reach.
        let (p, q) = (county("26001"), county("26003"));
        let places = BTreeMap::from([
            (
                p,
                PlaceInput {
                    sellers: vec![seller(1, 60), seller(2, 40)],
                    demand: 120,
                },
            ),
            (
                q,
                PlaceInput {
                    sellers: vec![seller(3, 50)],
                    demand: 30,
                },
            ),
        ]);
        let dealt = deal_area(&places, &mut lowest).expect("the area is dealt");
        assert_eq!(
            dealt.weights[&p],
            [
                (site(1), 500_000_000_000),
                (site(2), 333_333_333_333),
                (site(3), 166_666_666_667)
            ]
        );
        assert_eq!(dealt.weights[&q], [(site(3), WHOLE)]);
        // The sellers are asked 60, 40 and 50 (q's 30 and the 20 p took).
        assert_eq!(
            (
                asked(&dealt, site(1)),
                asked(&dealt, site(2)),
                asked(&dealt, site(3))
            ),
            (60, 40, 50)
        );
    }

    #[test]
    fn a_short_place_adds_the_fewest_rows() {
        // r lacks 30 and takes it from t, whose sellers have capacity 50 and 20 and whose demand is 40.
        let (r, t) = (county("26001"), county("26003"));
        let places = BTreeMap::from([
            (
                r,
                PlaceInput {
                    sellers: vec![],
                    demand: 30,
                },
            ),
            (
                t,
                PlaceInput {
                    sellers: vec![seller(1, 50), seller(2, 20)],
                    demand: 40,
                },
            ),
        ]);
        let dealt = deal_area(&places, &mut lowest).expect("the area is dealt");
        // The 30 lie on the first seller alone.
        assert_eq!(dealt.shares[&r], [(site(1), 30)]);
        assert_eq!(dealt.weights[&r], [(site(1), WHOLE)]);
        // t's accounts hold its sellers by 500,000,000,000 each; they are asked 50 and 20.
        assert_eq!(
            dealt.weights[&t],
            [(site(1), 500_000_000_000), (site(2), 500_000_000_000)]
        );
        assert_eq!((asked(&dealt, site(1)), asked(&dealt, site(2))), (50, 20));
    }

    #[test]
    fn a_place_with_no_seller_takes_its_row_from_the_nearest_place_with_room() {
        let (r, t) = (county("26001"), county("26003"));
        let places = BTreeMap::from([
            (
                r,
                PlaceInput {
                    sellers: vec![],
                    demand: 30,
                },
            ),
            (
                t,
                PlaceInput {
                    sellers: vec![seller(1, 50)],
                    demand: 0,
                },
            ),
        ]);
        let dealt = deal_area(&places, &mut lowest).expect("the area is dealt");
        assert_eq!(dealt.shares[&r], [(site(1), 30)]);
        assert_eq!(dealt.weights[&r], [(site(1), WHOLE)]);
        // A place whose row is 0 has no weights here: it keeps Task 12's.
        assert!(!dealt.weights.contains_key(&t));
    }

    #[test]
    fn what_no_place_has_room_for_stays_with_the_short_place_s_own_sellers() {
        // Three sellers of reach 1 and a demand of 7: each target is floor(7 / 3) = 2, so 1 unit is lacking and no
        // place has room: it stays, by capacity, and the lower seller takes the odd unit.
        let p = county("26001");
        let places = BTreeMap::from([(
            p,
            PlaceInput {
                sellers: vec![seller(1, 1), seller(2, 1), seller(3, 1)],
                demand: 7,
            },
        )]);
        let dealt = deal_area(&places, &mut lowest).expect("the area is dealt");
        assert_eq!(dealt.shares[&p], [(site(1), 3), (site(2), 2), (site(3), 2)]);
        assert_eq!(
            dealt.weights[&p].iter().map(|row| row.1).sum::<u64>(),
            WHOLE
        );
    }

    #[test]
    fn the_country_s_share_is_every_seller_s_own_reach_of_the_demand_and_asks() {
        // R 1,000, W 100 and D 760: a seller of reach 100 with asks of 10 has a target of 86 and a capacity of 76.
        let mut first = seller(1, 100);
        first.ask = 10;
        let mut second = seller(2, 900);
        second.ask = 90;
        let places = BTreeMap::from([(
            county("26001"),
            PlaceInput {
                sellers: vec![first, second],
                demand: 760,
            },
        )]);
        let capacity = capacities(&places).expect("the capacities");
        assert_eq!(capacity[&site(1)], 76);
        assert_eq!(capacity[&site(2)], 684);
        // An area with no reach has none.
        let none = BTreeMap::from([(county("26001"), PlaceInput::default())]);
        assert!(capacities(&none).expect("no capacities").is_empty());
    }

    #[test]
    fn the_largest_lack_goes_first_and_a_state_s_own_places_before_the_country_s() {
        // Two states. a (state 26) and b (state 27) are short; c (26) and d (27) have room. The
        // largest lack, b's, takes first, and its own state's d before c; a then takes from c.
        let (a, c) = (county("26001"), county("26003"));
        let (b, d) = (county("27001"), county("27003"));
        let place = |sellers: Vec<Candidate>, demand| PlaceInput { sellers, demand };
        let places = BTreeMap::from([
            (a, place(vec![seller(1, 20)], 30)),
            (b, place(vec![seller(2, 20)], 40)),
            (c, place(vec![seller(3, 30)], 10)),
            (d, place(vec![seller(4, 30)], 10)),
        ]);
        let dealt = deal_area(&places, &mut lowest).expect("the area is dealt");
        // R 100, D 90: the targets are 18, 18, 27 and 27. a lacks 12, b lacks 22; c and d have room 17 each.
        // b goes first: its own state's d gives 17, then c gives 5; a then takes 12 from c.
        assert_eq!(
            dealt.shares[&b],
            [(site(2), 18), (site(3), 5), (site(4), 17)]
        );
        assert_eq!(dealt.shares[&a], [(site(1), 18), (site(3), 12)]);
        assert_eq!((dealt.left[&site(3)], dealt.left[&site(4)]), (10, 10));
        assert_eq!(dealt.shares[&c], [(site(3), 10)]);
    }
}
