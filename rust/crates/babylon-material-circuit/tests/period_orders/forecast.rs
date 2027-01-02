//! The forecast of a call (ADR349 R5) against the weighings themselves: in a world held to the forecast's
//! premises, the weighings at each close do what the forecast said they would. The world is the small world's
//! state after its first close, its period moved on and nothing else changed but the organization's cash, less
//! the strike pay the weighings ordered. The workplace's profit is set: what it earns in a period it works, and
//! nothing in a period every waged hour there is withheld. Where an owner works there too the owner keeps working
//! through a stoppage, and each hour on the rolls makes an equal part of the usual profit: a period with every
//! waged hour withheld makes the owner's hours' part of it. A period with only some hours withheld is struck, as
//! PF7 counts it; the world is held to each of the two ways the forecast reads it, the profit of a full stoppage
//! or the usual profit, and the weighings do what the forecast says of each.

use super::support::{self, Period};
use super::weighings;
use babylon_circuit_worlds::{ids, Kind, Place, Workplace};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    self as engine, AccountId, AskForecast, CircuitAccounting, FinalDemandPrincipalId,
    ForecastReading, FundPaymentReceipt, HistoricalCostBook, IncomeReceipt, LaborCompensation,
    MaterialCircuitState, MemberLaborUseReceipt, MemberShare, MonetaryBook, PayFightAsked,
    PayFightBook, PayFightReading, PayFightWeighings, PeriodOrders, SiteForecast, StaffingMemberId,
    StockCover, Stoppage, StrikeCall, StrikeFund, Weighed, WithheldReceipt,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

const SHOP_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Shop,
};

/// The periods of history the book holds before the forecast: closes 2 to 5, none struck.
const HISTORY: RangeInclusive<u64> = 2..=5;
/// The period the organization reads the forecast in and calls.
const CALLED: u64 = 6;

/// The profit of a period with only some of the workplace's waged hours withheld, as the held world sets it: the
/// employer's count must be the same either way, since it counts what the walkout stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartStruck {
    /// It makes what a full stoppage does: no profit, or the owner's hours' part of it where an owner works.
    NoProfit,
    /// It makes the usual profit.
    UsualProfit,
}

/// Who the fund pays and who decides apart: the shop's people as one member group, or a member share of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Members {
    /// The shop's people's household group is a member whole.
    Whole,
    /// One of the shop's people's four households is a member share, with ten of their forty hours; the rest of
    /// the group is not a member.
    OneHousehold,
}

/// The small world after its first close, held.
struct Held {
    after_first: MaterialCircuitState,
    labor: Vec<MemberLaborUseReceipt>,
    income: IncomeReceipt,
    workplace: Workplace,
    /// The workplace's profit in a period it works.
    profit: Currency,
    /// The cash of the workplace's workers in every held period.
    savings: Currency,
    fund: StrikeFund,
    shares: Vec<MemberShare>,
    part_struck: PartStruck,
    /// The hours a working owner has on the rolls there each period; none where nobody works unwaged.
    owner_hours: u64,
}

impl Held {
    fn new(workplace: Workplace, fund_dollars: i128, profit: Currency, savings: Currency) -> Self {
        Self::of(workplace, fund_dollars, profit, savings, Members::Whole)
    }

    fn of(
        workplace: Workplace,
        fund_dollars: i128,
        profit: Currency,
        savings: Currency,
        members: Members,
    ) -> Self {
        let opening: Period = weighings::with_fund(fund_dollars);
        let closed = support::close(&opening, &PeriodOrders::none(opening.state.period))
            .expect("the first close");
        let income = closed
            .transition
            .income
            .iter()
            .find(|row| row.account == AccountId::Site(workplace.site_id()))
            .expect("the workplace's own income")
            .clone();
        Self {
            after_first: closed.transition.state.clone(),
            labor: closed.transition.member_labor_use.clone(),
            income,
            workplace,
            profit,
            savings,
            fund: StrikeFund {
                site_id: workplace.site_id(),
                unit_id: ids::hours_unit(),
                organization: support::ORGANIZATION,
                members: match members {
                    Members::Whole => BTreeSet::from([workplace.workers().principal()]),
                    Members::OneHousehold => BTreeSet::new(),
                },
            },
            shares: match members {
                Members::Whole => Vec::new(),
                Members::OneHousehold => vec![MemberShare {
                    organization: support::ORGANIZATION,
                    household: workplace.workers().principal(),
                    site_id: workplace.site_id(),
                    unit_id: ids::hours_unit(),
                    households: 1,
                    group_households: 4,
                    hours: 10,
                    dues_hours: 10,
                }],
            },
            part_struck: PartStruck::UsualProfit,
            owner_hours: 0,
        }
    }

