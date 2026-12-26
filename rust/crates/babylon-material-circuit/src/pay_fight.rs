//! The weighings of the pay fight (ADR323, PF5 and PF7): each household with people at a struck workplace, and each
//! employer of one, decides from its own accounts. They are decisions between periods, outside the close: a
//! decision becomes an order of the next period (PF1, PF2) and the close applies it. Nothing in the close calls
//! this module.

mod between_periods;
mod book_codec;
mod forecast;
mod weighings;
#[cfg(test)]
mod weighings_tests;

pub use between_periods::{
    weigh, Ask, Employer, Employers, GaveWay, HouseholdDecision, MemberDues, MemberShare,
    PayFightAsked, PayFightBook, PayFightReading, PayFightWeighings, Refused, StrikeCall,
    StrikeFund, Weighed, MEMBER_DUES_BPS, STOPPAGE_SHARE_BPS,
};
pub use book_codec::PAY_FIGHT_BOOK_DOMAIN;
pub use forecast::{
    forecast, organizable_workplace, organizable_workplaces, wage_paying_workplaces,
    waged_workplaces, AskForecast, DeciderForecast, ForecastReading, PeriodForecast, SiteForecast,
    WorkplaceRow,
};
pub use weighings::{
    employer_gives_way, household_stops, national_pay_step, sold_from_stock, struck_period_cost,
    waged_part_of_cost, year_of_ask, GoesWithout, HouseholdWeighing, PayFightError, StockCover,
    Stoppage, NATIONAL_PAY_STEP_BPS, YEAR_PERIODS,
};
