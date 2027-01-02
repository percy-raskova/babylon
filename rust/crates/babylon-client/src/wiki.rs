//! The in-game wiki: Archive pages composed of typed cards (ADR352).
//!
//! Wiki pages extend the Archive page model. The page header is the retained
//! Archive dossier for the subject, and the body is an ordered list of cards
//! that read the live game database through the existing reader capabilities.
//! In play every read runs through the known-only capability; the full view
//! exists only in observer mode, and the page states which view it shows.

pub mod background;
pub mod card;
pub mod cards;
mod names;
pub mod nav;
pub mod page;
pub mod registry;
pub mod template;
pub mod workplace;
