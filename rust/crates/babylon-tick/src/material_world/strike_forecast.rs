//! The forecast of a call at each workplace where the organization may call (ADR349 R5 to R7), and
//! at each other workplace of its county the campaign captured (ADR360 R7).
//!
//! The forecast is a reading. It writes nothing the register keeps, and the weighings never read
//! it. It runs the weighings' own code (`babylon_material_circuit::forecast_strike`) on the
//! register as the period opens, whose pay fight book and rolls hold the hours a call put now fixes its
//! ask on (the mean over the last unstruck periods, PF7 as ADR349 R11 and R14 amend it), and on two things only the period that closed shows: each
//! household group's workers as the next period opens, from which a member share's hours are read, and
//! the wear of each workplace's machines with what its finished goods cover of its sales. The register does not keep those, so the forecast is read from the register and the receipts of
//! the period it closed, and from nothing else.
use std::collections::BTreeSet;

use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AskForecast, CircuitAccounting, DeciderForecast, ForecastReading, PeriodForecast, SiteForecast,
    SiteId, StockCover, UnitId,
};
use babylon_practice_contract::{
    MemberRole, OrganizerCadreJob, OrganizerConfig, OrganizerState, OrganizerStrikeAskForecast,
    OrganizerStrikeDeciderForecast, OrganizerStrikeForecast, OrganizerStrikePeriodForecast,
    OrganizerStrikeTerms, ORGANIZER_MAX_ASKED_STEPS,
};

use super::pay_fight::{self, GroupWorkers};
use super::{MaterialTickReceipts, MaterialWorldError, MaterialWorldRegister};

/// What a forecast reads of the period that closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrikeForecastReceipts {
    /// The period closed.
    period: u64,
    /// Each household group's workers at each workplace as the next period opens.
    workers: Result<Vec<GroupWorkers>, MaterialWorldError>,
    /// The wear of each workplace's machines in the period (ADR406).
    wear: Vec<(SiteId, Currency)>,
    /// What each maker's finished goods cover of what it sent in the period (ADR406 R3).
    stock: Vec<(SiteId, StockCover)>,
}

impl StrikeForecastReceipts {
    /// What a forecast reads of the period `receipts` closed.
    #[must_use]
    pub fn of(receipts: &MaterialTickReceipts) -> Self {
        Self {
            period: receipts.resolve_tick,
            workers: GroupWorkers::opening(&receipts.staffing_members, &receipts.adjustments),
            wear: receipts
                .equipment_wear
                .iter()
                .map(|row| (row.site_id, row.transferred))
                .collect(),
            stock: receipts
                .production_plans
                .iter()
                .map(|row| {
                    let cover = StockCover::of(row.closing_output_stock, row.dispatched_quantity);
                    (row.site_id, cover)
                })
                .collect(),
        }
    }

    /// Only a forecast of the matching close needs the crew totals. Carry a
    /// failed transfer through to the reader instead of showing a smaller crew.
    pub(super) fn workers(&self) -> Result<&[GroupWorkers], MaterialWorldError> {
        self.workers.as_deref().map_err(|&error| error)
    }

    /// The wear of the machines at `site_id` in the period: nothing where it has none.
    fn wear_at(&self, site_id: SiteId) -> Result<Currency, MaterialWorldError> {
        self.wear
            .iter()
            .filter(|(site, _)| *site == site_id)
            .try_fold(Currency::from_micro_units(0), |total, (_, wear)| {
                total
                    .checked_add(*wear)
                    .map_err(|_| MaterialWorldError::Arithmetic)
            })
    }

