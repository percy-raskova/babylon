//! The world read economy by economy (PER-378): the counties, each of the twelve regions abroad, and the
//! dependencies together, each against its own first period, and what crosses each border.
//!
//! The reading takes the opening, the catalog, the state after a close and that close's receipts, so it reads
//! the game's own tick and any bench alike. It never asserts and changes nothing.
//!
//! Per economy and period: the hours worked (`used_hours` of the labour-use receipts), the wages accrued by its
//! employers, its output valued at the posted price each workplace had at the opening, and its money (cash, with
//! a purchase reserve counted to its buyer and a payroll reserve to its employer). Per ordered pair of
//! economies: what the buyers of one paid at delivery to the sellers of the other, what was paid across in cash
//! transfers (taxes, payouts, public transfers), and the direct hours carried by the delivered sales. The direct
//! hours of a sale are its amount times the hours its seller worked per dollar of output that period: labour
//! of the seller's own workplace only, not the hours carried in its inputs. That ratio across a border is the
//! first, direct reading of unequal exchange; the hours carried in inputs wait for the recorded-labor ledger.
//!
//! Whole numbers: money as `i128` micros, hours as `u128`.
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CircuitAccounting, FinalDemandPrincipalId, GoodId,
    LaborUseReceipt, MaterialCatalog, MaterialCircuitState, MonetaryCircuit, MoneyLocation,
    MoneyTransferPurpose, MoneyTransferReceipt, OutboundOrderId, ProcessId, ProductionReceipt,
    ShiftId, SiteId, UnitId, WageAccrualReceipt,
};
use babylon_persistence::economic_catalog::EconomicOpening;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The economies, in the order of the print: the counties, the twelve regions, the dependencies.
pub const ECONOMIES: usize = 14;
const COUNTIES: usize = 0;
const DEPENDENCIES: usize = 13;

pub fn economy_of(location: EconomicLocation) -> usize {
    match location {
        EconomicLocation::County(_) => COUNTIES,
        EconomicLocation::Foreign(counterpart) => ForeignCounterpart::ALL
            .iter()
            .position(|c| *c == counterpart)
            .map_or(DEPENDENCIES, |i| i + 1),
        EconomicLocation::Dependency(_) => DEPENDENCIES,
    }
}

pub fn name(economy: usize) -> &'static str {
    match economy {
        COUNTIES => "counties",
        DEPENDENCIES => "dependencies",
        i => ForeignCounterpart::ALL[i - 1].as_str(),
    }
}

