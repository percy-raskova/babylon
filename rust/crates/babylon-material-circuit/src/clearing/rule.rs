//! The price of a short market.
//!
//! When what a seller's buyers can pay for at the posted price exceeds what is on offer, the price
//! rises to the first level at which the two are equal, every buyer pays that price, and the seller
//! keeps the difference. The rule is one pure function over exact integers.

use crate::GrowthTerms;
use crate::PublicDebtTerms;
use crate::{
    AdjustmentRule, FinalDemandPrincipalId, GoodId, HouseholdPurchaseShare, HouseholdWant,
    MaterialCircuitError, MechanizationIndustry, MechanizationRange, SellerOpeningReach,
    ShareMarketTerms, SiteId, UnitId,
};
use babylon_kernel::currency::Currency;

/// The room a merchant plans its handling with where `merchants_plan_room` is asked, in parts in a million of the
/// units it plans for: the room the national opening paces its shops with (`room_ppm` of the scenario's opening
/// side file, which a test of the opening holds equal to it).
pub const MERCHANTS_PLAN_ROOM_PPM: u64 = 3_000;

/// The products that clear by price, in the order in which a buyer's purse reaches them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one rule a world may ask for alone, and each writes its own catalog version"
)]
pub struct MarketClearingPolicy {
    pub paying_order: Vec<(GoodId, UnitId)>,
    /// What household accounts buy after their needs, in canonical order (empty without wants).
    pub household_wants: Vec<HouseholdWant>,
    /// Rule A6 (ADR314): a workplace with more money than one period of what it pays out plans for
    /// what was asked of it, as far as that money carries. `false` keeps today's plans and bytes.
    pub plans_from_spare_money: bool,
    /// Service inputs from the market (PER-370): what a business asked of its provider of a service input and
    /// was not admitted is offered to the other providers of the product that have units left; the bound on
    /// hiring reads what every provider of the product plans; and the row's cash floor is not applied.
    /// `false` keeps today's admission, bound and bytes.
    pub service_inputs_from_the_market: bool,
    /// Equipment from free cash (PER-379, part 3): the cash that may buy equipment is the site's cash above its
    /// floor and above its need of a period, the wages and inputs of its standing plan. `false` keeps today's
    /// decision and bytes.
    pub equipment_from_free_cash: bool,
    /// Equipment from any maker (PER-379, part 1): at each close the unsent units of standing equipment orders
    /// are withdrawn, and the buyer places its order with the cheapest maker it has a way to whose spare stock
    /// covers it, else with the maker with the most spare stock. `false` keeps the dealt maker and bytes.
    pub equipment_from_any_maker: bool,
    /// Inputs follow the labour employed (PER-379, part 4): a service input's rows cap no request, and the
    /// restocking rows of a goods input are sized at each restocking to the labour the buyer's standing plan asks,
    /// as far as its cash pays the wages and the inputs.
    /// `false` keeps the opening's ceilings and bytes.
    pub inputs_follow_labour: bool,
    /// Equipment paid at delivery (PER-379, part 2): an equipment order reserves no money; the units a maker
    /// sends are funded when they are sent, as far as the buyer's cash pays. `false` keeps the reserve at the
    /// order and bytes.
    pub equipment_paid_at_delivery: bool,
    /// Equipment without the opening's ceiling (PER-379, growth): the machines a business aims to hold are those
    /// its standing plan needs, or its replacement target where that is more; the policy's
    /// `maximum_installed_units` and `maximum_purchase_per_period` are not read. `false` keeps both and bytes.
    pub equipment_without_opening_ceiling: bool,
    /// Equipment from realized surplus (PER-379, accumulation): a process whose standing plan stands at what
    /// its installed equipment runs, and whose output on hand above its accepted orders is within its buffer,
    /// aims at as many machines more as its site's net income of the closed period pays for; and a site that
    /// does not sell a machine installs the units of it that it holds. `false` keeps the plan's aim and bytes.
    pub equipment_from_realized_surplus: bool,
    /// Public budgets follow receipts (PER-380): from its second period a public account that spends in order
    /// up to a cap offers its standing rows what it received in the closed period before (taxes and the payouts
    /// of what it owns), each row its share of the rows' amounts, as far as its cash pays; the close writes
    /// those receipts as the budget's `period_cap`. `false` keeps the opening's cap and bytes.
    pub public_budgets_follow_receipts: bool,
    /// An advance on equipment at the order (PER-379): with `equipment_paid_at_delivery`, the buyer of an
    /// equipment order pays its maker half the order's price when the order is placed and the rest when the
    /// maker sends; a maker returns the advance of the units withdrawn from it unsent as far as its cash pays,
    /// and the units whose advance it cannot return stay on order with it. `false` keeps part 2's payment and
    /// bytes.
    pub equipment_advance_at_order: bool,
    /// A budget for each need (PER-378): where a household bids for a need, in goods, utilities and local
    /// services alike, the most that bid spends is the posted cost of what it asks there (the quantity at the
    /// seller's posted price), or its cash where that is less, instead of its whole cash. The bid has no limit
    /// price; the rungs of its wants and their reserves are as before. `false` keeps the whole purse and bytes.
    pub households_budget_each_need: bool,
    /// A fund for equipment before the owners are paid (PER-370): at the close, before a workplace pays its
    /// owners, it sets aside the least of its net income of the period where that is above zero, the price of
    /// the machines its standing plan asks beyond those it holds, has on order and replaces, and its cash above
    /// the cash floor of its equipment policy. Its owners are paid, by the fraction, cap and floor as they stand, of
    /// the period's net income less the fund, from its cash above their floor less the fund; what was retained
    /// before is not paid out. The equipment decision expands from the fund, or from the retained earnings
    /// after the owners were paid where those are more, and does not read `expansion_earnings_fraction_bps`.
    /// `false` keeps the payout, the budget and bytes.
    pub equipment_fund_before_payout: bool,
    /// Restocking moves to a buyer's other makers (PER-370): with `restock_by_shares`, after every market of
    /// restocking has cleared by the shares, what a buyer was not sold of its dealt order of a good is asked of
    /// its other makers of that good that have units left and sold at their posted price, split over them by
    /// their rows' caps, as far as the buyer's cash above the rows' floor pays. A maker asked for more than it
    /// has left divides it among the buyers in proportion to what each asked. Each purchase is part of the
    /// buyer's one order with that maker. `false` keeps the shares alone and bytes.
    pub restock_moves_to_other_makers: bool,
    /// What moves goes first to the makers whose goods come soonest: with `restock_moves_to_other_makers`, what a buyer
    /// was not sold is asked of its makers whose ways take the fewest periods, none for a maker in its own place, and
    /// only what they did not sell is asked of the makers of the next periods (ADR392 B13, the rule ADR466 gives
    /// machines). `false` asks every maker that has units left at once and keeps bytes.
    pub restock_soonest_maker_first: bool,
    /// Public accounts spend their idle cash (PER-380): at each close a public account that spends in order up to a
    /// cap is given, as its budget for the next period, what it received in the closed period (as
    /// `public_budgets_follow_receipts` counts it) and a thirteenth of its cash above its floor and one period of
    /// its standing rows. Without `public_budgets_follow_receipts` the budget is never under the rows' amounts,
    /// so no row is offered less than its amount. The funding offers the budget to the rows in their proportions,
    /// as far as the account's cash pays. No stored field is added. `false` keeps the budgets and bytes.
    pub public_budgets_spend_idle_cash: bool,
    /// The restart's test of inputs reads every supplier (PER-370): a stopped workplace's input can be had from any
    /// of the suppliers its restocking rows name, each counted for the stock it holds and for what it plans to make
    /// less what its other buyers took, and a supplier that neither holds nor makes it counts for nothing instead
    /// of failing the test; a service's idle provider likewise counts for nothing. `false` reads a good's first
    /// restocking row alone, fails on an idle supplier, and keeps bytes.
    pub restart_reads_every_supplier: bool,
    /// The restart's test counts what buyers have on order with the workplace and it has not sent, beyond the stock
    /// it holds, as it counts what its markets turned away (D261225-stopped-plant-counts-orders-could-not R1). A
    /// maker of machines sells by order and has no market of the period, so without it such a maker was never found
    /// to have a buyer. Its test of inputs counts a supplier that lacks nothing but buyers for what all its machines
    /// could make, not for its plan alone, which follows what it sold (D261225-stopped-plant-counts-orders-could-not
    /// R2). `false` keeps bytes.
    pub restart_counts_orders_and_idle_machines: bool,
    /// The restart prices an input nobody offers at nothing (PER-370): a batch's cost counts an input that has no
    /// restocking row and no offer anywhere (a resource deposit) as free, so a maker that draws on one is tested
    /// for restart like every other. `false` leaves such a maker untested and keeps bytes.
    pub restart_prices_unoffered_input_free: bool,
    /// Owners put in the wages of a workplace without cash (PER-370), where the restart is asked: at the close, a
    /// maker that holds under one dollar, holds the stocked inputs of at least one batch and turned buyers away at
    /// its quote, and that the restart did not test, gets from the holder of its ownership claim, out of what is
    /// left of the owner's spare after the restart, the wages of the hours its plan asks for the next period that
    /// its inputs on hand can use, less its cash. It is capital put in, as the restart's is: never paid back,
    /// never earnings, no new claim. An owner whose spare does not cover it puts in nothing. `false` keeps bytes.
    pub owners_put_in_wages: bool,
    /// The opening has machines on order (PER-370): each process that buys machines opens with the order the
    /// purchase decision would place before the first period for the machines that age out in that period, run
    /// or idle (ADR371), under the identity of period 0, on the terms the policy asks of every equipment
    /// order (its ceiling, the buyer's free cash, its maker, and the money at the order). Read only when the
    /// opening is compiled. `false` opens with no order and keeps bytes.
    pub equipment_on_order_at_opening: bool,
    /// A merchant plans its next period's handling with room (PER-370): each product's units, what it handled
    /// and what buyers were priced out of, are raised by `MERCHANTS_PLAN_ROOM_PPM` parts in a million, rounded up,
    /// before they are turned into hours, as the national opening paces its shops. `false` plans the units
    /// themselves and keeps bytes.
    pub merchants_plan_room: bool,
    /// A merchant plans the hours its offer holds back (PER-370): beside the hours of a product handled in blocks
    /// of more than one unit, one hour for each order after the first that the product's household-goods market
    /// of the closed period took (a rung of a bid is an order), since the offer holds those hours back so that
    /// orders charged apart never take more than the shop holds. `false` plans the units' hours alone and keeps
    /// bytes.
    pub merchants_plan_held_back: bool,
    /// Machines are ordered ahead (PER-370): a purchase decision counts the machines that age out within the next
    /// two periods, run or idle (ADR371), as not held, so
    /// it orders them before they end, on the terms of any order (its ceiling, the buyer's free cash and its
    /// budget). `false` orders a machine once it has ended and keeps bytes.
    pub equipment_ordered_ahead: bool,
    /// Mechanization on reinvestment (PER-388): a business that reinvests realized surplus may take one step along
    /// its process's range in `mechanization`, which cuts the hours of a batch and is set when decided to cut what a
    /// unit costs at the business's own prices by the range's cost cut, once its industry has opened the step by
    /// building machines. It is its own reinvestment act and does not ask for `equipment_from_realized_surplus`. `false` has no
    /// ranges, never steps and keeps bytes.
    pub mechanize_on_reinvest: bool,
    /// The mechanization range of each process that may step, in process order, each process once and each with
    /// machines. Empty without `mechanize_on_reinvest`.
    pub mechanization: Vec<MechanizationRange>,
    /// The industry of each equipment definition a range's process is bound to, in definition order: the machines
    /// it held at the opening and the share of them it must build to open each next step. Empty without
    /// `mechanize_on_reinvest`.
    pub mechanization_industries: Vec<MechanizationIndustry>,
    /// Services follow the hours worked (PER-395): a workplace whose people withheld hours this period (PF2) bids
    /// to its service providers only for the share of its requirement that the hours it kept can use, its
    /// requirement times its hours kept over its hours on the rolls, rounded down, so it does not pay for services
    /// that no one is at work to use. It still asks the whole, and each provider plans for what it held back, so
    /// the provider keeps its people for the workplace's return. A workplace with no hours withheld bids for its
    /// whole requirement. `false` bids for the whole requirement and keeps bytes.
    pub services_follow_hours_worked: bool,
    /// The bound on hiring reads the services a workplace was refused (D261225-workplace-refused-service-hires-less):
    /// a private maker that asked its providers of a service it uses for more than it got in the closed period hires
    /// for what it got and half of what it was refused, and for one batch at least. A public provider keeps its staff
    /// as before. It plans no more batches than it hires for, so it buys the services of those alone
    /// (D261229-a-refused-workplace-buys-for-the-hours-it-pays). Without it a maker counted on what every provider in
    /// the country plans, and went on paying a whole crew and its other services while it had no space to work in.
    /// `false` keeps bytes.
    pub hiring_reads_refused_services: bool,
    /// Workplaces' standing orders first (PER-395): in a service market whose supply covers less than half of what
    /// its buyers ask, each workplace's request for a service it uses is served at the posted price before anyone
    /// bids, as far as its cash above its floor pays; where they ask for more than is on offer, each gets its
    /// share of the supply by what it asked. The households and their wants then bid for what is left as before,
    /// and can still be gouged on it. So a workplace is not outbid for its inputs when little is made, and a cycle
    /// of makers that ran dry can restart on whatever little is made. A market short by less, and `false`, let
    /// every buyer bid together; `false` keeps bytes.
    pub services_serve_workplaces_first: bool,
    /// Bills between businesses (PER-393, credit step 1): at restocking a maker sells to a business buyer on terms
    /// out of its cash above its payroll floor, and the bill falls due at the next close's open, before wages.
    /// `false` sells for cash alone and keeps bytes.
    pub bills_between_businesses: bool,
    /// A maker's limits share one batch's margin (PER-370): the highest price a maker pays for an input is the
    /// input's quote times what a batch earns at its posted price less its wages, over what the batch's inputs cost
    /// at their quotes (the input at the quote it is bid at, each other input at its cheapest seller's), rounded
    /// down, so its limits for all the inputs of a batch together never pass what the batch earns less its wages;
    /// where the inputs all cost nothing, what the batch earns less its wages over its units of input. A limit is
    /// still never under the quote. `false` leaves each input the whole margin the other inputs leave at their
    /// quotes and keeps bytes.
    pub limits_share_the_margin: bool,
    /// A buyer with several makers of a good deals its gap over its rows in proportion to their
    /// caps (largest remainder), instead of filling them one after another in the order of the
    /// makers' ids. `false` keeps today's order of filling and bytes. Never encoded.
    pub restock_by_shares: bool,
    /// Employers move pay by A15 (ADR323, PF4): at a close staffed in place, a workplace that could not fill the
    /// hours it asked for raises its rate one step, unless it is a business that lost money in the closed period
    /// (ADR474). A workplace that lacks no hands, lost money in the closed period and whose place has as many people
    /// looking for work who would take its pay above their benefit as it keeps at work cuts its rate one step.
    /// Needs `SeekingInPlace`. `false` moves no pay and keeps bytes.
    pub employers_move_pay: bool,
    /// Makers even out their plans (ADR379): a maker of a good plans what it sent and what waits, and a fourth of
    /// the gap between its stock and its buffer, up or down, instead of the whole gap in one period. `false` keeps
    /// the whole gap and bytes.
    pub makers_close_the_gap_in_parts: bool,
    /// An owner restarts at the size it can pay (ADR380): where its spare does not cover the whole plan of a
    /// stopped workplace, it puts in its spare, if that covers one batch. Read only with `OwnerRestart`. `false`
    /// keeps the whole plan or nothing, and bytes.
    pub owners_restart_in_part: bool,
    /// Operating grants cover a shortfall (ADR381): from the second period, where budgets follow receipts or spend
    /// idle cash, a provider operating grant is offered no more than its recipient's cash lacks of the floor
    /// under which it pays its owners nothing and of its need of a period (the wages and inputs of its standing
    /// plan), read as its account funds, so a provider that holds both gets none. What the grants leave of the budget of an account without a debt
    /// book is offered to the account's household support rows in proportion to their amounts; an account with
    /// a book keeps it (ADR362 R3). Needs budgets that follow receipts or spend idle cash. `false` keeps bytes.
    pub public_grants_cover_shortfalls: bool,
    /// Owners are paid without a period cap (ADR381): a workplace pays its owners its fraction of what it earned in
    /// the period, after its fund for equipment, as far as its cash above its floor pays; the cap of its payout
    /// policy holds nothing back. `false` keeps the cap and bytes.
    pub payouts_without_period_cap: bool,
    /// A workplace saves for a machine only what it still lacks (ADR382): its fund counts the cash it holds above
    /// its equipment policy's floor and its need of a period, without the period's own income, against the price of
    /// the machines its plan asks. Read only with `equipment_fund_before_payout`. `false` sets aside up to the
    /// whole price each period, and keeps bytes.
    pub equipment_fund_counts_savings: bool,
    /// A budget for each want (ADR389): where a household bids for a want, in goods, utilities and local services
    /// alike, the most that rung spends, out of the money its reserve leaves, is what it asks there times the
    /// square root of the posted price and the price, and no more than twice its posted cost. The bid still has no
    /// limit price, so a short market's price rises as far as the shortage goes, and a want outbids a need. `false` lets a want bid all the money its reserve leaves, and keeps bytes.
    pub households_budget_each_want: bool,
    /// A limit on what one unit costs a household (ADR407): an account of many households bids as they do, so no
    /// rung of its bid buys at a price over what one of its households spends on the whole good: for a need what
    /// a household's ask of a period costs at the posted price, for a want twice that, and never under the posted
    /// price. What it does not spend stays its own. `false` lets the account put the budgets of all its households
    /// on one unit, and keeps bytes.
    pub households_limit_each_unit: bool,
    /// A shop's hands go where they pay (ADR409): a merchant short of hours or of room for what its buyers could
    /// pay for at the posted prices sells of each product what they pay for once every hour, or every gram of
    /// room, costs the same over the posted price, whichever product it goes to; and of what an account buys of a
    /// product at one seller, the units go to its need before any want of it. Each product's own price and what
    /// each account pays are found as before. `false` lets the first products of the order of paying take a
    /// merchant's whole hours and room, and an account's want take units its need went without; it keeps bytes.
    pub hands_go_where_they_pay: bool,
    /// A buyer of machines turns first to the maker whose machines come soonest (PER-388): where any maker with stock
    /// may fill an equipment order (`equipment_from_any_maker`), the makers its site has a way to are ranked by the
    /// periods the way takes, none for a maker in its own place, and only then by price. A new order goes to the
    /// soonest makers, whatever they hold, and an order its maker did not send whole turns to a later one when no
    /// sooner one has any stock (ADR466). `false` ranks every maker by its price alone, and keeps bytes.
    pub equipment_soonest_maker_first: bool,
    /// Growth out of surplus (ADR463): at the close and before its owners are paid, a business reckons what one more
    /// of its machines would earn a year on the money it ties up, at today's prices and with its own turnover. Where
    /// that is the terms' least or more and it sold what all its machines made, it saves for and orders more machines
    /// than its plan needs; where it is less, or machines stand idle, it lets a share of those that wear out go. The
    /// terms cap both a turn. Needs `equipment_fund_before_payout`. `None` keeps bytes.
    pub growth_out_of_surplus: Option<GrowthTerms>,
    /// Public debt (ADR362, PER-393 step 2): each account the terms name keeps a debt book, borrows the idle cash
    /// of its place's businesses when short, and pays its creditors or City PD's force first by its order. Needs
    /// budgets that follow receipts or spend idle cash. `None` keeps bytes.
    pub public_debt: Option<PublicDebtTerms>,
    /// The share market: at every close each company gets the price all its shares would fetch, worked out from the
    /// profit it makes, and so do the plants that owners in this country hold in each region abroad. It reads the
    /// period and moves no money. `None` keeps bytes.
    pub share_market: Option<ShareMarketTerms>,
    /// The rules of ADR314 this policy asks for, in the order of `AdjustmentRule`, each once.
    /// Empty keeps today's behaviour and bytes.
    pub adjustments: Vec<AdjustmentRule>,
    /// Each row's opening weight where an account's product has several sellers (C1), in canonical order
    /// (account, good, unit, seller). Empty keeps one row a product, today's bytes and today's play.
    pub household_shares: Vec<HouseholdPurchaseShare>,
    /// What each seller of such a product could make at the opening (C4), in canonical order (site, good,
    /// unit). Empty exactly when `household_shares` is.
    pub seller_reaches: Vec<SellerOpeningReach>,
}

