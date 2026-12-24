//! The tendency of the rate of profit to fall (Capital III, part 3), measured in hours of labour on the
//! game's own tick. Read, never imposed: the reading changes nothing and no rule reads it.
//!
//! Every figure is micro-hours from the recorded-labor ledger. The stock that exists at the opening is valued
//! once at the hours its catalog recipe takes (`RecipeHours`); from then on the ledger carries every hour, and
//! a second book that starts the opening at zero hours says how much of each figure still rests on that
//! estimate. Money appears only to share the hours that came back to the workers through their wages out to
//! the sites that paid them.

mod composition;
mod period_orders;
mod reading;
mod recipe_hours;

pub use composition::{HoursComposition, SiteKind, PARTS_PER_MILLION};
pub use reading::{PeriodRecords, ProfitRateError, ProfitRatePeriod, ProfitRateReading, SiteRow};
pub use recipe_hours::{GoodKey, RecipeHours, RecipeHoursError, Unvalued, MAX_ROUNDS};
