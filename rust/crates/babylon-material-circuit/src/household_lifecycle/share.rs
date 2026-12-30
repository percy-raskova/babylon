//! How many of each place's people work or look for work, as its people grow up, retire and die (ADR476).
use super::model::{HouseholdLifecycleBook, HouseholdLifecycleReceipt, Result, INVALID};
use crate::{FinalDemandPrincipal, FinalDemandPrincipalId, MaterialCircuitError};
use babylon_kernel::economic_location::EconomicLocation;
use std::collections::BTreeMap;

const ARITHMETIC: MaterialCircuitError = MaterialCircuitError::Arithmetic;

/// The part of a place's people aged 18 to 64 who work or look for work, as the book opens with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkforceShare {
    /// At work or looking for work, over the place's accounts that have a workforce.
    pub people: u64,
    /// The people aged 18 to 64 of the same accounts.
    pub adults: u64,
}

impl WorkforceShare {
    /// The opening's part of `adults`, to the nearest person.
    fn of(self, adults: u64) -> Result<u64> {
        if self.adults == 0 {
            // A place that opened with nobody of that age has no share to follow.
            return Ok(self.people);
        }
        nearest(self.people, adults, self.adults)
    }
}

/// `people` times `part` over `whole`, to the nearest person.
fn nearest(people: u64, part: u64, whole: u64) -> Result<u64> {
    let product = u128::from(people) * u128::from(part) + u128::from(whole / 2);
    u64::try_from(product / u128::from(whole)).map_err(|_| ARITHMETIC)
}

/// The people of one account that a place's share follows, as they would be if nobody were ever taken to jail: whoever
/// is taken leaves the workforce, and whoever comes home joins it, one by one and not by this share (ADR493).
///
/// The game keeps the live workforce in one place, on the graph. This says only who joins it and leaves it at a close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkforceAccount {
    pub place: EconomicLocation,
    /// At work or looking for work.
    pub people: u64,
    /// Aged 18 to 64.
    pub adults: u64,
    /// The same two before the last close.
    pub(crate) before: [u64; 2],
}

impl WorkforceAccount {
    /// The adults that a closed period's birthdays and deaths leave of `adults`.
    fn after(adults: u64, row: &HouseholdLifecycleReceipt) -> Option<u64> {
        let came = adults.checked_add(row.reached_18)?;
        // Someone who came home from a prison they were in as the game opened was never in the count.
        Some(came.saturating_sub(gone(row)?))
    }

    /// Whether `row` is what brought the account here.
    #[must_use]
    pub fn follows(&self, row: &HouseholdLifecycleReceipt) -> bool {
        let [people, adults] = self.before;
        Self::after(adults, row) == Some(self.adults)
            && people
                .checked_sub(row.workforce_left)
                .and_then(|people| people.checked_add(row.workforce_joined))
                == Some(self.people)
    }
}

/// The people aged 18 to 64 whom a period's deaths and birthdays take out of that age.
fn gone(row: &HouseholdLifecycleReceipt) -> Option<u64> {
    row.deaths.age_18_64.checked_add(row.reached_65)
}

/// The places whose workforce follows their people, and the accounts it is counted by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Workforce {
    pub(crate) places: BTreeMap<EconomicLocation, WorkforceShare>,
    pub(crate) accounts: BTreeMap<FinalDemandPrincipalId, WorkforceAccount>,
}

