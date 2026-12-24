//! The rules of the card table, on made-up numbers.
//!
//! One game is six groups of households, nine ties between them, a hand of cards, and two other
//! sides that each show their next step a turn ahead. It is a bench for the feel of a turn, and
//! not a model of a place: no figure here is read from a campaign, and no campaign reads one of
//! these. `README.md` beside this crate says which real number replaces each made-up one.
//!
//! - **Counted, never rolled.** Where a group stands is a count ([`Board::pull`]). Chance decides
//!   the draw, what the other side picks, and whether a fight is won.
//! - **Seeded.** Each use of chance has a stream of its own ([`Dice`]), so a choice made in one
//!   place never moves the dice of another. The same seed and the same choices give one game.
//! - **Shown, not told twice.** Each change leaves an [`Event`] with the board as it stood then.
//!   A screen plays the events back and works nothing out by itself.

mod board;
pub mod bots;
mod cards;
mod dice;
mod game;
mod origins;
mod other_side;
mod situations;

pub use board::{
    Board, Facing, Group, GroupState, Pull, Stand, TieId, TieKind, Tied, MEMBER_CAP, PAY_CAP,
    PROGRAM_CAP, RECRUIT_CAP,
};
pub use cards::{Act, Aim, CardId, Cost, Target, Weighs};
pub use dice::{Dice, Stream};
pub use game::{
    Card, End, Ending, Event, EventKind, Game, Hand, Move, Mover, Numbers, Played, Setup, Source,
};
pub use origins::Origin;
pub use other_side::{CalledOff, FashStep, Plan, StateStep};
pub use situations::{Sit, Situation, Subject};