impl MarketClearingPolicy {
    /// The product's place in the order, or `None` when it does not clear by price.
    #[must_use]
    pub fn place(&self, good: GoodId, unit: UnitId) -> Option<usize> {
        self.paying_order
            .iter()
            .position(|&(g, u)| g == good && u == unit)
    }

    /// One account's wants, in canonical order.
    ///
    /// It reads an admitted catalog, whose wants are in canonical order (sorted by account), so
    /// the account's rows are one contiguous run found by binary search. On a catalog that was not
    /// admitted the run is not defined.
    #[must_use]
    pub fn wants_of(&self, principal: FinalDemandPrincipalId) -> &[HouseholdWant] {
        let start = self
            .household_wants
            .partition_point(|row| row.principal_id < principal);
        let end = self
            .household_wants
            .partition_point(|row| row.principal_id <= principal);
        &self.household_wants[start..end]
    }

    /// The share rows of one account's product, in seller order (empty for a product with one row).
    ///
    /// It reads an admitted catalog, whose shares are in canonical order, so the rows are one
    /// contiguous run found by binary search.
    #[must_use]
    pub fn shares_of(
        &self,
        principal: FinalDemandPrincipalId,
        good: GoodId,
        unit: UnitId,
    ) -> &[HouseholdPurchaseShare] {
        let key = (principal, good, unit);
        let head = |row: &HouseholdPurchaseShare| (row.principal_id, row.good_id, row.unit_id);
        let start = self.household_shares.partition_point(|row| head(row) < key);
        let end = self
            .household_shares
            .partition_point(|row| head(row) <= key);
        &self.household_shares[start..end]
    }

