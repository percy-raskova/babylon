//! A rent strike played out on a copy of the homes' book, by the same steps that settle a real one
//! ([`Book::open`], [`Book::close`]): how many homes must hold back rent before a landlord gives way, as things
//! stand. The landlords' decisions are their own rules' to make, so the caller takes them at each period's end.

use super::book::{Book, StrikeEnd};
use crate::{AccountId, FinalDemandPrincipalId, HousingPayment, MaterialCircuitError};
use std::collections::BTreeMap;
use std::result::Result as StdResult;

/// The whole book with a rent strike called at one landlord. As things stand: every group has the money and the
/// wages of the period that closed again each period, as many people out of work and as many households.
struct Trial {
    book: Book,
    /// The landlord on strike, by its place in the book.
    at: usize,
    /// What the landlords' accounts and their tenants' strike accounts hold.
    held: BTreeMap<AccountId, i128>,
    households: BTreeMap<FinalDemandPrincipalId, u64>,
}

impl Trial {
    /// The landlord at `at` with `committee` homes in its tenants' committee, which has called a strike.
    fn call(mut book: Book, at: usize, committee: u64) -> StdResult<Self, MaterialCircuitError> {
        let landlord = book
            .landlords
            .get_mut(at)
            .ok_or(MaterialCircuitError::HousingInvariant)?;
        for row in &mut landlord.tenants {
            row.committee = 0;
        }
        landlord.organize(committee);
        landlord.call_strike();
        // Whoever stands at a door, or takes people in, in the period that closed does so no longer.
        book.door = None;
        book.taking_in = 0;
        let held = book
            .landlords
            .iter()
            .flat_map(|landlord| {
                [
                    (AccountId::Organization(landlord.account), landlord.cash),
                    (
                        AccountId::Organization(landlord.strike_account),
                        landlord.held(),
                    ),
                ]
            })
            .collect();
        let households = book
            .groups
            .iter()
            .map(|group| (group.principal, group.households))
            .collect();
        Ok(Self {
            book,
            at,
            held,
            households,
        })
    }

    /// One period: strikes are settled, rent is collected and the lenders are paid, empty homes fill and the
    /// court empties others.
    fn period(&mut self) -> StdResult<StrikeEnd, MaterialCircuitError> {
        let mut money = self.held.clone();
        for group in &self.book.groups {
            money.insert(AccountId::Household(group.principal), group.money);
        }
        let rows = self.book.open(|asked| money.get(&asked).copied())?;
        for row in &rows {
            self.pay(row)?;
        }
        let households = &self.households;
        self.book.close(|asked| households.get(&asked).copied())?;
        self.book
            .landlords
            .get(self.at)
            .map(|landlord| landlord.strike_end)
            .ok_or(MaterialCircuitError::HousingInvariant)
    }

    fn pay(&mut self, row: &HousingPayment) -> StdResult<(), MaterialCircuitError> {
        let amount = row.amount.micro_units();
        for (account, change) in [(row.payer, -amount), (row.payee, amount)] {
            if let Some(held) = self.held.get_mut(&account) {
                *held = held
                    .checked_add(change)
                    .ok_or(MaterialCircuitError::Arithmetic)?;
            }
        }
        Ok(())
    }
}

impl Book {
    /// Whether a rent strike the tenants of the landlord at `at` call now, `committee` homes strong, ends with the
    /// landlord giving way. The book is the period's as it closed; `decide` takes every landlord's decisions at a
    /// period's end, this one's first.
    ///
    /// # Errors
    /// The book's own refusals and the rules'.
    pub fn strike_wins<E: From<MaterialCircuitError>>(
        &self,
        at: usize,
        committee: u64,
        decide: &mut impl FnMut(&mut Self) -> StdResult<(), E>,
    ) -> StdResult<bool, E> {
        let mut book = self.clone();
        decide(&mut book)?;
        let mut trial = Trial::call(book, at, committee)?;
        // The court ends every strike the landlord has not, one period after the last it lets stand.
        for _ in 0..=self.terms.court_periods {
            match trial.period()? {
                StrikeEnd::Won => return Ok(true),
                StrikeEnd::Lost | StrikeEnd::Ended => return Ok(false),
                StrikeEnd::None => {}
            }
            decide(&mut trial.book)?;
        }
        Ok(false)
    }

    /// The smallest tenants' committee whose strike the landlord at `at` gives way to as things stand; none where
    /// all its tenants together would lose. More homes never do worse, so the search halves.
    ///
    /// # Errors
    /// As [`Self::strike_wins`].
    pub fn committee_that_wins<E: From<MaterialCircuitError>>(
        &self,
        at: usize,
        decide: &mut impl FnMut(&mut Self) -> StdResult<(), E>,
    ) -> StdResult<Option<u64>, E> {
        let Some(landlord) = self.landlords.get(at) else {
            return Ok(None);
        };
        let (mut loses, mut wins) = (0, landlord.let_homes());
        if wins == 0 || !self.strike_wins(at, wins, decide)? {
            return Ok(None);
        }
        while wins - loses > 1 {
            let middle = loses + (wins - loses) / 2;
            if self.strike_wins(at, middle, decide)? {
                wins = middle;
            } else {
                loses = middle;
            }
        }
        Ok(Some(wins))
    }
}

#[cfg(test)]
#[path = "strike_trial_tests.rs"]
mod tests;
