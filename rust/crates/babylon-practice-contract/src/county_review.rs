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
mod law;
mod place;
mod preview;
mod projection;
mod roster;
mod session;
mod split;
mod types;

pub(crate) use away::place_with_homes;
pub use codec::*;
pub use government::{
    county_count_events, county_nominee_events, county_primary_events, county_seating_events,
    incumbents_filing_events, CountyCount, CountyGovernment, CountyGovernmentTerms, CountyPrimary,
    IncumbentsFiling, COUNTY_CANDIDACY_FILED, COUNTY_COUNT, COUNTY_NOMINEE, COUNTY_NOMINEES,
    COUNTY_PRIMARY, COUNTY_PRIMARY_COUNTED, COUNTY_SEATING, COUNTY_SEAT_COUNTED, COUNTY_SEAT_TAKEN,
    COUNTY_SEAT_UNOPPOSED, INCUMBENTS_FILING_HOURS,
};
pub use law::{
    county_law_events, county_motion_events, county_motion_lapsed_events, county_roll_call_events,
    CountyLapsedMotion, CountyLaw, CountyMotion, CountyRollCall, LapseReason, COUNTY_BILL_FAILED,
    COUNTY_BILL_PASSED, COUNTY_LAW_ENACTED, COUNTY_LAW_IN_FORCE, COUNTY_LAW_PREEMPTED,
    COUNTY_MOTION, COUNTY_MOTION_LAPSED, COUNTY_ROLL_CALL, COUNTY_ROLL_CALL_VOTE, COUNTY_VETO,
    COUNTY_VETO_OVERRIDDEN,
};
pub use place::*;
pub use preview::*;
pub use projection::*;
pub use roster::*;
pub use session::*;
pub use split::*;
pub use types::*;
