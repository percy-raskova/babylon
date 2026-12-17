//! The tables of the first periods of the rebuilt country (Task 22 of the shared custom and own pace plan): after each
//! close, a line of the period, a line for each trade and ownership with a workplace (people, hours, the bound on
//! hiring and the gap by cause), and a line for each trade that makes a storable good. Read from the step's
//! published receipts and the state only. Whole numbers: hours, people and money are summed as `u128` or `i128`, a
//! division names its rounding (down), no floating point, and ordered maps only.
use super::country_bench::BenchPeriod;
use super::economy_health;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CashTransferPurpose, CommodityKind, FinalDemandPrincipalId,
    HiringLimit, MaterialCatalog, MaterialCircuitState, MoneyLocation, MoneyTransferPurpose,
    ProcessId, SiteId, UnitId,
};
use babylon_persistence::economic_catalog::EconomicOpening;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The function (as `format!("{:?}")` names it) of the public providers.
const PUBLIC_PROVISION: &str = "PublicProvisioning";
/// The function of the workplaces whose money cut the first close is held to.
const HOUSEHOLD_SERVICES: &str = "HouseholdServices";

/// What is read of the opening once: the counties' workplaces by trade and ownership, the counties' households,
/// and the processes that make a storable good.
pub struct Facts {
    /// The counties' workplaces: the trade as `bench_row` reads it, and whether a public claim owns the workplace.
    sites: BTreeMap<SiteId, (String, bool)>,
    households: BTreeSet<FinalDemandPrincipalId>,
    /// The trade of each workplace that has a process whose output is a storable good.
    storable: BTreeSet<String>,
    maker_of: BTreeMap<ProcessId, String>,
}

/// One workplace's labor unit at one close, before it is summed into a line.
#[derive(Default)]
struct Pair {
    offered: u128,
    planned: u128,
    used: u128,
    /// The bound's row for the next period, if the close wrote one: hours asked and allowed, rows by limit.
    asked: Option<u128>,
    allowed: u128,
    /// Hours the `Inputs` limit cut on the bound's rows (what `lines_of` adds to `cuts[2]`).
    inputs: u128,
}

/// The sums of one line (a trade of one ownership).
#[derive(Default)]
struct Line {
    sites: u64,
    open: u128,
    close: u128,
    laid: u128,
    offered: u128,
    planned: u128,
    used: u128,
    asked: u128,
    allowed: u128,
    /// By `HiringLimit` in the bound's own order (none, capacity, inputs, money, other): rows and hours cut.
    rows: [u64; 5],
    cut: [u128; 5],
    plan_gap: u128,
    above_offered: u128,
    offered_without_row: u128,
    /// The `Inputs` cut at pairs that asked above what their people offered (a), and at pairs allowed under the
    /// hours they used (b); a pair may count in both.
    inputs_above_offered: u128,
    inputs_under_used: u128,
    /// (a) split at the hours offered: the part of the cut above them (it lets nobody go) and the part under them.
    inputs_above_part: u128,
    inputs_under_part: u128,
}

/// What the plan's four bands read of one close.
#[derive(Default)]
pub struct Close {
    /// The counties' people at work at the close, from the record's `jobs`.
    pub at_work: u128,
    /// Per trade, its private workplaces' hours used and offered in the period.
    pub private_use: BTreeMap<String, (u128, u128)>,
    /// Hours the `Money` limit cut at the private workplaces of household services, and the hours they offered.
    pub money_cut_private_household_services: (u128, u128),
    /// Public providers: people let go at the close, and people they opened the period with.
    pub public_provision: (u128, u128),
    /// What the counties' households paid for what they bought (micros), and what their short markets were paid
    /// above posted prices, by moment (micros).
    pub bought: i128,
    pub above_posted: i128,
    pub above_by_moment: BTreeMap<String, i128>,
    /// The same sum for the sellers that are not the counties' workplaces.
    pub above_posted_elsewhere: i128,
    pub lines: Vec<String>,
}

/// `part` of `whole` in parts of a million, rounded down; 0 where `whole` is 0.
pub fn ppm(part: u128, whole: u128) -> u128 {
    (part * 1_000_000).checked_div(whole).unwrap_or(0)
}

