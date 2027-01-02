//! The money and the work of the whole country, on two maps over each other (ADR524).
//!
//! `reading` holds the numbers of one committed period and sums them; `read` brings them from the
//! save. `rivers` finds the way that the money of two places goes on the map. `picture` turns a
//! reading into the parts and the names to draw, for the country, and `close` for one place: both
//! are plain arithmetic. `land` lays counties out as a sheet, `ink` holds the parts a picture is
//! made of, `scene` draws, `names` sets the names where no two cover each other, and `plugin`
//! holds the keys and the entry.
//!
//! The map of what shares sell for joins above these two once the game has a market for them.
//! Wages that cross from one place to another have a river of their own as soon as people work in
//! another place than they live in.

mod close;
mod ink;
mod land;
mod names;
mod picture;
mod plugin;
mod read;
mod reading;
mod rivers;
mod scene;

pub use plugin::CirculationPlugin;
pub(crate) use plugin::{CirculationCommand, OPEN_LABEL};
/// Test support: the payments of a small country.
#[cfg(test)]
pub(crate) use reading::support;
pub(crate) use reading::WithRegion;
pub(crate) use scene::Near;
