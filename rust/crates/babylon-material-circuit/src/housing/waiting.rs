//! What losing a home does afterwards (ADR432): households put out find money again, save what a landlord asks before
//! the door opens, and look among the landlords who take someone with a record. Until then they stay with others, in
//! a shelter or outside. Whole households only, and every household without a home is counted once in each reading.

use super::book::{self, Book, Result};
use crate::{FinalDemandPrincipalId, MaterialCircuitError};
use std::collections::BTreeMap;

/// The periods of a year: how long the ages of a wait are kept apart.
pub const WAIT_STEPS: usize = 13;
/// The periods it can take to save what a home asks: a household that needs more cannot carry the rent either.
pub const SAVE_STEPS: usize = 2;
/// The rungs of the spread of pay, as two rents over a household's mean money, in hundredths.
pub const SPREAD_AT: [u64; 7] = [30, 40, 50, 60, 80, 100, 150];

const BPS: u64 = 10_000;

/// The figures of a place's homes for those who lost one, each a field of the place's court that a mod can change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AfterTerms {
    /// The periods a record of a removal follows a household.
    pub record_periods: u64,
    /// Of the let homes, those whose tenants move in a year, in basis points.
    pub moves_bps: u64,
    /// The households the shelters have room for.
    pub beds: u64,
    /// Of those staying with others, how many go to a shelter in a period, in basis points.
    pub shelter_bps: u64,
    /// The hours that people give to take in one household.
    pub host_hours: u64,
    /// Of a group paid wages, those whose pay does not carry a rent, in basis points, where two rents come to
    /// [`SPREAD_AT`] of the group's mean money.
    pub spread_bps: [u64; SPREAD_AT.len()],
}

/// One household group's households without a home, and its record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Waiting {
    /// Those who will have a home once they have the money, by how many closes running found them without one, the
    /// close of the period they lost it being the first; the last stands for a year of 13 and more. The ages are the fewest that must have waited so long: whoever finds a home
    /// is taken from those who waited longest.
    pub since: [u64; WAIT_STEPS],
    /// Those whose pay does not carry any rent asked, by the same ages.
    pub priced_out: [u64; WAIT_STEPS],
    /// The share of the group its pay priced out when that was last read, in basis points.
    pub priced_out_bps: u64,
    /// Of the first, those who have money again, by the periods they have saved.
    pub saving: [u64; SAVE_STEPS],
    /// Of all of them, those that members of an organization took in, those in a shelter and those outside. The
    /// rest stay with family and friends.
    pub hosted: u64,
    pub shelter: u64,
    pub outside: u64,
    /// The group's households, with a home or without, that were put out of one within the time a record lasts.
    pub record: u64,
    // What the period did.
    /// Households that found a home.
    pub housed: u64,
    /// Households with the money for a home that no landlord with one empty would take.
    pub refused: u64,
}

impl Waiting {
    /// Those who will have a home once they have the money.
    #[must_use]
    pub fn looking(&self) -> u64 {
        self.since.iter().sum()
    }
    /// Those whose pay carries no rent.
    #[must_use]
    pub fn unable(&self) -> u64 {
        self.priced_out.iter().sum()
    }
    /// All of them.
    #[must_use]
    pub fn all(&self) -> u64 {
        self.looking() + self.unable()
    }
    /// Those with no money yet.
    #[must_use]
    pub fn broke(&self) -> u64 {
        self.looking() - self.saving.iter().sum::<u64>()
    }
    /// Those staying with family and friends.
    #[must_use]
    pub fn with_others(&self) -> u64 {
        self.all() - self.hosted - self.shelter - self.outside
    }
    /// Those a year and more without a home.
    #[must_use]
    pub fn a_year(&self) -> u64 {
        self.since[WAIT_STEPS - 1] + self.priced_out[WAIT_STEPS - 1]
    }
    /// Whether its parts add up.
    #[must_use]
    pub fn sound(&self) -> bool {
        let saving: u64 = self.saving.iter().sum();
        saving <= self.looking()
            && self.hosted + self.shelter + self.outside <= self.all()
            && self.priced_out_bps <= BPS
    }

