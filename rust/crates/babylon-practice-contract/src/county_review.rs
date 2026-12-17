//! The County Review kernel: exact splits, the household roster, places, the session, the
//! preview, the fogged projection and the codec.
//!
//! Pure counting rules. No engine types, no floating point and no identifier
//! settles a tie. Appendix D of the County Review design is the source of every
//! split.

mod away;
mod codec;
mod decimal;
mod government;
mod place;
mod preview;
mod projection;
mod roster;
mod session;
mod split;
mod types;

pub use codec::*;
pub use government::{
    county_count_events, county_nominee_events, county_primary_events, county_seating_events,
    incumbents_filing_events, CountyCount, CountyGovernment, CountyGovernmentTerms, CountyPrimary,
    IncumbentsFiling, COUNTY_CANDIDACY_FILED, COUNTY_COUNT, COUNTY_NOMINEE, COUNTY_NOMINEES,
    COUNTY_PRIMARY, COUNTY_PRIMARY_COUNTED, COUNTY_SEATING, COUNTY_SEAT_COUNTED, COUNTY_SEAT_TAKEN,
    COUNTY_SEAT_UNOPPOSED, INCUMBENTS_FILING_HOURS,
};
pub use place::*;
pub use preview::*;
pub use projection::*;
pub use roster::*;
pub use session::*;
pub use split::*;
pub use types::*;