    /// The same world with a working owner at the workplace who has `hours` on the rolls each period and is paid
    /// no wage (ADR267 R3): a row of employment, its hours as each period opens and its labor at each close.
    fn with_a_working_owner(mut self, hours: u64) -> Self {
        let member_id = StaffingMemberId::from_bytes([0xee; 32]);
        let payee = FinalDemandPrincipalId::from_bytes([0xef; 32]);
        let period = self.after_first.period;
        let CircuitAccounting::Monetary(economy) = &mut self.after_first.accounting else {
            panic!("the world holds money");
        };
        economy.employment.push(engine::EmploymentTerms {
            member_id,
            site_id: self.workplace.site_id(),
            unit_id: ids::hours_unit(),
            payee,
            compensation: LaborCompensation::WorkingOwner,
        });
        economy.member_labor.push(engine::MemberLaborCapacityRow {
            member_id,
            period,
            available_hours: hours,
        });
        let nothing = Currency::from_micro_units(0);
        let mut row = self
            .labor
            .iter()
            .find(|row| row.site_id == self.workplace.site_id())
            .expect("a row of labor at the workplace")
            .clone();
        row.member_id = member_id;
        row.payee = payee;
        row.compensation = LaborCompensation::WorkingOwner;
        row.available_hours = hours;
        row.planned_hours = hours;
        row.unplanned_hours = 0;
        row.attended_hours = hours;
        row.unattended_hours = 0;
        row.production_hours = hours;
        row.handling_hours = 0;
        row.maintenance_hours = 0;
        row.installation_hours = 0;
        row.idle_hours = 0;
        row.accrued_wages = nothing;
        row.production_wages = nothing;
        row.handling_wages = nothing;
        row.maintenance_wages = nothing;
        row.installation_wages = nothing;
        row.idle_wages = nothing;
        self.labor.push(row);
        self.owner_hours = hours;
        self
    }

    /// The workplace's profit in a period with every waged hour there withheld: nothing where every hour on the
    /// rolls is waged. An owner keeps working, and each hour on the rolls makes an equal part of the usual
    /// profit, so the period makes the usual profit less the waged hours' part of it, rounded down.
    fn profit_fully_struck(&self) -> Currency {
        let waged: u64 = self.waged().iter().map(|(_, _, hours)| hours).sum();
        let all = waged + self.owner_hours;
        let fell = Currency::from_micro_units(
            self.profit.micro_units() * i128::from(waged) / i128::from(all),
        );
        self.profit.checked_sub(fell).expect("a small sum")
    }

    /// The same world with a period of only some hours withheld making `part_struck`.
    fn reading_part_struck(&self, part_struck: PartStruck) -> Self {
        Self {
            after_first: self.after_first.clone(),
            labor: self.labor.clone(),
            income: self.income.clone(),
            fund: self.fund.clone(),
            shares: self.shares.clone(),
            part_struck,
            ..*self
        }
    }

    /// The held state as `period` opens, the organization holding `cash` and the workers their savings.
    fn state(&self, period: u64, cash: Currency) -> MaterialCircuitState {
        let mut state = self.after_first.clone();
        let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
            panic!("the world holds money");
        };
        for row in &mut economy.member_labor {
            if row.period == self.after_first.period {
                row.period = period;
            }
        }
        let mut snapshot = economy.book.snapshot();
        let row = snapshot
            .accounts
            .iter_mut()
            .find(|row| row.id == AccountId::Organization(support::ORGANIZATION))
            .expect("the organization's account");
        row.cash = cash;
        let workers = snapshot
            .accounts
            .iter_mut()
            .find(|row| row.id == AccountId::Household(self.workplace.workers().principal()))
            .expect("the workers' account");
        workers.cash = self.savings;
        economy.book = MonetaryBook::open(snapshot.accounts).expect("the book opens");
        let costs = economy.costs.snapshot();
        economy.costs = HistoricalCostBook::open(
            &economy.book,
            costs.stocks,
            costs.freight,
            costs.equity,
            costs.equipment,
        )
        .expect("the cost book opens again");
        state.period = period;
        state
    }

    /// The workplace's own income of a period with `profit`.
    fn income(&self, period: u64, profit: Currency) -> IncomeReceipt {
        let mut row = self.income.clone();
        let operating = row
            .statement
            .operating_income()
            .expect("an income statement");
        row.statement.sales = row
            .statement
            .sales
            .checked_sub(operating)
            .and_then(|costs| costs.checked_add(profit))
            .expect("a small sum");
        row.period = period;
        row
    }

    /// Each waged member at the workplace and its hours on the rolls in the held state.
    fn waged(&self) -> Vec<(StaffingMemberId, FinalDemandPrincipalId, u64)> {
        let CircuitAccounting::Monetary(economy) = &self.after_first.accounting else {
            panic!("the world holds money");
        };
        economy
            .employment
            .iter()
            .filter(|terms| {
                terms.site_id == self.workplace.site_id()
                    && matches!(terms.compensation, LaborCompensation::Wage(_))
            })
            .map(|terms| {
                let hours = economy
                    .member_labor
                    .iter()
                    .find(|row| {
                        row.member_id == terms.member_id && row.period == self.after_first.period
                    })
                    .map_or(0, |row| row.available_hours);
                (terms.member_id, terms.payee, hours)
            })
            .collect()
    }

    /// The hours withheld in `period` by `orders`, as the close turns them into receipts.
    fn withheld(&self, period: u64, orders: &PeriodOrders) -> Vec<WithheldReceipt> {
        let mut rows = Vec::new();
        for (member, payee, rolls) in self.waged() {
            let withheld = orders
                .withheld
                .iter()
                .find(|row| row.member_id == member)
                .map(|row| {
                    u64::try_from(u128::from(rolls) * u128::from(row.share_bps) / 10_000)
                        .expect("hours")
                })
                .or_else(|| {
                    orders
                        .withheld_hours
                        .iter()
                        .find(|row| row.member_id == member)
                        .map(|row| row.hours.min(rolls))
                });
            if let Some(withheld_hours) = withheld {
                rows.push(WithheldReceipt {
                    period,
                    member_id: member,
                    site_id: self.workplace.site_id(),
                    payee,
                    rolls_hours: rolls,
                    withheld_hours,
                });
            }
        }
        rows.sort_by_key(|row| row.member_id);
        rows
    }

    /// Each member's hours and pay of a held close in which `withheld` hours were out: as in the first close, its
    /// hours attended less those withheld.
    fn labor_of(&self, withheld: &[WithheldReceipt]) -> Vec<MemberLaborUseReceipt> {
        let mut labor = self.labor.clone();
        for row in &mut labor {
            if let Some(out) = withheld.iter().find(|out| out.member_id == row.member_id) {
                row.attended_hours = row.attended_hours.saturating_sub(out.withheld_hours);
            }
        }
        labor
    }

    /// The hours the workplace's waged people worked in a held close with `withheld` hours out.
    fn hours_worked(&self, withheld: &[WithheldReceipt]) -> u64 {
        self.labor_of(withheld)
            .iter()
            .filter(|row| {
                row.site_id == self.workplace.site_id()
                    && matches!(row.compensation, LaborCompensation::Wage(_))
            })
            .map(|row| row.attended_hours)
            .sum()
    }
}