/// Whether `part / whole` is at most `band` parts in a million, by cross product, with no rounding.
pub fn at_most(part: u128, whole: u128, band: u128) -> bool {
    part * 1_000_000 <= band * whole
}

/// Whether `part / whole` is at least `band` parts in a million, by cross product, with no rounding.
pub fn at_least(part: u128, whole: u128, band: u128) -> bool {
    part * 1_000_000 >= band * whole
}

/// A whole number divided by `scale`, written down with `decimals` figures after the point, rounded down.
fn fixed(value: u128, scale: u128, decimals: u32) -> String {
    let unit = 10_u128.pow(decimals);
    let whole = value / scale;
    let fraction = (value % scale) * unit / scale;
    format!("{whole}.{fraction:0width$}", width = decimals as usize)
}

/// Hours in millions with one decimal.
pub fn hours(value: u128) -> String {
    fixed(value, 1_000_000, 1)
}

/// People in thousands with one decimal.
pub fn people(value: u128) -> String {
    fixed(value, 1_000, 1)
}

/// Money in millions of dollars with three decimals (the amount is in millionths of a dollar).
pub fn money(micros: i128) -> String {
    let sign = if micros < 0 { "-" } else { "" };
    format!(
        "{sign}{}",
        fixed(micros.unsigned_abs(), 1_000_000_000_000, 3)
    )
}

/// The `Inputs` cut of one pair of a workplace and a labor unit, split two ways: (a) all of it where the hours asked
/// are above the hours offered, else 0; (b) all of it where the hours allowed are under the hours used, else 0. The
/// two are not parts of one whole: a pair may count in both.
fn inputs_cut_parts(
    offered: u128,
    used: u128,
    asked: u128,
    allowed: u128,
    inputs: u128,
) -> (u128, u128) {
    let above = if asked > offered { inputs } else { 0 };
    let under = if allowed < used { inputs } else { 0 };
    (above, under)
}

/// The `Inputs` cut of a pair that asked above what its people offered, split at the hours offered: the cut is the
/// top `inputs` hours of the ask, `(asked - inputs, asked]`, so its part above the hours offered is
/// `min(inputs, asked - offered)` and the rest is under them. Where the ask is not above the hours offered, `(0, 0)`.
fn inputs_cut_above_offered(offered: u128, asked: u128, inputs: u128) -> (u128, u128) {
    if asked <= offered {
        return (0, 0);
    }
    let above = inputs.min(asked - offered);
    (above, inputs - above)
}

fn percent(part: u128, whole: u128) -> String {
    format!("{} ppm", ppm(part, whole))
}

impl Facts {
    /// Reads the opening: the workplaces of the counties, their owners and the households.
    pub fn read(opening: &EconomicOpening, catalog: &MaterialCatalog) -> Self {
        let public: BTreeSet<SiteId> = opening
            .institutions
            .ownership
            .iter()
            .filter(|claim| matches!(claim.beneficiary, AccountId::Public(_)))
            .map(|claim| claim.issuer_site_id)
            .collect();
        let sites: BTreeMap<SiteId, (String, bool)> = opening
            .sites
            .iter()
            .filter(|site| economy_health::scope(&site.location.to_string()) == "domestic")
            .map(|site| {
                (
                    site.site_id,
                    (
                        format!("{:?}", site.function),
                        public.contains(&site.site_id),
                    ),
                )
            })
            .collect();
        let households = opening
            .households
            .iter()
            .filter(|h| economy_health::scope(&h.location.to_string()) == "domestic")
            .map(|h| h.principal_id)
            .collect();
        let kinds: BTreeMap<_, _> = catalog
            .commodities
            .iter()
            .map(|c| ((c.good_id, c.unit_id), c.kind))
            .collect();
        let mut maker_of = BTreeMap::new();
        let mut storable = BTreeSet::new();
        for output in &catalog.process_outputs {
            let is_storable = matches!(
                kinds.get(&(output.good_id, output.unit_id)),
                Some(CommodityKind::Storable { .. })
            );
            if let (true, Some((trade, _))) = (is_storable, sites.get(&output.site_id)) {
                maker_of.insert(output.process_id, trade.clone());
                storable.insert(trade.clone());
            }
        }
        Self {
            sites,
            households,
            storable,
            maker_of,
        }
    }