    /// `count` new households look for a home, with the money for one.
    pub(super) fn arrive(&mut self, count: u64) {
        self.since[0] += count;
        self.saving[SAVE_STEPS - 1] += count;
    }

    /// `count` of those looking have a home, or left: those who waited longest first, out of every place they
    /// stayed alike.
    fn leave(&mut self, count: u64) {
        let mut left = count.min(self.looking());
        self.empty_places(left);
        for row in self.since.iter_mut().rev() {
            let gone = left.min(*row);
            *row -= gone;
            left -= gone;
        }
    }

    /// `count` leave where they stayed, out of every place alike.
    fn empty_places(&mut self, count: u64) {
        let places = [self.with_others(), self.hosted, self.shelter, self.outside];
        let split = book::apportion(count, &places);
        self.hosted -= split[1];
        self.shelter -= split[2];
        self.outside -= split[3];
    }

    /// `count` of those who looked for a home left the place: those without money first.
    fn depart(&mut self, count: u64) {
        let mut past = count.saturating_sub(self.broke());
        for row in &mut self.saving {
            let gone = past.min(*row);
            *row -= gone;
            past -= gone;
        }
        self.leave(count);
    }

    /// The group's pay prices out `share` of it now: of those looking, as many more as the share grew, or of
    /// those priced out, as many as it shrank.
    fn price_out(&mut self, share: u64) {
        let before = self.priced_out_bps;
        self.priced_out_bps = share;
        if share < before {
            let mut freed = scaled(self.unable(), before - share, before);
            for (from, to) in self.priced_out.iter_mut().zip(&mut self.since).rev() {
                let moved = freed.min(*from);
                *from -= moved;
                *to += moved;
                freed -= moved;
            }
        } else if share > before {
            let moved = scaled(self.looking(), share - before, BPS - before);
            let split = book::apportion(moved, &self.since);
            for ((from, to), moved) in self.since.iter_mut().zip(&mut self.priced_out).zip(split) {
                *from -= moved;
                *to += moved;
            }
            // Those who were saving are priced out like the rest.
            let kept = self.looking();
            let saving = self.saving;
            self.saving = [0; SAVE_STEPS];
            for (row, saved) in self.saving.iter_mut().zip(saving) {
                *row = scaled(saved, kept, kept + moved);
            }
        }
    }
}

/// The households without a home after the period's rent, by their group; none where a world has no homes.
pub(crate) fn without_a_home(homes: Option<&Book>) -> BTreeMap<FinalDemandPrincipalId, u64> {
    homes
        .iter()
        .flat_map(|book| &book.groups)
        .map(|row| (row.principal, row.unhoused))
        .collect()
}

/// `count × part ÷ whole`, rounded down; the whole count where there is no whole.
fn scaled(count: u64, part: u64, whole: u64) -> u64 {
    if whole == 0 {
        return count;
    }
    let share = u128::from(count) * u128::from(part.min(whole)) / u128::from(whole);
    u64::try_from(share).unwrap_or(count)
}

impl AfterTerms {
    /// Of a group with `money` for each household and `rent` the least asked for a home, those whose pay does not
    /// carry the rent, in basis points. Pay is spread around its mean, so the share rises with the rent and falls
    /// with the money. Only wages are spread: benefits and pensions come alike to every household, so `waged`, the
    /// part of the money that is wages in basis points, is the part of the group the spread is read for.
    #[must_use]
    pub fn priced_out(&self, money: i128, rent: i128, waged: u64) -> u64 {
        if rent <= 0 {
            return 0;
        }
        if money <= 0 {
            return BPS;
        }
        let two = rent.saturating_mul(2);
        let waged = waged.min(BPS);
        let alike = if two > money { BPS - waged } else { 0 };
        let ratio = u64::try_from(two.saturating_mul(100) / money).unwrap_or(u64::MAX);
        let (mut at, mut share) = (0, 0);
        for (next, bps) in SPREAD_AT.into_iter().zip(self.spread_bps) {
            if ratio < next {
                share += bps.saturating_sub(share) * (ratio - at) / (next - at);
                break;
            }
            (at, share) = (next, bps);
        }
        alike + scaled(share, waged, BPS)
    }
}