/// What one period gave, economy by economy and border by border.
#[derive(Clone, Default)]
pub struct WorldPeriod {
    pub period: u64,
    pub hours: [u128; ECONOMIES],
    pub wages: [i128; ECONOMIES],
    pub output: [i128; ECONOMIES],
    pub money: [i128; ECONOMIES],
    /// (buyer's economy, seller's economy) -> (paid at delivery, direct hours carried).
    pub sales: BTreeMap<(usize, usize), (i128, u128)>,
    /// (payer's economy, payee's economy) -> cash paid across, by kind.
    pub cash: BTreeMap<(usize, usize, &'static str), i128>,
    /// The counties' household members at work at the close, after the period's moves.
    pub counties_at_work: u64,
    /// Each workplace's hours worked, wages accrued and output at its opening price.
    pub by_site: BTreeMap<SiteId, (u128, i128, i128)>,
    /// (the counties' selling trade, buyer's economy abroad) -> paid at delivery.
    pub exports: BTreeMap<(&'static str, usize), i128>,
}

/// Who and where, read once from the opening; and what is carried between closes.
pub struct World {
    sites: BTreeMap<SiteId, usize>,
    functions: BTreeMap<SiteId, &'static str>,
    households: BTreeMap<FinalDemandPrincipalId, usize>,
    others: BTreeMap<AccountId, usize>,
    outputs: BTreeMap<ProcessId, (SiteId, GoodId, UnitId, u64)>,
    /// The posted price of each workplace's product at the opening, and of each product at its dearest.
    site_prices: BTreeMap<(SiteId, GoodId, UnitId), i128>,
    good_prices: BTreeMap<(GoodId, UnitId), i128>,
    buyers: BTreeMap<OutboundOrderId, AccountId>,
    /// The unit price of each purchase order, and each producing workplace's technique: the hours of labour of a
    /// batch over the units a batch makes (its first process with a labour coefficient).
    prices: BTreeMap<OutboundOrderId, i128>,
    technique: BTreeMap<SiteId, (u128, u128)>,
    employers: BTreeMap<ShiftId, AccountId>,
    pub periods: Vec<WorldPeriod>,
}

fn book(state: &MaterialCircuitState) -> &MonetaryCircuit {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the national campaign accounts in money")
    };
    economy
}

impl World {
    /// Reads the opening and the state at the opening (before the first close).
    pub fn read(
        opening: &EconomicOpening,
        catalog: &MaterialCatalog,
        open: &MaterialCircuitState,
    ) -> Self {
        let sites = opening
            .sites
            .iter()
            .map(|s| (s.site_id, economy_of(s.location)))
            .collect();
        let functions = opening
            .sites
            .iter()
            .map(|s| (s.site_id, s.function.source_key()))
            .collect();
        let households = opening
            .households
            .iter()
            .map(|h| (h.principal_id, economy_of(h.location)))
            .collect();
        let others = opening
            .institutions
            .locations
            .iter()
            .map(|row| (row.account, economy_of(row.location)))
            .collect();
        let outputs = catalog
            .process_outputs
            .iter()
            .map(|o| {
                (
                    o.process_id,
                    (o.site_id, o.good_id, o.unit_id, o.quantity_per_batch),
                )
            })
            .collect();
        let labour: BTreeMap<ProcessId, u64> = catalog
            .labor_coefficients
            .iter()
            .map(|c| (c.process_id, c.quantity_per_batch))
            .collect();
        let mut technique = BTreeMap::new();
        for o in &catalog.process_outputs {
            if let Some(hours) = labour.get(&o.process_id) {
                technique
                    .entry(o.site_id)
                    .or_insert((u128::from(*hours), u128::from(o.quantity_per_batch)));
            }
        }
        let mut site_prices = BTreeMap::new();
        let mut good_prices: BTreeMap<(GoodId, UnitId), i128> = BTreeMap::new();
        for offer in book(open).recurring.iter().flat_map(|r| r.offers.iter()) {
            let price = offer.unit_price.micro_units();
            site_prices.insert((offer.site_id, offer.good_id, offer.unit_id), price);
            let dearest = good_prices
                .entry((offer.good_id, offer.unit_id))
                .or_default();
            *dearest = (*dearest).max(price);
        }
        let mut world = Self {
            sites,
            functions,
            households,
            others,
            outputs,
            site_prices,
            good_prices,
            buyers: BTreeMap::new(),
            prices: BTreeMap::new(),
            technique,
            employers: BTreeMap::new(),
            periods: vec![],
        };
        world.note(open);
        world
    }

    fn note(&mut self, state: &MaterialCircuitState) {
        let snapshot = book(state).book.snapshot();
        for p in &snapshot.purchases {
            self.buyers.insert(p.order, p.buyer);
            self.prices.insert(p.order, p.unit_price.micro_units());
        }
        for s in &snapshot.shifts {
            self.employers.insert(s.id, s.employer);
        }
    }

    /// The economy of an account; an account the opening does not place is read as the counties'.
    fn of(&self, account: AccountId) -> usize {
        if let Some(e) = self.others.get(&account) {
            return *e;
        }
        match account {
            AccountId::Site(site) => self.sites.get(&site).copied().unwrap_or(COUNTIES),
            AccountId::Household(p) => self.households.get(&p).copied().unwrap_or(COUNTIES),
            _ => COUNTIES,
        }
    }

    fn holder(&self, location: MoneyLocation) -> Option<AccountId> {
        match location {
            MoneyLocation::Cash(account) => Some(account),
            MoneyLocation::PurchaseReserve(order) => self.buyers.get(&order).copied(),
            MoneyLocation::PayrollReserve(shift) => self.employers.get(&shift).copied(),
        }
    }

