//! The forecast of a call at each workplace where the organization may call (ADR349 R5 to R7).
//!
//! The forecast is a reading. It writes nothing the register keeps, and the weighings never read
//! it. It runs the weighings' own code (`babylon_material_circuit::forecast_strike`) on the
//! register as the period opens and on two things only the period that closed shows: the hours
//! each workplace's waged people worked, on which a call put now fixes its ask, and each household
//! group's workers as the next period opens, from which a member share's hours are read. The
//! register keeps neither, so the forecast is read from the register and the receipts of the
//! period it closed, and from nothing else.
use std::collections::BTreeMap;

use babylon_material_circuit::{
    AskForecast, ForecastReading, LaborCompensation, SiteForecast, SiteId, UnitId,
};
use babylon_practice_contract::{
    OrganizerStrikeAskForecast, OrganizerStrikeForecast, OrganizerStrikeTerms,
    ORGANIZER_MAX_ASKED_STEPS,
};

use super::pay_fight::{self, GroupWorkers};
use super::{MaterialTickReceipts, MaterialWorldError, MaterialWorldRegister};

/// What a forecast reads of the period that closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrikeForecastReceipts {
    /// The period closed.
    period: u64,
    /// The hours the waged people of each workplace and unit worked in it.
    hours_worked: BTreeMap<(SiteId, UnitId), u64>,
    /// Each household group's workers at each workplace as the next period opens.
    workers: Vec<GroupWorkers>,
}

impl StrikeForecastReceipts {
    /// What a forecast reads of the period `receipts` closed.
    ///
    /// # Errors
    /// `Arithmetic` where a workplace's hours pass `u64`.
    pub fn of(receipts: &MaterialTickReceipts) -> Result<Self, MaterialWorldError> {
        let mut hours_worked: BTreeMap<(SiteId, UnitId), u64> = BTreeMap::new();
        for row in receipts
            .member_labor_use
            .iter()
            .filter(|row| matches!(row.compensation, LaborCompensation::Wage(_)))
        {
            let hours = hours_worked.entry((row.site_id, row.unit_id)).or_insert(0);
            *hours = hours
                .checked_add(row.attended_hours)
                .ok_or(MaterialWorldError::Arithmetic)?;
        }
        Ok(Self {
            period: receipts.resolve_tick,
            hours_worked,
            workers: receipts
                .staffing_members
                .iter()
                .map(GroupWorkers::of)
                .collect(),
        })
    }

    /// The period closed.
    #[must_use]
    pub const fn period(&self) -> u64 {
        self.period
    }
}

/// The forecast of a call put now at each workplace where the organization may call, its own
/// first (ADR349 R5): none where the campaign does not weigh the pay fight or offers no call,
/// where `receipts` are not of the period the register completed, and at a workplace where
/// nobody is paid a wage. The forecast is read only at those workplaces: there its members' pay
/// is what they are paid, and the employer's take is what a union reads (R6).
///
/// # Errors
/// The refusals of the weighings' code (`PayFight`), and `Arithmetic` where a figure passes the
/// view's range.
pub fn strike_forecasts(
    register: &MaterialWorldRegister,
    receipts: &StrikeForecastReceipts,
) -> Result<Vec<OrganizerStrikeForecast>, MaterialWorldError> {
    let (Some(config), Some(state), Some(section)) = (
        register.organizer_config(),
        register.organizer_state(),
        register.pay_fight(),
    ) else {
        return Ok(Vec::new());
    };
    if receipts.period != register.completed_tick() {
        return Ok(Vec::new());
    }
    let shares = pay_fight::member_shares(config, state, register.state(), &receipts.workers)?;
    let mut forecasts = Vec::new();
    for terms in babylon_practice_contract::strike_workplaces(config, state) {
        let (site_id, unit_id) = (
            SiteId::from_bytes(terms.site_id),
            UnitId::from_bytes(terms.unit_id),
        );
        let fund = pay_fight::fund_at(config, state, terms);
        let forecast = babylon_material_circuit::forecast_strike(
            &ForecastReading {
                book: section.book(),
                state: register.state(),
                site_id,
                unit_id,
                hours_worked: receipts
                    .hours_worked
                    .get(&(site_id, unit_id))
                    .copied()
                    .unwrap_or(0),
                fund: fund.as_ref(),
                shares: &shares,
            },
            1..=ORGANIZER_MAX_ASKED_STEPS,
        )
        .map_err(MaterialWorldError::PayFight)?;
        if let Some(forecast) = forecast {
            forecasts.push(disclosed(terms, &forecast)?);
        }
    }
    Ok(forecasts)
}

fn count(periods: u64) -> Result<u32, MaterialWorldError> {
    u32::try_from(periods).map_err(|_| MaterialWorldError::Arithmetic)
}

/// The forecast at one workplace as the organizer's view carries it.
fn disclosed(
    workplace: OrganizerStrikeTerms,
    forecast: &SiteForecast,
) -> Result<OrganizerStrikeForecast, MaterialWorldError> {
    Ok(OrganizerStrikeForecast {
        workplace,
        rate_micros_per_hour: forecast.rate.micro_units(),
        hours: forecast.hours,
        strikers_pay_micros: forecast.strikers_pay.micro_units(),
        lost_profit_micros: forecast.lost_profit.micro_units(),
        unstruck_periods: count(forecast.unstruck_periods)?,
        employer_count_micros: forecast.employer_count.micro_units(),
        asks: forecast
            .asks
            .iter()
            .map(ask)
            .collect::<Result<Vec<_>, _>>()?,
    })
}

fn ask(row: &AskForecast) -> Result<OrganizerStrikeAskForecast, MaterialWorldError> {
    Ok(OrganizerStrikeAskForecast {
        asked_steps: row.asked_steps,
        year_of_ask_micros: row.year_of_ask.micro_units(),
        periods_needed: row.periods_needed.map(count).transpose()?,
        out_without_fund: count(row.out_without_fund)?,
        out_with_fund: count(row.out_with_fund)?,
        wins_after: row.wins_after.map(count).transpose()?,
    })
}