    /// One seller's opening reach for a product, or `None` when the seller has no row.
    #[must_use]
    pub fn reach_of(&self, site: SiteId, good: GoodId, unit: UnitId) -> Option<u64> {
        self.seller_reaches
            .binary_search_by_key(&(site, good, unit), |row| {
                (row.site_id, row.good_id, row.unit_id)
            })
            .ok()
            .map(|index| self.seller_reaches[index].opening_reach)
    }
}

/// One buyer's bid in one market.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarketBid {
    /// What the buyer asks for at the posted price, before any cash limit.
    pub wanted: u64,
    /// The money the buyer can commit now. Never negative.
    pub purse: Currency,
    /// The highest price a business pays. `None` for a household.
    pub limit: Option<Currency>,
}

/// The price of a market and what each buyer gets at it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketOutcome {
    /// The price every buyer pays.
    pub price: Currency,
    /// One quantity for each bid, in the bids' order.
    pub quantities: Vec<u64>,
    /// What the buyers could pay for at the posted price.
    pub demand_at_quote: u64,
}

/// A bid with its limit read against the quote, in micro-units.
#[derive(Clone, Copy)]
struct Reading {
    wanted: u64,
    purse: i128,
    limit: Option<i128>,
}

impl Reading {
    /// What the buyer can pay for at price `p` (positive micro-units).
    fn can_pay(self, p: i128) -> Result<u64, MaterialCircuitError> {
        if self.limit.is_some_and(|limit| p > limit) {
            return Ok(0);
        }
        let by_purse = self.purse / p;
        u64::try_from(by_purse.min(i128::from(self.wanted)))
            .map_err(|_| MaterialCircuitError::Arithmetic)
    }
}