/// What the weighings did after a call, close by close: the hours withheld at the workplace in each period of the
/// call, the employer's count at each close (before a win clears it), the periods each decider stopped for, and
/// the period of the call at whose close the employer gave way.
#[derive(Debug, Default, PartialEq, Eq)]
struct Played {
    withheld: Vec<u64>,
    counts: Vec<Currency>,
    deciders: BTreeMap<(FinalDemandPrincipalId, Option<u64>), u64>,
    won: Option<u64>,
}

/// Whether a held close pays the call's households strike pay from its fund.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Funding {
    /// The fund pays what the weighings order.
    FromTheFund,
    /// No strike pay.
    Unpaid,
}

/// The weighings of one held close of `period`.
fn weigh_close(
    held: &Held,
    book: &PayFightBook,
    period: u64,
    cash: Currency,
    orders: &PeriodOrders,
    calls: &[StrikeCall],
    funding: Funding,
) -> Weighed {
    let withheld = held.withheld(period, orders);
    let rolls: u64 = held.waged().iter().map(|(_, _, hours)| hours).sum();
    let out: u64 = withheld.iter().map(|row| row.withheld_hours).sum();
    let profit = match (out, held.part_struck) {
        (0, _) => held.profit,
        (out, _) if out == rolls => held.profit_fully_struck(),
        (_, PartStruck::NoProfit) => held.profit_fully_struck(),
        (_, PartStruck::UsualProfit) => held.profit,
    };
    let fund_payments: Vec<FundPaymentReceipt> = orders
        .fund_payments
        .iter()
        .zip(0_u32..)
        .map(|(order, transfer_ordinal)| FundPaymentReceipt {
            period,
            order: *order,
            transfer_ordinal,
        })
        .collect();
    let state = held.state(period + 1, cash);
    let income = [held.income(period, profit)];
    let labor = held.labor_of(&withheld);
    let funds: Vec<StrikeFund> = if funding == Funding::FromTheFund && !calls.is_empty() {
        vec![held.fund.clone()]
    } else {
        Vec::new()
    };
    engine::weigh_pay_fight(
        book,
        PayFightWeighings::On,
        &PayFightReading {
            period,
            state: &state,
            income: &income,
            member_labor_use: &labor,
            withheld: &withheld,
            fund_payments: &fund_payments,
            wear: &[],
            sold_from_stock: &[],
        },
        &PayFightAsked {
            calls,
            funds: &funds,
            shares: &held.shares,
            ..PayFightAsked::default()
        },
    )
    .expect("the weighings")
}

/// The book after the history closes, none struck.
fn history(held: &Held, cash: Currency) -> PayFightBook {
    let mut book = PayFightBook::default();
    for period in HISTORY {
        book = weigh_close(
            held,
            &book,
            period,
            cash,
            &PeriodOrders::none(period),
            &[],
            Funding::Unpaid,
        )
        .book;
    }
    book
}

/// The forecast read as period `CALLED` opens.
fn forecast(held: &Held, book: &PayFightBook, cash: Currency) -> SiteForecast {
    forecast_with_stock(held, book, cash, StockCover::default())
}

/// The same with finished goods on hand.
fn forecast_with_stock(
    held: &Held,
    book: &PayFightBook,
    cash: Currency,
    stock: StockCover,
) -> SiteForecast {
    let state = held.state(CALLED, cash);
    engine::forecast_strike(
        &ForecastReading {
            book,
            state: &state,
            site_id: held.workplace.site_id(),
            unit_id: ids::hours_unit(),
            wear: Currency::from_micro_units(0),
            stock,
            fund: Some(&held.fund),
            shares: &held.shares,
            off_the_job: &[],
        },
        1..=8,
    )
    .expect("the forecast")
    .expect("the workplace pays a wage")
}

/// The call put at the close of `CALLED` asking `steps`, then a year of closes, or fewer where the employer
/// gives way.
fn play(held: &Held, book: &PayFightBook, cash: Currency, steps: u16, funding: Funding) -> Played {
    let calls = [weighings::call(held.workplace, steps)];
    let site = held.workplace.site_id();
    let mut book = book.clone();
    let mut orders = PeriodOrders::none(CALLED);
    let mut cash = cash;
    let mut played = Played::default();
    for (closes, period) in (0_u64..).zip(CALLED..=CALLED + 13) {
        let paid: Currency = orders
            .fund_payments
            .iter()
            .fold(Currency::from_micro_units(0), |sum, row| {
                sum.checked_add(row.amount).expect("a small sum")
            });
        cash = cash.checked_sub(paid).expect("the fund pays what it holds");
        let weighed = weigh_close(held, &book, period, cash, &orders, &calls, funding);
        if closes > 0 {
            played.withheld.push(
                held.withheld(period, &orders)
                    .iter()
                    .map(|row| row.withheld_hours)
                    .sum(),
            );
            played.counts.push(weighed.gave_way.first().map_or_else(
                || weighed.book.employer_count(site, period).expect("a count"),
                |row| row.count,
            ));
        }
        if !weighed.gave_way.is_empty() {
            played.won = Some(closes);
            break;
        }
        if period < CALLED + 13 {
            // The decisions for the next period: the forecast looks one year ahead, to `CALLED` + 13.
            for row in weighed.decisions.iter().filter(|row| row.site_id == site) {
                let out = played
                    .deciders
                    .entry((row.household, row.members))
                    .or_insert(0);
                *out += u64::from(row.stoppage == Stoppage::Stops);
            }
        }
        book = weighed.book.clone();
        orders = weighed
            .orders
            .clone()
            .unwrap_or_else(|| PeriodOrders::none(period + 1));
    }
    played
}