    pub fn trade(&self, site: SiteId) -> Option<&str> {
        self.sites.get(&site).map(|(trade, _)| trade.as_str())
    }

    pub fn is_public(&self, site: SiteId) -> bool {
        self.sites.get(&site).is_some_and(|(_, public)| *public)
    }

    /// The counties' households' money at a state, in micros.
    pub fn household_cash(&self, state: &MaterialCircuitState) -> i128 {
        economy_health::economy(state)
            .book
            .snapshot()
            .accounts
            .iter()
            .filter_map(|account| match account.id {
                AccountId::Household(principal) if self.households.contains(&principal) => {
                    Some(account.cash.micro_units())
                }
                _ => None,
            })
            .sum()
    }
}

/// What the counties' households did with money in the period, from the money transfers: net of what moved at
/// their cash, by kind. Buying is reservations less refunds (the settlement moves a reserve, not their cash).
#[derive(Default)]
struct Flows {
    buying: i128,
    wages: i128,
    payouts: i128,
    public: i128,
    tax: i128,
    other: i128,
}

fn household_flows(facts: &Facts, stepped: &BenchPeriod) -> Flows {
    let mut flows = Flows::default();
    for transfer in &stepped.receipts.money_transfers {
        for posting in [&transfer.debit, &transfer.credit] {
            let MoneyLocation::Cash(AccountId::Household(principal)) = posting.location else {
                continue;
            };
            if !facts.households.contains(&principal) {
                continue;
            }
            let delta = posting.delta.micro_units();
            let slot = match transfer.purpose {
                MoneyTransferPurpose::PurchaseReservation(_)
                | MoneyTransferPurpose::DeliverySettlement(_)
                | MoneyTransferPurpose::PurchaseRefund(_) => &mut flows.buying,
                MoneyTransferPurpose::WagePayment(_) => &mut flows.wages,
                MoneyTransferPurpose::Cash(CashTransferPurpose::OwnershipDistribution) => {
                    &mut flows.payouts
                }
                MoneyTransferPurpose::Cash(CashTransferPurpose::PublicTransfer) => {
                    &mut flows.public
                }
                MoneyTransferPurpose::Cash(CashTransferPurpose::Tax) => &mut flows.tax,
                _ => &mut flows.other,
            };
            *slot += delta;
        }
    }
    flows
}

/// How many of the short markets at the counties' workplaces cleared above their quote.
fn cleared_above_quote(facts: &Facts, stepped: &BenchPeriod) -> usize {
    stepped
        .market_clearings
        .iter()
        .filter(|c| facts.sites.contains_key(&c.site_id) && c.clearing_price > c.quote_price)
        .count()
}

/// The short markets of the period: the sum of what each was paid above its posted price, by moment, for the
/// sellers that are the counties' workplaces and for the others.
fn short_markets(
    facts: &Facts,
    stepped: &BenchPeriod,
) -> (usize, i128, BTreeMap<String, i128>, i128) {
    let (mut count, mut counties, mut elsewhere) = (0_usize, 0_i128, 0_i128);
    let mut by_moment: BTreeMap<String, i128> = BTreeMap::new();
    for clearing in &stepped.market_clearings {
        let above = i128::from(clearing.sold_quantity)
            * (clearing.clearing_price.micro_units() - clearing.quote_price.micro_units());
        if facts.sites.contains_key(&clearing.site_id) {
            count += 1;
            counties += above;
            *by_moment
                .entry(format!("{:?}", clearing.moment))
                .or_default() += above;
        } else {
            elsewhere += above;
        }
    }
    (count, counties, by_moment, elsewhere)
}

/// Each (workplace, labor unit)'s hours of the close, with the bound's row for the next period.
fn pairs(facts: &Facts, stepped: &BenchPeriod) -> BTreeMap<(SiteId, UnitId), Pair> {
    let mut found: BTreeMap<(SiteId, UnitId), Pair> = BTreeMap::new();
    for row in &stepped.receipts.labor_use {
        if facts.sites.contains_key(&row.site_id) {
            let pair = found.entry((row.site_id, row.unit_id)).or_default();
            pair.offered += u128::from(row.available_hours);
            pair.planned += u128::from(row.planned_hours);
            pair.used += u128::from(row.used_hours);
        }
    }
    found
}

