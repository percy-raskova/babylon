//! The tendency of the rate of profit to fall (Capital III, part 3), measured in hours of labour on the
//! game's own tick. Read, never imposed: no rule is given a rate to reach. The live game reads the same hours
//! each period for the player (`crate::capital_reading`), from the class layer's ledger, which carries the same book.
//!
//! Every figure is micro-hours from the recorded-labor ledger. The stock that exists at the opening is valued
//! once at the hours its catalog recipe takes (`RecipeHours`); from then on the ledger carries every hour, and
//! a second book that starts the opening at zero hours says how much of each figure still rests on that
//! estimate. Money appears only to share the hours that came back to the workers through their wages out to
//! the sites that paid them.

mod composition;
mod reading;
mod recipe_hours;

pub(crate) use reading::{flows, held, share_out, wages_by_site};
pub(crate) use recipe_hours::Holders;

pub use composition::{HoursComposition, SiteKind, PARTS_PER_MILLION};
pub use reading::{PeriodRecords, ProfitRateError, ProfitRatePeriod, ProfitRateReading, SiteRow};
pub use recipe_hours::{GoodKey, RecipeHours, RecipeHoursError, Unvalued, MAX_ROUNDS};