    /// Reads one close: the state after it and its receipts.
    pub fn close(
        &mut self,
        after: &MaterialCircuitState,
        labor_use: &[LaborUseReceipt],
        wage_accruals: &[WageAccrualReceipt],
        production: &[ProductionReceipt],
        transfers: &[MoneyTransferReceipt],
    ) {
        // Reservations of the period name their buyers and employers before the settlements read them.
        for t in transfers {
            match t.purpose {
                MoneyTransferPurpose::PurchaseReservation(order) => {
                    if let MoneyLocation::Cash(buyer) = t.debit.location {
                        self.buyers.insert(order, buyer);
                    }
                }
                MoneyTransferPurpose::ShiftReservation(shift) => {
                    if let MoneyLocation::Cash(employer) = t.debit.location {
                        self.employers.insert(shift, employer);
                    }
                }
                _ => {}
            }
        }
        let mut p = WorldPeriod {
            period: after.period - 1,
            ..WorldPeriod::default()
        };
        let mut site_hours: BTreeMap<SiteId, u128> = BTreeMap::new();
        for r in labor_use {
            let e = self.of(AccountId::Site(r.site_id));
            p.hours[e] += u128::from(r.used_hours);
            *site_hours.entry(r.site_id).or_default() += u128::from(r.used_hours);
        }
        for r in wage_accruals {
            p.wages[self.of(r.employer)] += r.amount.micro_units();
        }
        let mut site_output: BTreeMap<SiteId, i128> = BTreeMap::new();
        for r in production {
            let Some((site, good, unit, per_batch)) = self.outputs.get(&r.process_id).copied()
            else {
                continue;
            };
            let price = self
                .site_prices
                .get(&(site, good, unit))
                .or_else(|| self.good_prices.get(&(good, unit)))
                .copied()
                .unwrap_or(0);
            let units = i128::from(r.produced_batches) * i128::from(per_batch);
            let value = units * price;
            p.output[self.of(AccountId::Site(site))] += value;
            *site_output.entry(site).or_default() += value;
        }
        p.by_site = by_site(&site_hours, wage_accruals, &site_output);
        let snapshot = book(after).book.snapshot();
        for a in &snapshot.accounts {
            p.money[self.of(a.id)] += a.cash.micro_units();
        }
        for x in &snapshot.purchases {
            p.money[self.of(x.buyer)] += x.reserved_amount().expect("a reserve").micro_units();
        }
        for s in &snapshot.shifts {
            p.money[self.of(s.employer)] += s.reserved_amount().expect("a reserve").micro_units();
        }
        for t in transfers {
            let (Some(from), Some(to)) = (
                self.holder(t.debit.location),
                self.holder(t.credit.location),
            ) else {
                continue;
            };
            let (a, b) = (self.of(from), self.of(to));
            if a == b {
                continue;
            }
            let amount = t.credit.delta.micro_units();
            match t.purpose {
                MoneyTransferPurpose::DeliverySettlement(_) => {
                    let MoneyTransferPurpose::DeliverySettlement(order) = t.purpose else {
                        unreachable!()
                    };
                    let hours = match (to, self.prices.get(&order)) {
                        (AccountId::Site(seller), Some(price)) if *price > 0 => {
                            self.technique.get(&seller).map_or(0, |(labour, units)| {
                                let sold = u128::try_from(amount / price).unwrap_or(0);
                                sold * labour / units.max(&1)
                            })
                        }
                        _ => 0,
                    };
                    self.export(&mut p, to, (a, b), amount);
                    let row = p.sales.entry((a, b)).or_default();
                    row.0 += amount;
                    row.1 += hours;
                }
                MoneyTransferPurpose::Cash(purpose) => {
                    *p.cash.entry((a, b, cash_kind(purpose))).or_default() += amount;
                }
                MoneyTransferPurpose::WagePayment(_) => {
                    *p.cash.entry((a, b, "wages")).or_default() += amount;
                }
                _ => {}
            }
        }
        self.note(after);
        self.periods.push(p);
    }
}

impl World {
    /// A delivery a counties' workplace sold abroad, by its trade and the buyer's economy.
    fn export(
        &self,
        p: &mut WorldPeriod,
        seller: AccountId,
        (buyer, at): (usize, usize),
        paid: i128,
    ) {
        if let (AccountId::Site(site), true) = (seller, at == COUNTIES && buyer != COUNTIES) {
            let trade = self.functions.get(&site).copied().unwrap_or("?");
            *p.exports.entry((trade, buyer)).or_default() += paid;
        }
    }
}

fn cash_kind(purpose: CashTransferPurpose) -> &'static str {
    match purpose {
        CashTransferPurpose::Tax => "taxes",
        CashTransferPurpose::PublicTransfer => "public transfers",
        CashTransferPurpose::HouseholdTransfer => "household transfers",
        CashTransferPurpose::OwnershipDistribution => "payouts",
        CashTransferPurpose::CapitalContribution => "contributions",
        CashTransferPurpose::TransportService => "transport",
        CashTransferPurpose::MutualAid => "mutual aid",
        CashTransferPurpose::TradeCredit => "trade credit",
        CashTransferPurpose::TradeCreditPayment => "bills paid",
        CashTransferPurpose::OrganizationPayment => "organization payments",
        CashTransferPurpose::PublicDebtSale => "bonds sold",
        CashTransferPurpose::PublicDebtInterest => "bond interest",
        CashTransferPurpose::PublicDebtRepayment => "bonds repaid",
        CashTransferPurpose::Rent => "rent",
        CashTransferPurpose::RentWithheld => "rent withheld",
        CashTransferPurpose::RentReleased => "rent released",
        CashTransferPurpose::RentReturned => "rent returned",
        CashTransferPurpose::MortgagePayment => "mortgage payments",
        CashTransferPurpose::RentTake => "rent to owners",
        CashTransferPurpose::StreetSale => "street sales",
        CashTransferPurpose::Theft => "thefts",
        CashTransferPurpose::HomeLoanInterest => "home loan interest",
        CashTransferPurpose::HomeLoanPrincipal => "home loan repayments",
        CashTransferPurpose::HomePurchase => "homes bought",
    }
}

