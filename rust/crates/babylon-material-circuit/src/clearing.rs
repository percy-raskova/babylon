//! The price of a short market.
//!
//! When what a seller's buyers can pay for at the posted price exceeds what is on offer, the price
//! rises to the first level at which the two are equal, every buyer pays that price, and the seller
//! keeps the difference. The rule is one pure function over exact integers.

pub(crate) mod budget;
pub(crate) mod hands;
mod ladder;
mod limit;
mod rule;
mod supply;
mod table;

pub(crate) use budget::OneHousehold;
pub(crate) use ladder::one_rung;
pub use ladder::{clear_ladder_market, BidRung, LadderBid, LadderOutcome};
#[cfg(test)]
pub(crate) use limit::tests as limit_fixture;
pub(crate) use limit::{limit_price, LimitIndex};
pub use rule::{
    clear_market, MarketBid, MarketClearingPolicy, MarketOutcome, MERCHANTS_PLAN_ROOM_PPM,
};
pub(crate) use supply::{sale_commitments, Offer};
pub(crate) use table::{FirstRow, MarketTable};
pub use table::{MarketClearingReceipt, MarketMoment};