fn limit_index(limit: HiringLimit) -> usize {
    match limit {
        HiringLimit::None => 0,
        HiringLimit::Capacity => 1,
        HiringLimit::Inputs => 2,
        HiringLimit::Money => 3,
        HiringLimit::Other => 4,
    }
}

/// The key of a line: the trade and whether it is a public workplace's.
type LineKey = (String, bool);

/// Sums the counties' workplaces into lines, with the bound's rows of the close: `stepped.adjustments` after step
/// `k` carry the period `k + 1`.
fn lines_of(facts: &Facts, stepped: &BenchPeriod) -> Result<BTreeMap<LineKey, Line>, String> {
    let mut by_pair = pairs(facts, stepped);
    let mut cuts: BTreeMap<(SiteId, UnitId), [u128; 5]> = BTreeMap::new();
    let mut rows: BTreeMap<(SiteId, UnitId), [u64; 5]> = BTreeMap::new();
    for adjustment in &stepped.adjustments {
        let AdjustmentReceipt::HiringBound(row) = adjustment else {
            continue;
        };
        if !facts.sites.contains_key(&row.site_id) {
            continue;
        }
        if row.period != stepped.period + 1 {
            return Err(format!(
                "a hiring bound of site {:?} reads period {}, after the close of period {}",
                row.site_id, row.period, stepped.period
            ));
        }
        let cut = row
            .asked_hours
            .checked_sub(row.bound_hours)
            .ok_or_else(|| {
                format!(
                    "the bound of site {:?} allows {} hours of the {} asked",
                    row.site_id, row.bound_hours, row.asked_hours
                )
            })?;
        let at = limit_index(row.limit);
        let pair = by_pair.entry((row.site_id, row.unit_id)).or_default();
        *pair.asked.get_or_insert(0) += u128::from(row.asked_hours);
        pair.allowed += u128::from(row.bound_hours);
        if row.limit == HiringLimit::Inputs {
            pair.inputs += u128::from(cut);
        }
        cuts.entry((row.site_id, row.unit_id)).or_default()[at] += u128::from(cut);
        rows.entry((row.site_id, row.unit_id)).or_default()[at] += 1;
    }
    let mut lines: BTreeMap<LineKey, Line> = BTreeMap::new();
    let key = |site: SiteId| -> Option<LineKey> {
        facts
            .trade(site)
            .map(|trade| (trade.to_owned(), facts.is_public(site)))
    };
    for (trade, public) in facts.sites.values() {
        lines.entry((trade.clone(), *public)).or_default().sites += 1;
    }
    for member in &stepped.receipts.staffing_members {
        if let Some(line) = key(member.site_id).and_then(|k| lines.get_mut(&k)) {
            line.open += u128::from(member.opening_employed);
            line.close += u128::from(member.closing_employed);
            line.laid += u128::from(member.separations);
        }
    }
    for ((site, unit), pair) in &by_pair {
        let Some(line) = key(*site).and_then(|k| lines.get_mut(&k)) else {
            continue;
        };
        line.offered += pair.offered;
        line.planned += pair.planned;
        line.used += pair.used;
        match pair.asked {
            Some(asked) => {
                line.asked += asked;
                line.allowed += pair.allowed;
                line.plan_gap += pair.offered.saturating_sub(asked);
                line.above_offered += asked.saturating_sub(pair.offered);
                let (above, under) =
                    inputs_cut_parts(pair.offered, pair.used, asked, pair.allowed, pair.inputs);
                line.inputs_above_offered += above;
                line.inputs_under_used += under;
                let (above_part, under_part) =
                    inputs_cut_above_offered(pair.offered, asked, pair.inputs);
                line.inputs_above_part += above_part;
                line.inputs_under_part += under_part;
            }
            None => line.offered_without_row += pair.offered,
        }
        for at in 0..5 {
            line.rows[at] += rows.get(&(*site, *unit)).map_or(0, |r| r[at]);
            line.cut[at] += cuts.get(&(*site, *unit)).map_or(0, |c| c[at]);
        }
    }
    for ((trade, public), line) in &lines {
        if line.inputs_above_part + line.inputs_under_part != line.inputs_above_offered {
            return Err(format!(
                "the inputs cut of {trade} (public {public}) above the hours offered {} and under them {} do not add to its (a), {}",
                line.inputs_above_part, line.inputs_under_part, line.inputs_above_offered
            ));
        }
    }
    Ok(lines)
}

