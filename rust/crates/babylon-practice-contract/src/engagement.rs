//! Contact: the movement's combat, a card duel fought inside the OODA loop.
//!
//! A table is three lanes (Street, Word, Eyes) and three rounds (Approach, Contact, Break). The
//! movement seals a hand from its deck before the act; the State draws its hand from its own deck
//! and plays by recorded dice (ADR329), with waiting always open. Decks are never bought: the
//! movement's is its organizing layer, the State's is its forces and its file. The whole duel is a
//! pure function of the period's dice key, the sealed hand and the movement's plays, so the
//! client's live table and the tick's replay agree byte for byte.

mod card;
mod deck;
mod duel;

pub use card::*;
pub use deck::*;
pub use duel::*;