    /// What the finished goods at `site_id` cover of its sales: `None` where it makes nothing that can be held, and
    /// the least of its products' where it makes several.
    fn stock_at(&self, site_id: SiteId) -> Option<StockCover> {
        self.stock
            .iter()
            .filter(|(site, _)| *site == site_id)
            .map(|(_, cover)| *cover)
            .min()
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
    forecasts_at(register, receipts, |config, state| {
        babylon_practice_contract::strike_workplaces(config, state)
    })
}

/// The forecast of a call put now at each workplace of the organization's county the campaign
/// captured where it may not yet call, in site order (ADR360 R7): the reading of
/// [`strike_forecasts`], at the workplaces an organize-at may name. It is what the organization
/// would know of a workplace by investigating it; which of them the player is shown is the view's
/// to decide. None where `strike_forecasts` has none.
///
/// # Errors
/// As [`strike_forecasts`].
pub fn county_forecasts(
    register: &MaterialWorldRegister,
    receipts: &StrikeForecastReceipts,
) -> Result<Vec<OrganizerStrikeForecast>, MaterialWorldError> {
    forecasts_at(register, receipts, |config, state| {
        let callable = babylon_practice_contract::strike_workplaces(config, state);
        config
            .county_workplaces
            .iter()
            .map(|row| row.workplace)
            .filter(|workplace| !callable.contains(workplace))
            .collect()
    })
}

/// What the job of each cadre who came out of a crew gives them in a period, in member order (ADR505): the hours one of
/// their group has on the rolls at their workplace as the next period opens, and what those earn at the rate there. That
/// is what the organization pays to have them full time. None for one whose group has nobody on the rolls there, and
/// none at all where `receipts` are not of the period the register completed.
///
/// # Errors
/// Refuses inconsistent transfers or arithmetic overflow.
pub fn cadre_jobs(
    register: &MaterialWorldRegister,
    receipts: &StrikeForecastReceipts,
) -> Result<Vec<OrganizerCadreJob>, MaterialWorldError> {
    let (Some(book), CircuitAccounting::Monetary(economy)) = (
        register
            .organizer_state()
            .and_then(|state| state.organization.as_ref()),
        &register.state().accounting,
    ) else {
        return Ok(Vec::new());
    };
    let mut jobs = Vec::new();
    if receipts.period != register.completed_tick() {
        return Ok(jobs);
    }
    let workers = receipts.workers()?;
    for member in book.roster.members() {
        let Some(slice) = member.slice.filter(|_| member.role == MemberRole::Cadre) else {
            continue;
        };
        if let Some((group, earns_micros)) =
            pay_fight::job_of(economy, workers, member.household, &slice)?
        {
            jobs.push(OrganizerCadreJob {
                member: member.id,
                hours: group.hours_per_worker,
                earns_micros,
            });
        }
    }
    Ok(jobs)
}

/// The forecast at each workplace `places` names for the campaign's config and state.
fn forecasts_at(
    register: &MaterialWorldRegister,
    receipts: &StrikeForecastReceipts,
    places: impl FnOnce(&OrganizerConfig, &OrganizerState) -> Vec<OrganizerStrikeTerms>,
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
    let shares = pay_fight::member_shares(
        config,
        state,
        register.state(),
        receipts.workers()?,
        &BTreeSet::new(),
    )?;
    let off_the_job = section
        .orders()
        .map_or(&[][..], |orders| orders.off_the_job.as_slice());
    let mut forecasts = Vec::new();
    for terms in places(config, state) {
        let (site_id, unit_id) = (
            SiteId::from_bytes(terms.site_id),
            UnitId::from_bytes(terms.unit_id),
        );
        let fund = pay_fight::fund_at(config, state, terms);
        let stock = receipts.stock_at(site_id);
        let forecast = babylon_material_circuit::forecast_strike(
            &ForecastReading {
                book: section.book(),
                state: register.state(),
                site_id,
                unit_id,
                wear: receipts.wear_at(site_id)?,
                stock: stock.unwrap_or_default(),
                fund: fund.as_ref(),
                shares: &shares,
                off_the_job,
            },
            1..=ORGANIZER_MAX_ASKED_STEPS,
        )
        .map_err(MaterialWorldError::PayFight)?;
        if let Some(forecast) = forecast {
            forecasts.push(disclosed(terms, &forecast, stock)?);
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
    stock: Option<StockCover>,
) -> Result<OrganizerStrikeForecast, MaterialWorldError> {
    Ok(OrganizerStrikeForecast {
        workplace,
        rate_micros_per_hour: forecast.rate.micro_units(),
        hours: forecast.hours,
        strikers_pay_micros: forecast.strikers_pay.micro_units(),
        lost_profit_micros: forecast.lost_profit.micro_units(),
        lost_usual_profit_micros: forecast.lost_usual_profit.micro_units(),
        finished_goods_bps: stock.map(|cover| cover.0),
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
        struck_without_fund: count(row.struck_without_fund)?,
        struck_with_fund: count(row.struck_with_fund)?,
        deciders: row
            .deciders
            .iter()
            .map(decider)
            .collect::<Result<Vec<_>, _>>()?,
        periods: row.periods.iter().map(period).collect(),
        wins_after: row.wins_after.map(count).transpose()?,
    })
}

fn decider(row: &DeciderForecast) -> Result<OrganizerStrikeDeciderForecast, MaterialWorldError> {
    Ok(OrganizerStrikeDeciderForecast {
        household: row.household.as_bytes(),
        members: row.members,
        hours: row.hours,
        out_without_fund: count(row.out_without_fund)?,
        out_with_fund: count(row.out_with_fund)?,
    })
}

fn period(row: &PeriodForecast) -> OrganizerStrikePeriodForecast {
    OrganizerStrikePeriodForecast {
        withheld_hours: row.withheld,
        count_micros: row.count.micro_units(),
    }
}