fn trade_line(period: u64, key: &LineKey, line: &Line) -> String {
    let owner = if key.1 { "public" } else { "private" };
    let gap_other = line.cut[4];
    format!(
        "CLOSE {period} TRADE {} {owner}: {} workplaces; people (thousands) open {} close {} let go {}; hours (millions) offered {} planned {} used {}; bound for period {}: asked {} allowed {}; rows:cut by limit none {}:{} capacity {}:{} inputs {}:{} money {}:{} other {}:{}; GAP BY CAUSE (hours, millions) plan {} capacity {} inputs {} (of it at workplaces asking above what their people offered {}, at workplaces allowed under the hours they used {}) money {} other {} asked-above-offered {}; offered with no bound row {}",
        key.0,
        line.sites,
        people(line.open),
        people(line.close),
        people(line.laid),
        hours(line.offered),
        hours(line.planned),
        hours(line.used),
        period + 1,
        hours(line.asked),
        hours(line.allowed),
        line.rows[0],
        hours(line.cut[0]),
        line.rows[1],
        hours(line.cut[1]),
        line.rows[2],
        hours(line.cut[2]),
        line.rows[3],
        hours(line.cut[3]),
        line.rows[4],
        hours(line.cut[4]),
        hours(line.plan_gap),
        hours(line.cut[1]),
        hours(line.cut[2]),
        hours(line.inputs_above_offered),
        hours(line.inputs_under_used),
        hours(line.cut[3]),
        hours(gap_other),
        hours(line.above_offered),
        hours(line.offered_without_row),
    )
}

/// The hours the `Inputs` limit cut at the close, in all and by trade (both ownerships): `<h>/<a>/<b>` is the cut,
/// (a) the part at workplaces asking above what their people offered, (b) at workplaces allowed under the hours they
/// used. Printed, never asserted.
fn inputs_cut_line(period: u64, lines: &BTreeMap<LineKey, Line>) -> String {
    let mut by_trade: BTreeMap<&str, [u128; 5]> = BTreeMap::new();
    for ((trade, _), line) in lines {
        let sums = by_trade.entry(trade.as_str()).or_default();
        sums[0] += line.cut[2];
        sums[1] += line.inputs_above_offered;
        sums[2] += line.inputs_under_used;
        sums[3] += line.inputs_above_part;
        sums[4] += line.inputs_under_part;
    }
    let mut all = [0_u128; 5];
    let mut trades = String::new();
    for (trade, [h, a, b, x, y]) in &by_trade {
        for (sum, figure) in all.iter_mut().zip([h, a, b, x, y]) {
            *sum += figure;
        }
        let _ = write!(
            trades,
            " {trade} {}/{}/{} a={}+{}",
            hours(*h),
            hours(*a),
            hours(*b),
            hours(*x),
            hours(*y)
        );
    }
    format!(
        "CLOSE {period} INPUTS CUT (hours, millions): in all {}; at workplaces asking above what their people offered {}, of it above the hours offered {} (it lets nobody go) and under them {}; at workplaces allowed under the hours they used {}; by trade{trades}",
        hours(all[0]),
        hours(all[1]),
        hours(all[3]),
        hours(all[4]),
        hours(all[2]),
    )
}