impl Workforce {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.accounts.is_empty()
    }

    #[must_use]
    pub fn account(&self, id: FinalDemandPrincipalId) -> Option<&WorkforceAccount> {
        self.accounts.get(&id)
    }

    /// Follow every place through the period of `rows`, and write on them who joins the workforce and who leaves it.
    ///
    /// In each account the part of those who died or turned 65 leaves that its people at work or looking are of its
    /// adults. In each place as many join as bring the workforce to the opening's share of the adults there. They are
    /// shared over its accounts by the people who turned 18, so that someone who grows up in a home without a wage
    /// looks for work as often as anybody else in the place.
    pub(super) fn follow(&mut self, rows: &mut [HouseholdLifecycleReceipt]) -> Result<()> {
        let mut by_place = BTreeMap::<_, Vec<&mut HouseholdLifecycleReceipt>>::new();
        for row in rows {
            if let Some(account) = self.accounts.get(&row.principal_id) {
                by_place.entry(account.place).or_default().push(row);
            }
        }
        for (place, rows) in &mut by_place {
            let share = *self.places.get(place).ok_or(INVALID)?;
            self.follow_place(share, rows)?;
        }
        Ok(())
    }

    fn follow_place(
        &mut self,
        share: WorkforceShare,
        rows: &mut [&mut HouseholdLifecycleReceipt],
    ) -> Result<()> {
        let mut staying = Vec::with_capacity(rows.len());
        let mut room = Vec::with_capacity(rows.len());
        let mut adults = 0_u64;
        for row in &mut *rows {
            let account = self.accounts.get_mut(&row.principal_id).ok_or(INVALID)?;
            account.before = [account.people, account.adults];
            let gone = gone(row).ok_or(ARITHMETIC)?.min(account.adults);
            if account.adults > 0 {
                row.workforce_left =
                    nearest(account.people, gone, account.adults)?.min(account.people);
            }
            account.adults = WorkforceAccount::after(account.adults, row).ok_or(ARITHMETIC)?;
            adults = adults.checked_add(account.adults).ok_or(ARITHMETIC)?;
            let stays = account.people - row.workforce_left;
            let eligible = account
                .adults
                .checked_add(row.closing.age_16_17)
                .and_then(|people| people.checked_add(row.closing.age_65_plus))
                .ok_or(ARITHMETIC)?;
            staying.push(stays);
            room.push(eligible.saturating_sub(stays));
        }
        let sum = |people: &[u64]| {
            people
                .iter()
                .try_fold(0_u64, |sum, people| sum.checked_add(*people))
                .ok_or(ARITHMETIC)
        };
        let (target, stays) = (share.of(adults)?, sum(&staying)?);
        let dealt = |shares: std::result::Result<Vec<u64>, _>| shares.map_err(|_| ARITHMETIC);
        let young: Vec<u64> = rows.iter().map(|row| row.reached_18).collect();
        // Where the place has fewer to spare than its share asks for, the next close makes it up.
        let joining = target.saturating_sub(stays).min(sum(&room)?);
        let joined = dealt(crate::staffing::capped_shares(joining, &young, &room))?;
        let more = dealt(crate::staffing::proportional_shares(
            stays.saturating_sub(target),
            &staying,
        ))?;
        for (row, (joined, more)) in rows.iter_mut().zip(joined.into_iter().zip(more)) {
            row.workforce_joined = joined;
            row.workforce_left += more;
            let account = self.accounts.get_mut(&row.principal_id).ok_or(INVALID)?;
            account.people = account.people - row.workforce_left + joined;
        }
        Ok(())
    }
}

impl HouseholdLifecycleBook {
    /// The workforce of `people`, by account and its place, follows the people of each place from here on.
    ///
    /// # Errors
    /// Refuses an account that the book does not hold or that stands twice, and more people at work or looking than
    /// are 16 or older.
    pub fn with_workforce(
        mut self,
        people: impl IntoIterator<Item = (FinalDemandPrincipalId, EconomicLocation, u64)>,
    ) -> Result<Self> {
        for (id, place, people) in people {
            let ages = self.position(id).ok_or(INVALID)?.ages;
            if people > ages.eligible()? {
                return Err(INVALID);
            }
            let adults = ages.age_18_64;
            let share = self.workforce.places.entry(place).or_default();
            share.people = share.people.checked_add(people).ok_or(ARITHMETIC)?;
            share.adults = share.adults.checked_add(adults).ok_or(ARITHMETIC)?;
            let account = WorkforceAccount {
                place,
                people,
                adults,
                before: [people, adults],
            };
            if self.workforce.accounts.insert(id, account).is_some() {
                return Err(INVALID);
            }
        }
        Ok(self)
    }

    /// Every account is one of the book's, stands in the place it lives in and follows that place's share, and every
    /// share has an account.
    pub(crate) fn validate_workforce(&self, homes: &[FinalDemandPrincipal]) -> Result<()> {
        let homes: BTreeMap<_, _> = homes.iter().map(|home| (home.id, home.location)).collect();
        let mut places = self.workforce.places.clone();
        for (id, account) in &self.workforce.accounts {
            if self.position(*id).is_none()
                || homes.get(id) != Some(&account.place)
                || !self.workforce.places.contains_key(&account.place)
            {
                return Err(INVALID);
            }
            places.remove(&account.place);
        }
        if places.is_empty() {
            Ok(())
        } else {
            Err(INVALID)
        }
    }
}