impl Book {
    /// Of a group's tenants, those with a record of a removal: whoever has one and a home rents it.
    fn recorded_tenants(&self, group: usize) -> u64 {
        let waiting = &self.groups[group].waiting;
        waiting
            .record
            .saturating_sub(waiting.all())
            .min(self.rented(group))
    }

    /// Tenants without a record move about each landlord's homes: they leave homes of either kind and take what
    /// stands empty of either kind, as much as there is. Those with a record all live in open homes. So where the
    /// open homes went to people with a record, more come free as the others move.
    pub(super) fn tenants_move(&mut self) {
        let moves = self.terms.after.moves_bps;
        let records: Vec<(u64, u64)> = (0..self.groups.len())
            .map(|at| (self.recorded_tenants(at), self.rented(at)))
            .collect();
        let year = u64::try_from(WAIT_STEPS).unwrap_or(1) * BPS;
        for landlord in &mut self.landlords {
            landlord.settle_open();
            let empty = landlord.empty();
            let recorded: u64 = landlord
                .tenants
                .iter()
                .map(|row| {
                    let (recorded, rented) = records[row.group];
                    if rented == 0 {
                        0
                    } else {
                        scaled(row.homes, recorded, rented)
                    }
                })
                .sum();
            let clean = landlord.let_homes().saturating_sub(recorded);
            if clean == 0 || empty == 0 {
                continue;
            }
            let open = landlord.open_empty;
            let clean_open = (landlord.open_homes() - open).saturating_sub(recorded);
            let left = scaled(clean_open, moves, year);
            let taken = scaled(scaled(clean, moves, year), open, empty);
            // They stop where as large a part of the empty homes is open as of the homes they live in.
            let even = scaled(empty, clean_open, clean);
            landlord.open_empty = if left > taken {
                (open + left - taken).min(even.max(open))
            } else {
                (open + left).saturating_sub(taken).max(even.min(open))
            };
        }
    }

    /// The least asked for an empty home, or for any where none is empty; nothing where nobody lets one.
    fn least_asked(&self) -> i128 {
        let least = |empty: bool| {
            self.landlords
                .iter()
                .filter(|row| row.homes > 0 && row.asking > 0 && (!empty || row.empty() > 0))
                .map(|row| row.asking)
                .min()
        };
        least(true).or_else(|| least(false)).unwrap_or(0)
    }

    /// One period of a group's households without a home, before anybody looks: who is priced out, and how many
    /// have saved enough to look. Those who find the money again start to save.
    pub(super) fn save_for_a_home(&mut self, group: usize, purse: i128) -> Result<u64> {
        let rent = self.least_asked();
        let (after, catch_up) = (self.terms.after, self.terms.catch_up_bps);
        let share_of_money = self.terms.rent_share_bps;
        let row = &mut self.groups[group];
        let money = purse.max(0) / i128::from(row.households.max(1));
        let waged = book::share_bps(row.wages, purse)?;
        let waiting = &mut row.waiting;
        waiting.housed = 0;
        waiting.refused = 0;
        waiting.price_out(after.priced_out(money, rent, waged));
        // Two rents, out of the most of its money a tenant hands over.
        let saved = book::part_of(money, share_of_money, BPS)?;
        let two = book::times(rent, 2)?;
        let ready = if saved >= two {
            waiting.saving.iter().sum()
        } else {
            waiting.saving[SAVE_STEPS - 1]
        };
        let found = scaled(waiting.broke(), catch_up, BPS);
        // Lost work keeps a household without money here as it does where one falls behind on its rent.
        let held = self.without_money(group, purse, u128::from(found));
        let found = found.saturating_sub(held);
        let waiting = &mut self.groups[group].waiting;
        // The ones ready stand last; the rest have saved one period more.
        let saving: u64 = waiting.saving.iter().sum();
        waiting.saving = [found, saving];
        Ok(ready)
    }