/// A storable trade's batches, shipments, stock and machine orders at the close.
fn maker_line(facts: &Facts, period: u64, trade: &str, stepped: &BenchPeriod) -> String {
    let ours = |site: SiteId| facts.trade(site) == Some(trade);
    let (mut planned, mut run) = (0_u128, 0_u128);
    for row in &stepped.receipts.production {
        if ours(row.site_id)
            && facts
                .maker_of
                .get(&row.process_id)
                .is_some_and(|t| t == trade)
        {
            planned += u128::from(row.planned_batches);
            run += u128::from(row.produced_batches);
        }
    }
    let (mut shipped, mut waiting, mut stock, mut buffer, mut next) =
        (0_u128, 0_u128, 0_u128, 0_u128, 0_u128);
    for row in &stepped.receipts.production_plans {
        if ours(row.site_id)
            && facts
                .maker_of
                .get(&row.process_id)
                .is_some_and(|t| t == trade)
        {
            shipped += u128::from(row.dispatched_quantity);
            waiting += u128::from(row.unshipped_quantity);
            stock += u128::from(row.closing_output_stock);
            buffer += u128::from(row.output_buffer);
            next += u128::from(row.planned_batches);
        }
    }
    let (mut replace, mut add, mut admitted, mut paid) = (0_u128, 0_u128, 0_u128, 0_i128);
    for row in &stepped.receipts.investment {
        if ours(row.supplier_site_id) && facts.sites.contains_key(&row.site_id) {
            replace += u128::from(row.replacement_requested_units);
            add += u128::from(row.expansion_requested_units);
            admitted += u128::from(row.admitted_units);
            paid += i128::from(row.admitted_units) * row.unit_price.micro_units();
        }
    }
    format!(
        "CLOSE {period} MAKER {trade}: batches planned {planned} run {run}; units shipped {shipped} waiting on orders {waiting} closing stock {stock} output buffer {buffer}; batches planned for period {} {next}; machines the counties asked at this close: to replace {replace} to add {add}, admitted {admitted} for {} (millions of dollars)",
        period + 1,
        money(paid),
    )
}

/// The first of a period's two ends: people at work and let go, from the record's counties `jobs` "all" row.
fn jobs_all(row: &Value) -> Result<(u128, u128), String> {
    let all = &row["jobs"]["domestic"]["all"];
    let figure = |at: usize| {
        all[at]
            .as_u64()
            .map(u128::from)
            .ok_or_else(|| format!("the record's jobs.domestic.all[{at}] is no whole number"))
    };
    Ok((figure(2)?, figure(5)?))
}

/// Reads one closed period: the lines to print and the figures the bands read.
///
/// # Errors
/// A figure of the record that is no whole number, or a bound row that does not read the period after the close.
pub fn close(
    facts: &Facts,
    stepped: &BenchPeriod,
    row: &Value,
    cash: (i128, i128),
    freight: (usize, usize),
) -> Result<Close, String> {
    let period = stepped.period;
    let (at_work, let_go) = jobs_all(row)?;
    let flows = household_flows(facts, stepped);
    let (short, above, by_moment, elsewhere) = short_markets(facts, stepped);
    let above_quote = cleared_above_quote(facts, stepped);
    let mut found = Close {
        at_work,
        bought: -flows.buying,
        above_posted: above,
        above_by_moment: by_moment.clone(),
        above_posted_elsewhere: elsewhere,
        ..Close::default()
    };
    found.lines.push(format!(
        "CLOSE {period} PERIOD: counties' people at work at the close (thousands) {} let go at it {}; households bought {} paid in wages {} in payouts {} in public transfers {} paid in tax {} other {} (millions of dollars); households' money at the open {} at the close {}; short markets at the counties' workplaces {short} ({above_quote} of them cleared above their quote), paid above posted prices {} micros (moments {by_moment:?}), at the other sellers {elsewhere} micros; freight lots of the state {} and of the aid book {}",
        people(at_work),
        people(let_go),
        money(-flows.buying),
        money(flows.wages),
        money(flows.payouts),
        money(flows.public),
        money(-flows.tax),
        money(flows.other),
        money(cash.0),
        money(cash.1),
        above,
        freight.0,
        freight.1,
    ));
    let lines = lines_of(facts, stepped)?;
    for (key, line) in &lines {
        found.lines.push(trade_line(period, key, line));
        if !key.1 {
            let entry = found.private_use.entry(key.0.clone()).or_default();
            entry.0 += line.used;
            entry.1 += line.offered;
        }
        if key.0 == HOUSEHOLD_SERVICES && !key.1 {
            found.money_cut_private_household_services = (line.cut[3], line.offered);
        }
        if key.0 == PUBLIC_PROVISION {
            found.public_provision.0 += line.laid;
            found.public_provision.1 += line.open;
        }
    }
    for trade in &facts.storable {
        found.lines.push(maker_line(facts, period, trade, stepped));
    }
    found.lines.push(inputs_cut_line(period, &lines));
    Ok(found)
}