fn ask(forecast: &SiteForecast, steps: u16) -> AskForecast {
    forecast
        .asks
        .iter()
        .find(|row| row.asked_steps == steps)
        .expect("each ask from one step to eight")
        .clone()
}

/// The forecast of `held` as `CALLED` opens, the organization holding `cash`, after the history.
fn read(held: &Held, cash: Currency) -> SiteForecast {
    forecast(held, &history(held, cash), cash)
}

/// Each decider's periods out in a forecast's ask, by household and member share.
fn deciders_out(
    row: &AskForecast,
    funding: Funding,
) -> BTreeMap<(FinalDemandPrincipalId, Option<u64>), u64> {
    row.deciders
        .iter()
        .map(|decider| {
            (
                (decider.household, decider.members),
                match funding {
                    Funding::FromTheFund => decider.out_with_fund,
                    Funding::Unpaid => decider.out_without_fund,
                },
            )
        })
        .collect()
}

/// Each ask the forecast names against what the weighings then do. How long each decider stays out, and the
/// hours withheld in each period, in `endless`, the same world with an employer who loses nothing to a stoppage and
/// so never gives way: the households decide on their own costs and the fund, never on the employer, so they stay
/// out as long in either. And, in `held` read each way premise 3 leaves open, when the employer gives way and its
/// count at each close until then.
fn check(held: &Held, endless: &Held, cash: Currency) -> SiteForecast {
    let forecast = read(held, cash);
    let book = history(held, cash);
    let endless_book = history(endless, cash);
    let unchanged = read(endless, cash);
    for steps in 1..=8 {
        let row = ask(&forecast, steps);
        let same = ask(&unchanged, steps);
        assert_eq!(
            (&row.deciders, row.struck_with_fund, row.struck_without_fund),
            (
                &same.deciders,
                same.struck_with_fund,
                same.struck_without_fund
            ),
            "ask {steps}: the households stay out as long whatever the employer loses"
        );
        assert_eq!(
            same.wins_after, None,
            "ask {steps}: an employer who loses nothing never gives way"
        );
        let funded = play(endless, &endless_book, cash, steps, Funding::FromTheFund);
        let unpaid = play(endless, &endless_book, cash, steps, Funding::Unpaid);
        assert_eq!(
            deciders_out(&row, Funding::FromTheFund),
            funded.deciders,
            "ask {steps}: each decider stays out with the fund as the forecast says"
        );
        assert_eq!(
            deciders_out(&row, Funding::Unpaid),
            unpaid.deciders,
            "ask {steps}: and without it"
        );
        assert_eq!(
            row.periods
                .iter()
                .map(|period| period.withheld)
                .collect::<Vec<_>>(),
            funded.withheld,
            "ask {steps}: the hours withheld in each period are the forecast's"
        );
        assert_eq!(
            (row.struck_with_fund, row.struck_without_fund),
            (
                funded.withheld.iter().filter(|hours| **hours > 0).count() as u64,
                unpaid.withheld.iter().filter(|hours| **hours > 0).count() as u64,
            ),
            "ask {steps}: the struck periods are those with any hours withheld"
        );
        for part_struck in [PartStruck::NoProfit, PartStruck::UsualProfit] {
            let world = held.reading_part_struck(part_struck);
            let played = play(&world, &book, cash, steps, Funding::FromTheFund);
            let counts: Vec<Currency> = row.periods.iter().map(|period| period.count).collect();
            assert_eq!(
                row.wins_after, played.won,
                "ask {steps}, {part_struck:?}: the employer gives way when the forecast says"
            );
            assert_eq!(
                counts[..played.counts.len()],
                played.counts[..],
                "ask {steps}, {part_struck:?}: its count at each close is the forecast's"
            );
        }
    }
    forecast
}

/// W: the strikers' pay a period at the workplace.
fn strikers_pay(workplace: Workplace, savings: Currency) -> Currency {
    read(
        &Held::new(workplace, 0, Currency::from_micro_units(0), savings),
        Currency::from_micro_units(0),
    )
    .strikers_pay
}

/// A small sum the workers hold, so that they can go without their pay for a while (PF5's second condition).
fn savings() -> Currency {
    support::dollars(100)
}

fn times(amount: Currency, numerator: i128, denominator: i128) -> Currency {
    Currency::from_micro_units(amount.micro_units() * numerator / denominator)
}