/// `numerator / denominator` to `places` decimals, rounded toward zero, in whole numbers; "-" over zero.
fn fixed(numerator: i128, denominator: i128, places: u32) -> String {
    if denominator == 0 {
        return "-".into();
    }
    let scale = 10_i128.pow(places);
    let scaled = numerator * scale / denominator;
    let sign = if scaled < 0 { "-" } else { "" };
    let value = scaled.unsigned_abs();
    let scale = scale.unsigned_abs();
    if places == 0 {
        return format!("{sign}{value}");
    }
    format!(
        "{sign}{}.{:0width$}",
        value / scale,
        value % scale,
        width = places as usize
    )
}

fn whole(value: u128) -> i128 {
    i128::try_from(value).expect("a reading fits i128")
}

/// Money in thousand millions of dollars.
fn bn(micros: i128) -> String {
    fixed(micros, 1_000_000_000_000_000, 3)
}

/// Hours carried per thousand dollars paid.
fn per_thousand(hours: u128, paid: i128) -> String {
    fixed(whole(hours) * 1_000_000_000, paid, 3)
}

fn economy_lines(out: &mut String, tag: &str, p: &WorldPeriod, base: &WorldPeriod) {
    for e in 0..ECONOMIES {
        let _ = writeln!(
            out,
            "WORLD {tag} {} {:<24} hours {:>12}m ({:>6}%) wages {:>12} ({:>6}%) output {:>12} ({:>6}%) money {:>12} ({:>6}%)",
            p.period,
            name(e),
            p.hours[e] / 1_000_000,
            fixed(whole(p.hours[e]) * 100, whole(base.hours[e]), 1),
            bn(p.wages[e]),
            fixed(p.wages[e] * 100, base.wages[e], 1),
            bn(p.output[e]),
            fixed(p.output[e] * 100, base.output[e], 1),
            bn(p.money[e]),
            fixed(p.money[e] * 100, base.money[e], 1),
        );
    }
}

fn border_lines(out: &mut String, tag: &str, p: &WorldPeriod) {
    for ((a, b), (paid, hours)) in &p.sales {
        let _ = writeln!(
            out,
            "BORDER {tag} {} sales {} -> {}: paid {} direct hours {}m ({} an hour per $1000)",
            p.period,
            name(*a),
            name(*b),
            bn(*paid),
            hours / 1_000_000,
            per_thousand(*hours, *paid)
        );
    }
    for ((a, b, kind), paid) in &p.cash {
        let _ = writeln!(
            out,
            "BORDER {tag} {} {kind} {} -> {}: {}",
            p.period,
            name(*a),
            name(*b),
            bn(*paid)
        );
    }
}