/// The text of the gap by cause for a reader of the print: where it is read from.
pub fn header() -> String {
    "FIRST-PERIODS tables: a line is read after the close it names. People leave one close after the cut that sets them free (staffing keeps the larger of this request and the last close's), so the gap of close k is read beside the people let go at close k + 1. Gap by cause, in hours: plan = hours offered in the period less hours asked, where that is above 0; capacity, inputs, money, other = the hours each limit of the bound cut; asked-above-offered = hours asked less hours offered, where that is above 0. Rows are the hiring bound's rows of the period k + 1 that close k wrote. The gap by cause and asked-above-offered are worked out for each pair of a workplace and a labor unit, and then summed: they equal the figures by workplace while a workplace has one labor unit. Of the hours the inputs limit cut, (a) is the cut at the pairs whose hours asked are above the hours their people offered, and (b) the cut at the pairs whose hours allowed are under the hours they used; a pair may count in both, so (a) and (b) are not parts of one whole. (a) is split at the hours offered: where a pair asked above them, the inputs cut is taken as the top of its ask, so its part above the hours offered (x, which lets nobody go) is the smaller of the cut and the ask less the hours offered, and the rest (y) is under them; each trade prints a=x+y. The period line counts every clearing at the counties' workplaces: each is a short market (demand at the quote above supply), and beside it how many cleared above their quote.".to_owned()
}

/// A band's line for the print: the figure and the band, in parts of a million.
pub fn band_line(name: &str, part: u128, whole: u128, band: u128, floor: bool) -> String {
    let mut text = String::new();
    let _ = write!(
        text,
        "FIRST-PERIODS BAND {name}: {} against the {} {band} ppm ({part} of {whole})",
        percent(part, whole),
        if floor { "floor" } else { "ceiling" },
    );
    text
}

/// What the design's 1% asks beside the figure: `above` of `paid`, in parts of a million.
pub fn short_line(close: &Close, label: &str) -> String {
    let paid = u128::try_from(close.bought).unwrap_or(0);
    let above = u128::try_from(close.above_posted).unwrap_or(0);
    format!(
        "FIRST-PERIODS {label}: short markets at the counties' workplaces were paid {} micros above posted prices, {} of what the counties' households paid for what they bought ({} micros); the design's 1% is 10000 ppm; the sellers abroad and in dependencies apart: {} micros",
        close.above_posted,
        percent(above, paid),
        close.bought,
        close.above_posted_elsewhere,
    )
}

#[cfg(test)]
mod tests {
    use super::{inputs_cut_above_offered, inputs_cut_parts};

    #[test]
    fn the_inputs_cut_above_offered_is_split_at_the_hours_offered() {
        let cases = [
            ((100, 120, 40), (20, 20)),
            ((100, 120, 10), (10, 0)),
            ((50, 60, 20), (10, 10)),
            // Asked under offered, and asked equal to offered: nothing is above.
            ((100, 90, 20), (0, 0)),
            ((100, 100, 10), (0, 0)),
        ];
        let (mut above, mut under, mut inputs) = (0_u128, 0_u128, 0_u128);
        for ((offered, asked, cut), expected) in cases {
            let found = inputs_cut_above_offered(offered, asked, cut);
            assert_eq!(
                found, expected,
                "offered {offered} asked {asked} inputs {cut}"
            );
            above += found.0;
            under += found.1;
            if asked > offered {
                inputs += cut;
            }
        }
        assert_eq!((above, under, inputs), (40, 30, 70));
    }

    #[test]
    fn the_inputs_cut_is_split_by_asked_and_used() {
        let cases = [
            ((100, 90, 120, 80, 40), (40, 40)),
            ((100, 100, 90, 70, 20), (0, 20)),
            ((50, 30, 60, 40, 20), (20, 0)),
            // The row's limit is `Money`: nothing was cut by Inputs.
            ((100, 80, 120, 110, 0), (0, 0)),
            // Asked equals offered and allowed equals used: neither counts.
            ((100, 90, 100, 90, 10), (0, 0)),
        ];
        let (mut above, mut under, mut inputs) = (0_u128, 0_u128, 0_u128);
        for ((offered, used, asked, allowed, cut), expected) in cases {
            let found = inputs_cut_parts(offered, used, asked, allowed, cut);
            assert_eq!(
                found, expected,
                "offered {offered} used {used} asked {asked} allowed {allowed} inputs {cut}"
            );
            above += found.0;
            under += found.1;
            inputs += cut;
        }
        assert_eq!((above, under, inputs), (60, 60, 90));
    }
}