#[test]
fn where_the_employer_loses_three_times_the_strikers_pay_the_call_wins_as_forecast() {
    let pay = strikers_pay(SHOP_A, savings());
    let held = Held::new(SHOP_A, 0, times(pay, 3, 1), savings());
    let endless = Held::new(SHOP_A, 0, Currency::from_micro_units(0), savings());
    let forecast = check(&held, &endless, Currency::from_micro_units(0));
    assert_eq!(forecast.strikers_pay, pay);
    assert_eq!(
        forecast.lost_profit,
        times(pay, 3, 1),
        "L is the mean of the history's profit, no profit while struck"
    );
    assert_eq!(forecast.unstruck_periods, 4);
    assert_eq!(forecast.employer_count, Currency::from_micro_units(0));
    // A year of eight steps is 0.325 × 8 = 2.6 periods of the strikers' pay: they stay out two periods and the
    // employer gives way after one.
    let eight = ask(&forecast, 8);
    assert_eq!(
        (
            eight.periods_needed,
            eight.struck_without_fund,
            eight.struck_with_fund,
            eight.wins_after
        ),
        (Some(1), 2, 2, Some(1)),
        "{eight:?}"
    );
    // A year of three steps is less than a period's pay: nobody goes without it, though one period would do.
    let three = ask(&forecast, 3);
    assert_eq!(
        (
            three.periods_needed,
            three.struck_without_fund,
            three.wins_after
        ),
        (Some(1), 0, None),
        "{three:?}"
    );
}

#[test]
fn where_the_employer_loses_little_against_the_strikers_pay_the_call_loses_as_forecast() {
    let pay = strikers_pay(SHOP_A, savings());
    // L/W of a third: the food plant's is at most 0.38.
    let held = Held::new(SHOP_A, 0, times(pay, 1, 3), savings());
    let endless = Held::new(SHOP_A, 0, Currency::from_micro_units(0), savings());
    let forecast = check(&held, &endless, Currency::from_micro_units(0));
    for row in &forecast.asks {
        assert_eq!(row.wins_after, None, "{row:?} loses");
    }
    // The employer needs eight periods out at eight steps (8 × 1/3 > 2.6); the households stay out two.
    let eight = ask(&forecast, 8);
    assert_eq!(
        (eight.periods_needed, eight.struck_without_fund),
        (Some(8), 2),
        "{eight:?}"
    );
    // A fund with two periods of the strikers' pay keeps them out longer, and the call still loses.
    let funded = check(&held, &endless, times(pay, 2, 1));
    let eight = ask(&funded, 8);
    assert!(
        eight.struck_with_fund > eight.struck_without_fund,
        "{eight:?}"
    );
    assert_eq!(eight.wins_after, None, "{eight:?}");
}

/// ADR505: whoever the organization feeds off the job is fed before any strike pay, so the forecast's fund is what is
/// left after their keep.
#[test]
fn what_feeds_someone_off_the_job_is_not_in_the_strike_fund() {
    let pay = strikers_pay(SHOP_A, savings());
    let held = Held::new(SHOP_A, 0, times(pay, 1, 3), savings());
    let cash = times(pay, 2, 1);
    let book = history(&held, cash);
    let read = |cash: Currency, keep: Currency| {
        let state = held.state(CALLED, cash);
        let fed = engine::OffTheJobOrder {
            organization: held.fund.organization,
            person: [1; 32],
            member_id: SHOP_A.member_id(),
            hours: 1,
            keep,
        };
        engine::forecast_strike(
            &ForecastReading {
                book: &book,
                state: &state,
                site_id: held.workplace.site_id(),
                unit_id: ids::hours_unit(),
                wear: Currency::from_micro_units(0),
                stock: StockCover::default(),
                fund: Some(&held.fund),
                shares: &held.shares,
                off_the_job: &[fed],
            },
            1..=8,
        )
        .expect("the forecast")
        .expect("the workplace pays a wage")
    };
    let nothing = Currency::from_micro_units(0);
    let fed = ask(&read(cash, cash), 8);
    assert_eq!(
        fed,
        ask(&read(nothing, nothing), 8),
        "nothing is left to strike on"
    );
    let full = ask(&read(cash, nothing), 8);
    assert!(
        fed.struck_with_fund < full.struck_with_fund,
        "{fed:?} against {full:?}"
    );
}

/// A part stoppage (the play's five-step call stopped 92% of the food plant's hours, its six-step call 79%): one of
/// the shop's people's four households is a member share, with ten of their forty hours, and the fund pays it
/// alone. The rest of the group holds no money and works; the share stops on its strike pay. So a quarter of the
/// shop's hours are out in each period of the call, as the forecast says, and PF7 counts each such period as
/// struck. It costs the employer the quarter of a full stoppage that those hours make, whatever its profit comes to
/// in the period, and the weighings count what the forecast says.
#[test]
fn a_part_stoppage_costs_the_part_its_hours_make_whatever_the_profit_does() {
    let nothing = Currency::from_micro_units(0);
    let pay = strikers_pay(SHOP_A, nothing);
    let held = Held::of(SHOP_A, 0, pay, nothing, Members::OneHousehold);
    let endless = Held::of(SHOP_A, 0, nothing, nothing, Members::OneHousehold);
    let cash = support::dollars(100_000);
    let forecast = check(&held, &endless, cash);
    assert_eq!(
        forecast.lost_profit, pay,
        "L is the strikers' pay: L against W of one"
    );
    let group = SHOP_A.workers().principal();
    for row in &forecast.asks {
        assert_eq!(
            row.deciders
                .iter()
                .map(|decider| (
                    decider.members,
                    decider.hours,
                    decider.out_with_fund,
                    decider.out_without_fund
                ))
                .collect::<Vec<_>>(),
            vec![(None, 30, 0, 0), (Some(1), 10, 13, 0)],
            "ask {}: the share stays out the year on its strike pay and the rest works",
            row.asked_steps
        );
        assert!(row
            .deciders
            .iter()
            .all(|decider| decider.household == group));
        assert_eq!(
            (row.struck_with_fund, row.struck_without_fund),
            (13, 0),
            "ask {}: every period of the call is struck with the fund, none without it",
            row.asked_steps
        );
        assert!(
            row.periods.iter().all(|period| period.withheld == 10),
            "ask {}: a quarter of the forty hours out in each period: {:?}",
            row.asked_steps,
            row.periods
        );
    }
    // A full stoppage costs the strikers' whole pay, so each of these periods costs a quarter of it. A year of eight
    // steps is 2.6 periods of that pay, and the employer gives way at the eleventh struck close; a year of one step
    // is 0.325 of it, and it gives way at the second.
    assert_eq!(ask(&forecast, 8).periods_needed, Some(3));
    assert_eq!(ask(&forecast, 8).wins_after, Some(11));
    assert_eq!(ask(&forecast, 1).wins_after, Some(2));
    assert_eq!(
        ask(&forecast, 8).periods[..3]
            .iter()
            .map(|period| period.count)
            .collect::<Vec<_>>(),
        vec![times(pay, 1, 4), times(pay, 2, 4), times(pay, 3, 4)]
    );
}