/// The counties against abroad in one line: members at work; what they pay abroad and the direct hours it buys;
/// what abroad pays them and the hours it buys; and the cash that crosses otherwise, net into the counties.
fn county_line(out: &mut String, tag: &str, p: &WorldPeriod) {
    let (mut bought, mut bought_hours, mut sold, mut sold_hours) = (0_i128, 0_u128, 0_i128, 0_u128);
    for ((buyer, seller), (paid, hours)) in &p.sales {
        if *buyer == COUNTIES && *seller != COUNTIES {
            bought += paid;
            bought_hours += hours;
        } else if *seller == COUNTIES && *buyer != COUNTIES {
            sold += paid;
            sold_hours += hours;
        }
    }
    let mut net: BTreeMap<&str, i128> = BTreeMap::new();
    for ((from, to, kind), paid) in &p.cash {
        if *to == COUNTIES && *from != COUNTIES {
            *net.entry(kind).or_default() += paid;
        } else if *from == COUNTIES && *to != COUNTIES {
            *net.entry(kind).or_default() -= paid;
        }
    }
    let cash: Vec<String> = net.iter().map(|(k, v)| format!("{k} {}", bn(*v))).collect();
    let _ = writeln!(
        out,
        "COUNTIES {tag} {} at_work {} bought_abroad {} hours {}m sold_abroad {} hours {}m balance {} cash_in {}",
        p.period,
        p.counties_at_work,
        bn(bought),
        bought_hours / 1_000_000,
        bn(sold),
        sold_hours / 1_000_000,
        bn(sold - bought),
        cash.join(", ")
    );
}

/// Unequal exchange, direct: per pair of economies over the whole run, the hours each side's money buys of the
/// other's labour, and their ratio. Above 1, the first economy gets more hours a dollar than it gives.
fn exchange_lines(out: &mut String, tag: &str, world: &World) {
    let mut totals: BTreeMap<(usize, usize), (i128, u128)> = BTreeMap::new();
    for p in &world.periods {
        for (k, v) in &p.sales {
            let t = totals.entry(*k).or_default();
            t.0 += v.0;
            t.1 += v.1;
        }
    }
    for ((buyer, seller), (paid, hours)) in &totals {
        if buyer > seller {
            continue;
        }
        let back = totals.get(&(*seller, *buyer)).copied().unwrap_or((0, 0));
        // (hours / paid) / (back hours / back paid), in whole numbers.
        let ratio = fixed(whole(*hours) * back.0, *paid * whole(back.1), 3);
        let _ = writeln!(
            out,
            "EXCHANGE {tag} {} <-> {}: {} pays {} for {} hours per $1000; {} pays {} for {}; ratio {ratio}",
            name(*buyer),
            name(*seller),
            name(*buyer),
            bn(*paid),
            per_thousand(*hours, *paid),
            name(*seller),
            bn(back.0),
            per_thousand(back.1, back.0),
        );
    }
}

/// The largest change from one period to the next, in tenths of a percent of the earlier period, signed.
fn swing(values: &[i128]) -> String {
    let mut largest = (0_i128, 1_i128);
    for w in values.windows(2) {
        if w[0] != 0 && ((w[1] - w[0]) * largest.1).abs() > (largest.0 * w[0]).abs() {
            largest = (w[1] - w[0], w[0]);
        }
    }
    fixed(largest.0 * 100, largest.1, 1)
}

fn summary_lines(out: &mut String, tag: &str, world: &World) {
    for e in 0..ECONOMIES {
        let series: [(&str, Vec<i128>); 4] = [
            (
                "hours",
                world.periods.iter().map(|p| whole(p.hours[e])).collect(),
            ),
            ("wages", world.periods.iter().map(|p| p.wages[e]).collect()),
            (
                "output",
                world.periods.iter().map(|p| p.output[e]).collect(),
            ),
            ("money", world.periods.iter().map(|p| p.money[e]).collect()),
        ];
        let mut line = format!("SUMMARY {tag} {:<24}", name(e));
        for (label, values) in series {
            let first = values[0];
            let last = values.last().copied().unwrap_or(0);
            let lowest = values.iter().copied().min().unwrap_or(0);
            let _ = write!(
                line,
                " {label}: last {}% low {}% swing {}%;",
                fixed(last * 100, first, 1),
                fixed(lowest * 100, first, 1),
                swing(&values)
            );
        }
        let _ = writeln!(out, "{line}");
    }
}

