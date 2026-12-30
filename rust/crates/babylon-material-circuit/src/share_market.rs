//! The share market: what each company would fetch, worked out at every close from the profit it makes.

mod book;
mod close;
mod model;
mod plants;
mod price;
#[cfg(test)]
mod price_tests;

pub(crate) use close::close;
pub(crate) use model::{validate, validate_terms};

pub use model::{
    PlantHeldAbroad, PlantsAbroad, ShareLine, ShareLineId, ShareMarket, ShareMarketTerms,
    YearlyPace, INDEX_AT_OPENING, MARKET_YEAR_PERIODS,
};
pub use plants::{line_plants, price_over_plants, LinePlant};
pub use price::{index_members, index_points, moved_by, ShareMove, ShareMoveCause, ShareMoveParts};
