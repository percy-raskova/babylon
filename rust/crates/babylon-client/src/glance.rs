//! The bar at the foot of the window: what the player picked, with one number of it from each screen (ADR570).
//!
//! Every screen shows the same turn, so what is picked on one is on all of them. The bar names it and stands under
//! every workspace. A press on a number goes to its screen, at the same thing.
//!
//! `owner` brings the company a picked plant belongs to, with that company's plants and its owners. `reading` makes the
//! words out of what the screens themselves have read, with no system in it, and `region` makes those of a region
//! abroad. `bar` lays the bar and takes the presses. `named` makes a name on any page pick what it names.

mod bar;
pub(crate) mod named;
mod owner;
mod reading;
mod region;

pub use bar::GlancePlugin;
pub(crate) use bar::{HIGH, RISE};
#[cfg(test)]
pub(crate) use owner::Company;
pub(crate) use owner::{line, Known, Owner, Whose};