/// The print: each economy's line per period, then each border's; then the direct exchange of hours per pair of
/// economies over the run, and each economy's summary against its first period with the lowest share each
/// series reached and the largest swing from one period to the next.
pub fn report(world: &World, tag: &str) -> String {
    let mut out = String::new();
    let Some(base) = world.periods.first() else {
        return out;
    };
    for p in &world.periods {
        economy_lines(&mut out, tag, p, base);
        border_lines(&mut out, tag, p);
        county_line(&mut out, tag, p);
    }
    exchange_lines(&mut out, tag, world);
    summary_lines(&mut out, tag, world);
    trade_lines(&mut out, tag, world);
    county_trade_lines(&mut out, tag, world);
    out
}

fn by_site(
    hours: &BTreeMap<SiteId, u128>,
    wage_accruals: &[WageAccrualReceipt],
    output: &BTreeMap<SiteId, i128>,
) -> BTreeMap<SiteId, (u128, i128, i128)> {
    let mut found: BTreeMap<SiteId, (u128, i128, i128)> = BTreeMap::new();
    for (site, h) in hours {
        found.entry(*site).or_default().0 += h;
    }
    for r in wage_accruals {
        if let AccountId::Site(site) = r.employer {
            found.entry(site).or_default().1 += r.amount.micro_units();
        }
    }
    for (site, o) in output {
        found.entry(*site).or_default().2 += o;
    }
    found
}

/// The counties' hours, wages and output by trade in each of the first eight periods, summed over their
/// workplaces.
fn county_trade_lines(out: &mut String, tag: &str, world: &World) {
    for p in world.periods.iter().take(8) {
        let mut by_trade: BTreeMap<&str, (u128, i128, i128)> = BTreeMap::new();
        for (site, (hours, wages, output)) in &p.by_site {
            if world.sites.get(site).copied() != Some(COUNTIES) {
                continue;
            }
            let row = by_trade
                .entry(world.functions.get(site).copied().unwrap_or("?"))
                .or_default();
            row.0 += hours;
            row.1 += wages;
            row.2 += output;
        }
        for (trade, (hours, wages, output)) in by_trade {
            let _ = writeln!(
                out,
                "CTRADE {tag} {} {:<24} hours {:>10}m wages {:>10} output {:>10}",
                p.period,
                trade,
                hours / 1_000_000,
                bn(wages),
                bn(output),
            );
        }
        for ((trade, buyer), paid) in &p.exports {
            let _ = writeln!(
                out,
                "CEXPORT {tag} {} {:<24} -> {:<24} paid {:>10}",
                p.period,
                trade,
                name(*buyer),
                bn(*paid),
            );
        }
    }
}

/// Each workplace abroad's hours, wages and output by trade in the first, second and last period, with its wages
/// over its output.
fn trade_lines(out: &mut String, tag: &str, world: &World) {
    let last = world.periods.len().saturating_sub(1);
    for index in [0, 1, last] {
        let Some(p) = world.periods.get(index) else {
            continue;
        };
        for (site, (hours, wages, output)) in &p.by_site {
            let economy = world.sites.get(site).copied().unwrap_or(0);
            if economy == COUNTIES {
                continue;
            }
            let ratio = if *output > 0 {
                fixed(*wages * 100, *output, 2)
            } else {
                "-".into()
            };
            let _ = writeln!(
                out,
                "TRADE {tag} {} {:<24} {:<24} hours {:>10}m wages {:>10} output {:>10} wages/output {:>8}%",
                p.period,
                name(economy),
                world.functions.get(site).copied().unwrap_or("?"),
                hours / 1_000_000,
                bn(*wages),
                bn(*output),
                ratio,
            );
        }
    }
}