#[test]
fn reading_the_forecast_changes_nothing_the_weighings_read() {
    let held = Held::new(SHOP_A, 0, support::dollars(500), savings());
    let cash = support::dollars(40);
    let book = history(&held, cash);
    let before = book.clone();
    let first = forecast(&held, &book, cash);
    assert_eq!(book, before, "the book is untouched");
    assert_eq!(
        forecast(&held, &book, cash),
        first,
        "and a second reading is the same"
    );
    // A workplace where nobody is paid a wage has no forecast.
    let state = held.state(CALLED, cash);
    assert_eq!(
        engine::forecast_strike(
            &ForecastReading {
                book: &book,
                state: &state,
                site_id: engine::SiteId::from_bytes([0xee; 32]),
                unit_id: ids::hours_unit(),
                wear: Currency::from_micro_units(0),
                stock: StockCover::default(),
                fund: None,
                shares: &[],
                off_the_job: &[],
            },
            1..=8,
        ),
        Ok(None)
    );
}

#[test]
fn an_employer_that_sells_from_stock_gives_way_later() {
    let profit = times(strikers_pay(SHOP_A, savings()), 3, 1);
    let held = Held::new(SHOP_A, 0, profit, savings());
    let cash = Currency::from_micro_units(0);
    let book = history(&held, cash);
    let bare = forecast(&held, &book, cash);
    let stocked = forecast_with_stock(&held, &book, cash, StockCover(StockCover::PERIOD));
    assert_eq!(
        stocked.lost_profit, bare.lost_profit,
        "L is what it loses once the goods run out"
    );
    assert_eq!(
        bare.lost_usual_profit, bare.lost_profit,
        "with no machines, L is all profit"
    );
    for (with, without) in stocked.asks.iter().zip(&bare.asks) {
        assert_eq!(
            with.periods_needed,
            without.periods_needed.map(|periods| periods + 1),
            "ask {}: one period of sales on hand holds it out one period more",
            with.asked_steps
        );
        assert_eq!(
            with.deciders, without.deciders,
            "the households weigh their own costs"
        );
    }
}

#[test]
fn after_a_part_stoppage_the_forecast_asks_on_the_hours_worked_before_it() {
    // The history's last close has half the shop's hours withheld by an order nobody called. A call put now asks
    // on the mean hours of the unstruck periods before that stoppage (PF7, ADR349 R11), so its year is the same as
    // after an unstruck close, not a year of the struck period's few hours.
    let held = Held::new(SHOP_A, 0, support::dollars(500), savings());
    let cash = Currency::from_micro_units(0);
    let mut book = PayFightBook::default();
    for period in 2..5 {
        book = weigh_close(
            &held,
            &book,
            period,
            cash,
            &PeriodOrders::none(period),
            &[],
            Funding::Unpaid,
        )
        .book;
    }
    let half = PeriodOrders {
        withheld: vec![engine::WithheldOrder {
            member_id: SHOP_A.member_id(),
            share_bps: 5_000,
        }],
        ..PeriodOrders::none(5)
    };
    book = weigh_close(&held, &book, 5, cash, &half, &[], Funding::Unpaid).book;
    let struck_hours = held.hours_worked(&held.withheld(5, &half));
    let before = held.hours_worked(&[]);
    assert!(struck_hours < before, "{struck_hours} against {before}");
    assert_eq!(
        book.hours_before(held.workplace.site_id(), ids::hours_unit()),
        Ok(Some(before)),
        "the book keeps the hours of the unstruck periods, each the same here"
    );
    let state = held.state(CALLED, cash);
    let forecast = engine::forecast_strike(
        &ForecastReading {
            book: &book,
            state: &state,
            site_id: held.workplace.site_id(),
            unit_id: ids::hours_unit(),
            wear: Currency::from_micro_units(0),
            stock: StockCover::default(),
            fund: Some(&held.fund),
            shares: &[],
            off_the_job: &[],
        },
        1..=8,
    )
    .expect("the forecast")
    .expect("the workplace pays a wage");
    let step = engine::national_pay_step(forecast.rate).expect("a step");
    for row in &forecast.asks {
        let rise = Currency::from_micro_units(step.micro_units() * i128::from(row.asked_steps));
        assert_eq!(
            row.year_of_ask,
            engine::year_of_ask(rise, before).expect("a year"),
            "ask {}: a year of it on the hours worked before the stoppage",
            row.asked_steps
        );
    }
}

