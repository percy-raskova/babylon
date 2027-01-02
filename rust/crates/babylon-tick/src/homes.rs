//! Homes on the game's graph (ADR430 and ADR431, carrying out ADR315): landlords and tenants, rent and evictions
//! ([`step`]), the homes people own with the loans on them ([`loans`]), and the households without one
//! ([`waiting`], ADR432).

pub mod loans;
pub mod step;
pub mod waiting;

pub use loans::{
    EARNS, EQUITY, EQUITY_BEFORE, HOME_LOAN, HOME_MARKET, LATE, LOAN_COUNTS, LOAN_MONEY,
    MARKET_COUNTS, PRICE, REDEEMING, STAKE_COUNTS, WORTH,
};
pub use step::*;
pub use waiting::{AFTER_COUNTS, IN_SHELTERS, LOOKING, OUTSIDE, PRICED_OUT, SPREAD, WAIT_COUNTS};
