//! The number a new game's dice are rolled from.
//!
//! A game started from the title picks its own, so no two are alike. A player may type one in the settings to play a
//! game again: the same number and the same orders give the same game. The games to watch keep the fixed number, since
//! they are there to be compared, and so does a game that the launcher or a test starts without naming one.

use babylon_persistence::runtime_session::RuntimeSessionPreset;
use bevy::prelude::*;
use uuid::Uuid;

/// The most digits a player types: what a person can read out and type again.
const DIGITS: u32 = 9;
/// The smallest number a game picks for itself, and how many there are: every one has six digits.
const SMALLEST: u128 = 100_000;
const NUMBERS: u128 = 900_000;

/// The number the player typed for the next new game, if any.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NextDice(Option<u32>);

impl NextDice {
    /// Adds the digits of `text` to the end, and whether it took any.
    pub(crate) fn type_digits(&mut self, text: &str) -> bool {
        let limit = 10_u32.pow(DIGITS);
        let mut took = false;
        for digit in text.chars().filter_map(|letter| letter.to_digit(10)) {
            let next = self
                .0
                .unwrap_or(0)
                .checked_mul(10)
                .and_then(|number| number.checked_add(digit))
                .filter(|number| *number < limit);
            if next.is_some() {
                self.0 = next;
                took = true;
            }
        }
        took
    }

    /// Takes the last digit off. With none left, the game picks its own again.
    pub(crate) const fn rub_out(&mut self) {
        self.0 = match self.0 {
            Some(number) if number >= 10 => Some(number / 10),
            _ => None,
        };
    }

    /// Lets the next game pick its own.
    pub(crate) const fn clear(&mut self) {
        self.0 = None;
    }

    /// The setting's value, in words where the player typed none.
    pub(crate) fn words(self) -> String {
        self.0.map_or_else(
            || "Picked for you. Type a number to choose".to_owned(),
            |number| number.to_string(),
        )
    }
}

/// Whether a game of `preset` rolls its own dice: the two games a player plays.
const fn rolls_its_own(preset: RuntimeSessionPreset) -> bool {
    matches!(
        preset,
        RuntimeSessionPreset::NationalWorld | RuntimeSessionPreset::OrganizeInWayne
    )
}

/// The number a game of `preset` started from the menu is given: what the player typed, or a fresh one. None keeps the
/// fixed number.
pub(crate) fn for_new_game(preset: RuntimeSessionPreset, next: Option<&NextDice>) -> Option<i64> {
    rolls_its_own(preset).then(|| next.and_then(|next| next.0).map_or_else(fresh, i64::from))
}

fn fresh() -> i64 {
    let number = SMALLEST + Uuid::new_v4().as_u128() % NUMBERS;
    // Six digits always fit.
    i64::try_from(number).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn each_game_picks_its_own_number_of_six_digits() {
        let picked: BTreeSet<i64> = (0..50)
            .map(|_| {
                for_new_game(
                    RuntimeSessionPreset::NationalWorld,
                    Some(&NextDice::default()),
                )
                .expect("a game to play rolls its own dice")
            })
            .collect();
        assert!(picked.len() > 40, "fifty games hardly ever share a number");
        assert!(picked
            .iter()
            .all(|number| (100_000..1_000_000).contains(number)));
    }

    #[test]
    fn a_typed_number_is_the_one_the_game_gets() {
        let mut next = NextDice::default();
        assert!(next.type_digits("4a8 2"));
        assert!(!next.type_digits("x"), "a letter is no digit");
        assert_eq!(next.words(), "482");
        assert_eq!(
            for_new_game(RuntimeSessionPreset::OrganizeInWayne, Some(&next)),
            Some(482)
        );
        next.type_digits("9139999");
        assert_eq!(next.words(), "482913999", "nine digits and no more");
        for _ in 0..8 {
            next.rub_out();
        }
        assert_eq!(next.words(), "4");
        next.rub_out();
        assert_eq!(next, NextDice::default());
    }

    #[test]
    fn the_games_to_watch_keep_the_fixed_number_so_that_they_compare() {
        let mut next = NextDice::default();
        next.type_digits("482");
        for preset in [
            RuntimeSessionPreset::Standard,
            RuntimeSessionPreset::Delayed,
            RuntimeSessionPreset::NationalEconomy,
            RuntimeSessionPreset::StatewideBaseline,
        ] {
            assert_eq!(for_new_game(preset, Some(&next)), None);
        }
    }
}