fn demand(readings: &[Reading], p: i128) -> Result<u128, MaterialCircuitError> {
    readings.iter().try_fold(0_u128, |sum, reading| {
        sum.checked_add(u128::from(reading.can_pay(p)?))
            .ok_or(MaterialCircuitError::Arithmetic)
    })
}

fn quantities_at(readings: &[Reading], p: i128) -> Result<Vec<u64>, MaterialCircuitError> {
    readings.iter().map(|reading| reading.can_pay(p)).collect()
}

/// The least price in `[lo, hi]` at which the demand no longer exceeds `supply`.
fn least_price_within(
    readings: &[Reading],
    supply: u128,
    mut lo: i128,
    mut hi: i128,
) -> Result<i128, MaterialCircuitError> {
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if demand(readings, mid)? <= supply {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    Ok(lo)
}

/// Shares what is left among the buyers who fall away at a step, by their margins, and gives the
/// last indivisible units to the buyers in order.
fn share_step(
    readings: &[Reading],
    supply: u64,
    stop: i128,
) -> Result<Vec<u64>, MaterialCircuitError> {
    let below = quantities_at(
        readings,
        stop.checked_sub(1)
            .ok_or(MaterialCircuitError::Arithmetic)?,
    )?;
    let base = quantities_at(readings, stop)?;
    share_margins(&base, &below, supply)
}

/// Gives each buyer its quantity at the stop (`base`), then shares the `supply` left among the
/// buyers by the margin between their quantity just below the stop and at it.
pub(super) fn share_margins(
    base: &[u64],
    below: &[u64],
    supply: u64,
) -> Result<Vec<u64>, MaterialCircuitError> {
    let base_sum: u128 = base.iter().map(|&q| u128::from(q)).sum();
    let rest = u128::from(supply)
        .checked_sub(base_sum)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let margins: Vec<u128> = below
        .iter()
        .zip(base)
        .map(|(&high, &low)| u128::from(high.saturating_sub(low)))
        .collect();
    let total: u128 = margins.iter().sum();
    if total == 0 {
        return Ok(base.to_vec());
    }
    let mut shares = Vec::with_capacity(margins.len());
    for &margin in &margins {
        let product = rest
            .checked_mul(margin)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        shares.push(product / total);
    }
    let mut left = rest - shares.iter().sum::<u128>();
    let mut grants = Vec::with_capacity(base.len());
    for ((&low, &margin), share) in base.iter().zip(&margins).zip(shares) {
        let extra = (margin - share).min(left);
        left -= extra;
        grants.push(add_units(low, share + extra)?);
    }
    Ok(grants)
}

fn add_units(quantity: u64, units: u128) -> Result<u64, MaterialCircuitError> {
    u64::try_from(u128::from(quantity) + units).map_err(|_| MaterialCircuitError::Arithmetic)
}

fn read_bids(quote: i128, bids: &[MarketBid]) -> Result<Vec<Reading>, MaterialCircuitError> {
    bids.iter()
        .map(|bid| {
            let purse = bid.purse.micro_units();
            if purse < 0 {
                return Err(MaterialCircuitError::MarketClearingInvariant);
            }
            Ok(Reading {
                wanted: bid.wanted,
                purse,
                limit: bid.limit.map(|limit| limit.micro_units().max(quote)),
            })
        })
        .collect()
}

/// Finds the price of one market and each buyer's quantity.
///
/// # Errors
/// `MarketClearingInvariant` for a quote that is not positive or a negative purse;
/// `Arithmetic` on overflow, or when the demand at the quote does not fit `u64`.
pub fn clear_market(
    supply: u64,
    quote: Currency,
    bids: &[MarketBid],
) -> Result<MarketOutcome, MaterialCircuitError> {
    let quote_micro = quote.micro_units();
    if quote_micro <= 0 {
        return Err(MaterialCircuitError::MarketClearingInvariant);
    }
    let readings = read_bids(quote_micro, bids)?;
    let at_quote = demand(&readings, quote_micro)?;
    let demand_at_quote = u64::try_from(at_quote).map_err(|_| MaterialCircuitError::Arithmetic)?;
    let sold_at = |price: i128, quantities: Vec<u64>| MarketOutcome {
        price: Currency::from_micro_units(price),
        quantities,
        demand_at_quote,
    };
    if at_quote <= u128::from(supply) {
        return Ok(sold_at(quote_micro, quantities_at(&readings, quote_micro)?));
    }
    if supply == 0 {
        return Ok(sold_at(quote_micro, vec![0; readings.len()]));
    }
    let deepest = readings
        .iter()
        .map(|reading| reading.purse.min(reading.limit.unwrap_or(i128::MAX)))
        .max()
        .unwrap_or(0);
    let ceiling = deepest
        .checked_add(1)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let above_quote = quote_micro
        .checked_add(1)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let stop = least_price_within(
        &readings,
        u128::from(supply),
        above_quote,
        ceiling.max(above_quote),
    )?;
    if demand(&readings, stop)? == u128::from(supply) {
        return Ok(sold_at(stop, quantities_at(&readings, stop)?));
    }
    let below_stop = stop
        .checked_sub(1)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(sold_at(below_stop, share_step(&readings, supply, stop)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEEP: i128 = 1_000_000_000_000_000;

    fn bid(wanted: u64, purse: i128, limit: Option<i128>) -> MarketBid {
        MarketBid {
            wanted,
            purse: Currency::from_micro_units(purse),
            limit: limit.map(Currency::from_micro_units),
        }
    }

    fn run(supply: u64, quote: i128, bids: &[MarketBid]) -> (i128, Vec<u64>, u64) {
        let outcome = clear_market(supply, Currency::from_micro_units(quote), bids)
            .expect("the market clears");
        (
            outcome.price.micro_units(),
            outcome.quantities,
            outcome.demand_at_quote,
        )
    }

    fn three() -> Vec<MarketBid> {
        vec![
            bid(100, 7_500_000_000, None),
            bid(100, 11_250_000_000, None),
            bid(100, DEEP, None),
        ]
    }

    #[test]
    fn enough_for_all_sells_at_the_quote() {
        assert_eq!(
            run(300, 75_000_000, &three()),
            (75_000_000, vec![100, 100, 100], 300)
        );
    }

    #[test]
    fn a_fifth_short() {
        assert_eq!(
            run(240, 75_000_000, &three()),
            (132_352_942, vec![56, 84, 100], 300)
        );
    }

    #[test]
    fn half_short() {
        assert_eq!(
            run(150, 75_000_000, &three()),
            (362_903_226, vec![20, 30, 100], 300)
        );
    }

    #[test]
    fn equal_purses_share() {
        let bids = vec![bid(4, 300_000_000, None); 3];
        assert_eq!(run(5, 75_000_000, &bids), (150_000_000, vec![2, 2, 1], 12));
    }

    #[test]
    fn nothing_on_offer_sells_nothing() {
        let bids = vec![bid(100, 7_500_000_000, None), bid(100, DEEP, None)];
        assert_eq!(run(0, 75_000_000, &bids), (75_000_000, vec![0, 0], 200));
    }

    fn limited() -> Vec<MarketBid> {
        vec![
            bid(100, DEEP, Some(106_000_000)),
            bid(100, DEEP, Some(245_000_000)),
            bid(50, 5_000_000_000, None),
        ]
    }

    #[test]
    fn a_business_stops_at_its_limit() {
        assert_eq!(
            run(120, 100_000_000, &limited()),
            (238_095_239, vec![0, 100, 20], 250)
        );
    }

    #[test]
    fn businesses_below_cost_share_at_the_quote() {
        let bids = vec![bid(100, DEEP, Some(40_000_000)); 2];
        assert_eq!(
            run(60, 100_000_000, &bids),
            (100_000_000, vec![30, 30], 200)
        );
    }

    fn stepped() -> Vec<MarketBid> {
        vec![
            bid(10, 1_000_000_000_000, Some(100_000_000)),
            bid(10, 1_000_000_000_000, Some(100_000_000)),
            bid(4, 400_000_000, None),
        ]
    }

    #[test]
    fn a_step_at_the_quote_shares_what_is_left() {
        assert_eq!(
            run(7, 100_000_000, &stepped()),
            (100_000_000, vec![3, 1, 3], 24)
        );
    }

    #[test]
    fn a_limit_under_the_quote_never_outbids() {
        let bids = vec![
            bid(10, 1_000_000_000_000, Some(40_000_000)),
            bid(10, 1_000_000_000_000, Some(150_000_000)),
        ];
        assert_eq!(run(4, 100_000_000, &bids), (150_000_000, vec![0, 4], 20));
    }

    #[test]
    fn one_unit_and_three_purses() {
        let bids = vec![
            bid(1000, 3_000_000_000, None),
            bid(1000, 9_000_000_000, None),
            bid(1000, 500_000_000, None),
        ];
        assert_eq!(
            run(1, 280_000_000, &bids),
            (4_500_000_001, vec![0, 1, 0], 43)
        );
    }

    #[test]
    fn one_buyer_wants_more_than_there_is() {
        let bids = vec![bid(1000, 9_000_000_000, None)];
        assert_eq!(run(10, 280_000_000, &bids), (818_181_819, vec![10], 32));
    }

    #[test]
    fn an_empty_purse_does_not_bid() {
        let bids = vec![
            bid(5, 0, None),
            bid(5, 1_400_000_000, None),
            bid(5, 560_000_000, None),
        ];
        assert_eq!(run(3, 280_000_000, &bids), (466_666_667, vec![0, 2, 1], 7));
    }

    #[test]
    fn food_at_the_scale_of_wayne() {
        let bids = vec![
            bid(456_528, 127_827_840_000_000, None),
            bid(50_726, 56_813_120_000_000, None),
            bid(173_993, 24_359_020_000_000, None),
            bid(19_334, 16_240_560_000_000, None),
        ];
        assert_eq!(
            run(400_000, 280_000_000, &bids),
            (461_254_209, vec![277_130, 50_726, 52_810, 19_334], 613_584)
        );
    }

    #[test]
    fn a_very_deep_purse_does_not_overflow() {
        let bids = vec![
            bid(2_000_000, 1_000_000_000_000_000_000_000_000, None),
            bid(2_000_000, 150_000_000_000_000, None),
        ];
        assert_eq!(
            run(1_000_000, 75_000_000, &bids),
            (999_999_000_001_000_000, vec![1_000_000, 0], 4_000_000)
        );
    }

    #[test]
    fn the_laws_hold_on_every_small_market() {
        let markets: [(i128, Vec<MarketBid>); 3] = [
            (100_000_000, limited()),
            (75_000_000, vec![bid(4, 300_000_000, None); 3]),
            (100_000_000, stepped()),
        ];
        for (quote, bids) in &markets {
            let at_quote = run(0, *quote, bids).2;
            let mut previous_price = 0;
            for supply in 0..=at_quote + 2 {
                let (price, quantities, _) = run(supply, *quote, bids);
                assert_eq!(
                    quantities.iter().sum::<u64>(),
                    supply.min(at_quote),
                    "everything on offer is sold"
                );
                assert!(price >= *quote);
                for (bid, &quantity) in bids.iter().zip(&quantities) {
                    assert!(quantity <= bid.wanted);
                    assert!(i128::from(quantity) * price <= bid.purse.micro_units());
                    if quantity > 0 {
                        assert!(bid
                            .limit
                            .is_none_or(|l| l.micro_units().max(*quote) >= price));
                    }
                }
                if supply >= 2 {
                    assert!(
                        price <= previous_price,
                        "more supply never raises the price"
                    );
                }
                previous_price = price;
            }
        }
    }

    #[test]
    fn a_bad_quote_or_purse_is_refused() {
        let bids = vec![bid(1, 10, None)];
        assert_eq!(
            clear_market(1, Currency::from_micro_units(0), &bids),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
        let negative = vec![bid(1, -1, None)];
        assert_eq!(
            clear_market(1, Currency::from_micro_units(5), &negative),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
    }

    #[test]
    fn wants_beyond_u64_are_refused_not_wrapped() {
        let bids = vec![bid(u64::MAX, DEEP * DEEP, None); 2];
        assert_eq!(
            clear_market(1, Currency::from_micro_units(1), &bids),
            Err(MaterialCircuitError::Arithmetic)
        );
    }

    #[test]
    fn a_quote_at_the_top_of_the_range_is_refused_not_panicked() {
        let bids = vec![bid(1, i128::MAX, None); 2];
        assert_eq!(
            clear_market(1, Currency::from_micro_units(i128::MAX), &bids),
            Err(MaterialCircuitError::Arithmetic)
        );
    }
}
