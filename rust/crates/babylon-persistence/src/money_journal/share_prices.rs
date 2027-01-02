//! What each line of the share market cost at a close, what moved its price, and what those shares cost over the
//! places where the plants stand (D261225-every-company-has-a-share-price).
//!
//! The turn that closes a period works the rows out from the market that the close left, the workplaces' books and
//! the hours that crews withheld. The rows are kept for good, so a price can be followed over the whole game.
mod company;
mod read;
mod records;
mod store;
#[cfg(test)]
mod tests;

pub use company::{CompanyOwners, CompanyPlant};
pub use read::{
    CompanyTurn, PlaceShares, ShareIndex, ShareLineKind, ShareMarketReading, ShareMoved,
    ShareQuote, Walkout,
};
pub use records::ShareReason;
pub(super) use records::ShareRecords;
pub(super) use store::publish;