    /// `ready` of the group had the money for a home, and `housed` of them found one.
    pub(super) fn found_homes(&mut self, group: usize, ready: u64, housed: u64) -> Result<()> {
        let row = &mut self.groups[group];
        row.unhoused = row
            .unhoused
            .checked_sub(housed)
            .ok_or(MaterialCircuitError::HousingInvariant)?;
        let waiting = &mut row.waiting;
        waiting.saving[SAVE_STEPS - 1] = waiting.saving[SAVE_STEPS - 1]
            .checked_sub(housed)
            .ok_or(MaterialCircuitError::HousingInvariant)?;
        waiting.leave(housed);
        waiting.housed = housed;
        waiting.refused = ready - housed;
        Ok(())
    }

    /// People took in as many households as `hours` allow: those outside first, then those in shelters.
    fn take_in(&mut self, hours: u64) {
        let mut left = hours.checked_div(self.terms.after.host_hours).unwrap_or(0);
        let outside: Vec<u64> = self.groups.iter().map(|row| row.waiting.outside).collect();
        let from_outside = book::apportion(left, &outside);
        left -= from_outside.iter().sum::<u64>();
        let shelter: Vec<u64> = self.groups.iter().map(|row| row.waiting.shelter).collect();
        let from_shelter = book::apportion(left, &shelter);
        for ((row, outside), shelter) in self.groups.iter_mut().zip(from_outside).zip(from_shelter)
        {
            row.waiting.outside -= outside;
            row.waiting.shelter -= shelter;
            row.waiting.hosted += outside + shelter;
        }
    }

    /// The period closes for those without a home: members take in people who found none in it, a period more has
    /// gone by for each, records end, `out` of each group were put out, and the shelters fill.
    pub(super) fn wait_a_period(&mut self, out: &[u64]) {
        let hours = std::mem::take(&mut self.taking_in);
        self.take_in(hours);
        let after = self.terms.after;
        for (at, out) in out.iter().enumerate() {
            let tenants = self.rented(at);
            let row = &mut self.groups[at];
            let waiting = &mut row.waiting;
            for ages in [&mut waiting.since, &mut waiting.priced_out] {
                ages.rotate_right(1);
                ages[WAIT_STEPS - 1] += ages[0];
                ages[0] = 0;
            }
            let unable = scaled(*out, waiting.priced_out_bps, BPS);
            waiting.since[0] = out - unable;
            waiting.priced_out[0] = unable;
            // One put out again has a record already; any tenant is as likely to be as another.
            let ended = waiting.record / after.record_periods.max(1);
            waiting.record -= ended;
            let homed = waiting.record.saturating_sub(waiting.all() - out);
            let again = scaled(*out, homed, tenants + out);
            waiting.record = (waiting.record + out - again).min(row.households);
        }
        self.fill_shelters();
    }

    /// Of those staying with others some must leave; they and those outside take the beds that are free, and
    /// whoever finds none is outside.
    fn fill_shelters(&mut self) {
        let after = self.terms.after;
        let seek: Vec<u64> = self
            .groups
            .iter()
            .map(|row| {
                let waiting = &row.waiting;
                waiting.outside + scaled(waiting.with_others(), after.shelter_bps, BPS)
            })
            .collect();
        let taken: u64 = self.groups.iter().map(|row| row.waiting.shelter).sum();
        let given = book::apportion(after.beds.saturating_sub(taken), &seek);
        for ((row, seek), given) in self.groups.iter_mut().zip(seek).zip(given) {
            row.waiting.shelter += given;
            row.waiting.outside = seek - given;
        }
    }

    /// `count` households without a home left the place with their group.
    pub(super) fn waiting_left(&mut self, group: usize, count: u64) {
        let waiting = &mut self.groups[group].waiting;
        let looking = count.min(waiting.looking());
        waiting.depart(looking);
        let mut left = count - looking;
        waiting.empty_places(left);
        for row in waiting.priced_out.iter_mut().rev() {
            let gone = left.min(*row);
            *row -= gone;
            left -= gone;
        }
    }
}

#[cfg(test)]
#[path = "waiting_tests.rs"]
mod tests;