/// The book after closes of `periods` in which the first `idle` had nobody waged at work there.
fn history_of_a_new_employer(
    held: &Held,
    periods: RangeInclusive<u64>,
    idle: usize,
) -> PayFightBook {
    let mut before = held.reading_part_struck(held.part_struck);
    for row in &mut before.labor {
        if row.site_id == held.workplace.site_id() {
            row.attended_hours = 0;
        }
    }
    let mut book = PayFightBook::default();
    for (closed, period) in periods.enumerate() {
        let world = if closed < idle { &before } else { held };
        book = weigh_close(
            world,
            &book,
            period,
            Currency::from_micro_units(0),
            &PeriodOrders::none(period),
            &[],
            Funding::Unpaid,
        )
        .book;
    }
    book
}

#[test]
fn where_people_were_just_hired_a_strike_forecast_sure_is_won() {
    // Nobody waged worked in the first two of the history's four closes. A year of six steps is 0.325 x 6 = 1.95
    // periods' pay, so the people stay out one period. On the last close's mean, half their hours, it is 0.975 of a
    // period's pay, and the 1.07 a period out costs the employer would pass it. But the call fixes its ask a close
    // later, on three fifths of their hours: 1.17, which it does not pass, and the strike is lost.
    let pay = strikers_pay(SHOP_A, savings());
    let held = Held::new(SHOP_A, 0, times(pay, 107, 100), savings());
    let cash = Currency::from_micro_units(0);
    let book = history_of_a_new_employer(&held, HISTORY, 2);
    let forecast = forecast(&held, &book, cash);
    for steps in 1..=8 {
        let row = ask(&forecast, steps);
        let played = play(&held, &book, cash, steps, Funding::FromTheFund);
        assert_eq!(
            row.wins_after, played.won,
            "ask {steps}: the employer gives way when the forecast says, and only then"
        );
    }
    let six = ask(&forecast, 6);
    assert_eq!(
        (six.struck_with_fund, six.wins_after),
        (1, None),
        "one period out does not win six steps: {six:?}"
    );
    let eight = ask(&forecast, 8);
    assert_eq!(
        (eight.struck_with_fund, eight.wins_after),
        (2, Some(2)),
        "two periods out win eight: {eight:?}"
    );
}

#[test]
fn the_forecast_asks_on_the_hours_the_call_is_fixed_on() {
    // Fourteen closes, nobody waged at work in the first five: the book keeps a year of them, and the oldest leaves
    // as the period of the call joins.
    let held = Held::new(SHOP_A, 0, support::dollars(500), savings());
    let cash = Currency::from_micro_units(0);
    let called = 16;
    let book = history_of_a_new_employer(&held, 2..=15, 5);
    let state = held.state(called, cash);
    let read = |book: &PayFightBook| {
        engine::forecast_strike(
            &ForecastReading {
                off_the_job: &[],
                book,
                state: &state,
                site_id: held.workplace.site_id(),
                unit_id: ids::hours_unit(),
                wear: Currency::from_micro_units(0),
                stock: StockCover::default(),
                fund: None,
                shares: &[],
            },
            1..=8,
        )
        .expect("the forecast")
        .expect("the workplace pays a wage")
    };
    let forecast = read(&book);
    let step = engine::national_pay_step(forecast.rate).expect("a step");
    let year = |steps: u16, hours: u64| {
        let rise = Currency::from_micro_units(step.micro_units() * i128::from(steps));
        engine::year_of_ask(rise, hours).expect("a year")
    };
    let key = (held.workplace.site_id(), ids::hours_unit());
    let none_out = PeriodOrders::none(called);
    let calls = [weighings::call(held.workplace, 6)];
    let put = weigh_close(
        &held,
        &book,
        called,
        cash,
        &none_out,
        &calls,
        Funding::Unpaid,
    )
    .book;
    let fixed = put.asks()[&key].hours_before;
    let before = book
        .hours_before(key.0, key.1)
        .expect("hours")
        .expect("worked");
    assert!(
        before < fixed,
        "{before} at the last close, {fixed} at the call's"
    );
    assert_eq!(ask(&forecast, 6).year_of_ask, year(6, fixed));
    // Once the call stands its people may be out in the period that opens, whose hours then join nothing.
    let kept = put
        .hours_before(key.0, key.1)
        .expect("hours")
        .expect("worked");
    assert!(ask(&read(&put), 6).year_of_ask >= year(6, kept));
}

/// The one test of where an organization may organize and call a stoppage (ADR349 R10, ADR360 R2): a workplace
/// where a row of employment pays a wage to people on the rolls, and no other. A workplace its owner and family
/// work with wage rows no one is on is not one.
#[test]
fn a_workplace_is_organizable_where_a_row_pays_a_wage_to_people_on_the_rolls() {
    use engine::{SiteId, UnitId, WorkplaceRow};
    let site = |byte| SiteId::from_bytes([byte; 32]);
    let unit = UnitId::from_bytes([9; 32]);
    let row = |compensation, on_the_rolls| WorkplaceRow {
        compensation,
        on_the_rolls,
    };
    let wage = LaborCompensation::Wage(Currency::from_micro_units(30_000_000));
    let rows = [
        ((site(1), unit), row(wage, 3)),
        ((site(2), unit), row(wage, 0)),
        ((site(3), unit), row(LaborCompensation::WorkingOwner, 57)),
        ((site(3), unit), row(LaborCompensation::UnpaidFamily, 2)),
        ((site(3), unit), row(wage, 0)),
        (
            (site(4), unit),
            row(LaborCompensation::Wage(Currency::from_micro_units(0)), 5),
        ),
        ((site(5), unit), row(LaborCompensation::UnpaidFamily, 9)),
        ((site(5), unit), row(wage, 1)),
    ];
    assert_eq!(
        engine::organizable_workplaces(rows),
        BTreeSet::from([(site(1), unit), (site(5), unit)])
    );
}

/// ADR363 R3 (the Director's ruling of 2026-12-15, "an owner-operator who contributes their own labor ... if they
/// hire a little extra help, those helpers can go on strike") as the Director's card of 2026-12-15 18:27Z, "Count
/// the actual profit drop", leaves it: where an owner works three hours for each waged hour, the helpers can be
/// called out and the owner keeps working. A full stoppage of the helpers' hours stops the waged quarter of the
/// workplace's profit, and the struck close counts that fall once (ADR363 R3.3, settled 2026-12-17). The
/// forecast's L is no more than the close counts for the same stoppage, so it promises no win the close's own
/// count cannot make.
#[test]
fn where_an_owner_works_the_forecast_reads_no_more_than_the_struck_close_counts() {
    let pay = strikers_pay(SHOP_A, savings());
    let profit = times(pay, 16, 1);
    let nothing = Currency::from_micro_units(0);
    let plain = Held::new(SHOP_A, 0, profit, savings());
    let waged: u64 = plain.waged().iter().map(|(_, _, hours)| hours).sum();
    let held = Held::new(SHOP_A, 0, profit, savings()).with_a_working_owner(waged * 3);
    assert_eq!(
        held.profit_fully_struck(),
        times(profit, 3, 4),
        "the owner's hours make three quarters of the profit while the helpers are out"
    );
    let book = history(&held, nothing);
    let shown = forecast(&held, &book, nothing);
    assert_eq!(shown.hours, waged, "the owner's hours are no striker's");
    assert_eq!(shown.strikers_pay, pay);
    // The same stoppage at the close: every waged hour out, the owner at work.
    let played = play(&held, &book, nothing, 8, Funding::Unpaid);
    assert_eq!(played.withheld.first(), Some(&waged), "{played:?}");
    let counted = *played.counts.first().expect("a struck close");
    assert_eq!(
        counted,
        times(profit, 1, 4),
        "the struck close counts the quarter that fell, once: {played:?}"
    );
    assert!(
        shown.lost_profit <= counted,
        "L of {:?} is more than the {counted:?} the struck close counts",
        shown.lost_profit
    );
    assert_eq!(
        shown.lost_profit, counted,
        "L is what the close counts where the world is held to the forecast's premises"
    );
    // L is the waged quarter of the whole profit, four periods of the strikers' pay. A year of eight steps is 2.6
    // periods of it, so the employer gives way at the first struck close, at the weighings and in the forecast,
    // before the helpers' two periods of savings run out. Parting the fall again (ADR363 R3.3) read one period
    // and a call that could not be won.
    let eight = ask(&shown, 8);
    assert_eq!(
        (
            eight.periods_needed,
            eight.struck_without_fund,
            eight.wins_after
        ),
        (Some(1), 2, Some(1)),
        "{eight:?}"
    );
    assert_eq!(played.won, Some(1), "{played:?}");
    // Each ask against the weighings, the count at each close and the close the employer gives way at.
    let endless = Held::new(SHOP_A, 0, nothing, savings()).with_a_working_owner(waged * 3);
    assert_eq!(check(&held, &endless, nothing), shown);
    // With no owner at work the same stoppage costs the whole profit, in the forecast and at the close.
    let plain_book = history(&plain, nothing);
    let whole = forecast(&plain, &plain_book, nothing);
    assert_eq!(whole.lost_profit, profit);
    assert_eq!(
        play(&plain, &plain_book, nothing, 8, Funding::Unpaid)
            .counts
            .first(),
        Some(&profit)
    );
}

/// A part stoppage where an owner works (the play of ADR363 stopped 178 of the 237 helpers' households at
/// 5a0e9063): one of the helpers' four households is a member share on strike pay, and the owner works three hours
/// for each waged hour. Each struck period costs the part of the profit its hours make, among all the hours there.
#[test]
fn a_part_stoppage_where_an_owner_works_costs_the_part_its_hours_make() {
    let nothing = Currency::from_micro_units(0);
    let pay = strikers_pay(SHOP_A, nothing);
    let profit = times(pay, 16, 1);
    let owner_hours = 120;
    let held = Held::of(SHOP_A, 0, profit, nothing, Members::OneHousehold)
        .with_a_working_owner(owner_hours);
    let endless = Held::of(SHOP_A, 0, nothing, nothing, Members::OneHousehold)
        .with_a_working_owner(owner_hours);
    let forecast = check(&held, &endless, support::dollars(100_000));
    assert_eq!(forecast.hours, 40, "the helpers' forty hours");
    assert_eq!(
        forecast.lost_profit,
        times(pay, 4, 1),
        "L is the waged quarter of the profit, the quarter a full stoppage stops"
    );
    for row in &forecast.asks {
        assert_eq!(
            row.struck_with_fund, 13,
            "ask {}: every period is part struck and none is a full stoppage",
            row.asked_steps
        );
    }
    // L is four periods of the strikers' pay and the member share's hours are a quarter of the waged ones, so each
    // period costs one. A year of eight steps is 2.6, and the employer gives way at the third struck close.
    assert_eq!(ask(&forecast, 8).wins_after, Some(3));
}
