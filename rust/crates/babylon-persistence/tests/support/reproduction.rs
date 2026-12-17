//! Three readings of the rebuilt country against the second volume of Capital (PER-370), read after each close
//! and never asserted: (1) the balance of reproduction between the makers of means of production and the
//! makers of what households consume, (2) each business's money at the open against what the period asks it
//! to pay, (3) the prices of what was sold against the stock of money.
//!
//! Every figure is the engine's own: the postings of the step's money transfers, the book at the open, and the
//! step's receipts. A sale is the money a seller is paid at settlement. A workplace's sales are parted by who
//! bought: a workplace that is no merchant buys means of production (department I), a household buys
//! consumption (department II), and a merchant passes on, so a sale to it is parted as the merchant's own sales
//! are. A public transfer paid to a workplace is read as the public account buying what the workplace provides,
//! a sale to consumption. A workplace's wages, surplus, purchases and wear follow the parts of its sales; one that sold nothing
//! follows the name of what it makes. A merchant's wages and surplus are counted with what it sells; what it
//! buys to sell again is not means of production and is shown apart. Whole numbers: money is summed as `i128`
//! micros and printed in thousand millions of dollars with three decimals, rounded toward zero; a share is one
//! sum over another in parts in ten thousand; ordered maps only.
use super::country_bench::BenchPeriod;
use super::earnings::{self, EarningsCarried, EarningsFacts, EarningsPeriod};
use super::economy_health;
use super::money_by_holder::{self, HolderFacts, MAKERS, REGIONS};
use super::money_circuit;
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, MaterialCatalog, MaterialCircuitState, MoneyLocation,
    MoneyTransferPurpose, OrderId, OutboundOrderId, ShiftId, SiteId,
};
use babylon_persistence::economic_catalog::EconomicOpening;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

const TAG: &str = "REPRODUCTION";

/// The products whose makers are of department I when they sold nothing in the period.
const MEANS_OF_PRODUCTION: [&str; 4] = ["equipment", "materials", "resources", "business_services"];

/// What is read of the catalog once: what each workplace makes.
pub struct ReproductionFacts {
    /// The name of a workplace's product: its first process's, in the order of the process ids.
    products: BTreeMap<SiteId, String>,
    /// The workplaces that make a machine.
    equipment_makers: BTreeSet<SiteId>,
    /// What the readings of the earnings budget hold of the catalog.
    earnings: EarningsFacts,
}

impl ReproductionFacts {
    pub fn read(facts: &HolderFacts, catalog: &MaterialCatalog) -> Self {
        let mut outputs: Vec<_> = catalog.process_outputs.iter().collect();
        outputs.sort_by_key(|row| row.process_id);
        let mut products = BTreeMap::new();
        let mut equipment_makers = BTreeSet::new();
        for row in outputs {
            products
                .entry(row.site_id)
                .or_insert_with(|| facts.label(row.good_id, row.unit_id));
            if facts.is_equipment(row.good_id, row.unit_id) {
                equipment_makers.insert(row.site_id);
            }
        }
        Self {
            products,
            equipment_makers,
            earnings: EarningsFacts::read(catalog),
        }
    }

    /// The part of department II, in parts in a million, of a workplace that sold nothing.
    fn named_part(&self, site: SiteId) -> i128 {
        let means = self.equipment_makers.contains(&site)
            || self
                .products
                .get(&site)
                .is_some_and(|name| MEANS_OF_PRODUCTION.contains(&name.as_str()));
        if means {
            0
        } else {
            WHOLE
        }
    }
}

/// The orders that buy equipment, kept from one close to the next.
#[derive(Default)]
pub struct ReproductionCarried {
    equipment: BTreeSet<OrderId>,
    earnings: EarningsCarried,
}

impl ReproductionCarried {
    fn note(&mut self, facts: &HolderFacts, state: &MaterialCircuitState) {
        for row in &state.orders {
            if facts.is_equipment(row.good_id, row.unit_id) {
                self.equipment.insert(row.order_id);
            }
        }
    }
}

/// What is read of the state at the open of a period, before the step.
pub struct ReproductionOpen {
    period: u64,
    cash: BTreeMap<AccountId, i128>,
    stock: i128,
    buyers: BTreeMap<OutboundOrderId, AccountId>,
    employers: BTreeMap<ShiftId, AccountId>,
}

impl ReproductionOpen {
    pub fn read(
        facts: &HolderFacts,
        carried: &mut ReproductionCarried,
        state: &MaterialCircuitState,
    ) -> Self {
        carried.note(facts, state);
        let book = &economy_health::economy(state).book;
        let snapshot = book.snapshot();
        Self {
            period: state.period,
            cash: snapshot
                .accounts
                .iter()
                .map(|row| (row.id, row.cash.micro_units()))
                .collect(),
            stock: book
                .total_cash_and_reserves()
                .expect("the book totals")
                .micro_units(),
            buyers: snapshot
                .purchases
                .iter()
                .map(|row| (row.order, row.buyer))
                .collect(),
            employers: snapshot
                .shifts
                .iter()
                .map(|row| (row.id, row.employer))
                .collect(),
        }
    }
}

/// A part is in parts in a million.
const WHOLE: i128 = 1_000_000;

/// One sale: who was paid, who paid, what for and how much. A maker's return of an advance is a sale taken
/// back, with a negative amount.
struct Sale {
    seller: AccountId,
    buyer: AccountId,
    kind: SaleKind,
    amount: i128,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SaleKind {
    Equipment,
    Goods,
    Service,
}

/// The period's payments, read from the money transfers.
struct Paid {
    sales: Vec<Sale>,
    wages: BTreeMap<AccountId, i128>,
    /// What public accounts paid each workplace as a transfer.
    provision: BTreeMap<SiteId, i128>,
    /// What each account's cash paid out in the period, to another account or into a reserve.
    outlays: BTreeMap<AccountId, i128>,
    /// Settlements whose buyer the book and the period's postings do not name.
    unnamed: u64,
}

const fn cash_of(location: MoneyLocation) -> Option<AccountId> {
    match location {
        MoneyLocation::Cash(account) => Some(account),
        MoneyLocation::PurchaseReserve(_) | MoneyLocation::PayrollReserve(_) => None,
    }
}

/// The identities under which this period's advances on equipment are recorded and paid back.
fn advance_ids(
    carried: &ReproductionCarried,
    period: u64,
) -> (BTreeSet<OrderId>, BTreeSet<OrderId>) {
    let records = carried
        .equipment
        .iter()
        .map(|&order| babylon_material_circuit::equipment_advance_order_id(order))
        .collect();
    let returns = carried
        .equipment
        .iter()
        .map(|&order| babylon_material_circuit::equipment_advance_return_order_id(order, period))
        .collect();
    (records, returns)
}

fn paid(carried: &ReproductionCarried, open: &ReproductionOpen, stepped: &BenchPeriod) -> Paid {
    let transfers = &stepped.receipts.money_transfers;
    let mut buyers = open.buyers.clone();
    let mut employers = open.employers.clone();
    let mut outlays: BTreeMap<AccountId, i128> = BTreeMap::new();
    for transfer in transfers {
        let Some(payer) = cash_of(transfer.debit.location) else {
            continue;
        };
        *outlays.entry(payer).or_default() += transfer.credit.delta.micro_units();
        match transfer.purpose {
            MoneyTransferPurpose::PurchaseReservation(order) => {
                buyers.insert(order, payer);
            }
            MoneyTransferPurpose::ShiftReservation(shift) => {
                employers.insert(shift, payer);
            }
            _ => {}
        }
    }
    let (records, returns) = advance_ids(carried, open.period);
    let mut sums = Paid {
        sales: Vec::new(),
        wages: BTreeMap::new(),
        provision: BTreeMap::new(),
        outlays,
        unnamed: 0,
    };
    for transfer in transfers {
        let amount = transfer.credit.delta.micro_units();
        let Some(receiver) = cash_of(transfer.credit.location) else {
            continue;
        };
        match transfer.purpose {
            MoneyTransferPurpose::WagePayment(shift) => {
                if let Some(employer) = employers.get(&shift) {
                    *sums.wages.entry(*employer).or_default() += amount;
                } else {
                    sums.unnamed += 1;
                }
            }
            MoneyTransferPurpose::DeliverySettlement(order) => {
                let Some(&payer) = buyers.get(&order) else {
                    sums.unnamed += 1;
                    continue;
                };
                let kind = match order {
                    OutboundOrderId::Delivery(id)
                        if carried.equipment.contains(&id)
                            || records.contains(&id)
                            || returns.contains(&id) =>
                    {
                        SaleKind::Equipment
                    }
                    OutboundOrderId::Delivery(_) | OutboundOrderId::LocalFinalDemand(_) => {
                        SaleKind::Goods
                    }
                    OutboundOrderId::Service(_) => SaleKind::Service,
                };
                let back = matches!(order, OutboundOrderId::Delivery(id) if returns.contains(&id));
                sums.sales.push(if back {
                    Sale {
                        seller: payer,
                        buyer: receiver,
                        kind,
                        amount: -amount,
                    }
                } else {
                    Sale {
                        seller: receiver,
                        buyer: payer,
                        kind,
                        amount,
                    }
                });
            }
            MoneyTransferPurpose::Cash(CashTransferPurpose::PublicTransfer) => {
                if let AccountId::Site(site) = receiver {
                    *sums.provision.entry(site).or_default() += amount;
                }
            }
            _ => {}
        }
    }
    sums
}

/// One workplace's period.
#[derive(Default, Clone)]
struct Workplace {
    /// Sold to households and to accounts that are neither a household nor a workplace.
    to_consumers: i128,
    /// Sold to workplaces that are no merchants.
    to_producers: i128,
    /// Sold to merchants, by merchant.
    to_merchants: BTreeMap<SiteId, i128>,
    wages: i128,
    surplus: i128,
    inputs: i128,
    equipment: i128,
    wear: i128,
}

impl Workplace {
    fn sold(&self) -> i128 {
        self.to_consumers + self.to_producers + self.to_merchants.values().sum::<i128>()
    }
}

fn workplaces(
    facts: &HolderFacts,
    paid: &Paid,
    stepped: &BenchPeriod,
) -> BTreeMap<SiteId, Workplace> {
    let mut rows: BTreeMap<SiteId, Workplace> = BTreeMap::new();
    for sale in &paid.sales {
        if let AccountId::Site(seller) = sale.seller {
            let row = rows.entry(seller).or_default();
            match sale.buyer {
                AccountId::Site(buyer) if facts.is_merchant(buyer) => {
                    *row.to_merchants.entry(buyer).or_default() += sale.amount;
                }
                AccountId::Site(_) => row.to_producers += sale.amount,
                _ => row.to_consumers += sale.amount,
            }
        }
        if let AccountId::Site(buyer) = sale.buyer {
            let row = rows.entry(buyer).or_default();
            if sale.kind == SaleKind::Equipment {
                row.equipment += sale.amount;
            } else {
                row.inputs += sale.amount;
            }
        }
    }
    for (account, amount) in &paid.wages {
        if let AccountId::Site(site) = account {
            rows.entry(*site).or_default().wages += amount;
        }
    }
    for (site, amount) in &paid.provision {
        rows.entry(*site).or_default().to_consumers += amount;
    }
    for receipt in &stepped.receipts.income {
        let AccountId::Site(site) = receipt.account else {
            continue;
        };
        let books = &receipt.statement;
        // The surplus of the workplace's own trade: its net income before the taxes it paid, and without what it
        // was given or paid as an owner. A public transfer it was paid stays: it is the sale of its provision.
        let surplus = receipt.net_income.micro_units() + books.tax_expense.micro_units()
            - books.tax_income.micro_units()
            + books.public_transfer_expense.micro_units()
            - books.distribution_income.micro_units()
            - books.gift_income.micro_units()
            + books.gift_expense.micro_units();
        rows.entry(site).or_default().surplus += surplus;
    }
    for receipt in &stepped.receipts.equipment_wear {
        rows.entry(receipt.site_id).or_default().wear += receipt.carried_to_output.micro_units();
    }
    rows
}

/// Each workplace's part of department II, in parts in a million: merchants first, from their own sales, then
/// every other workplace with its sales to merchants parted as the merchants' are.
fn consumption_parts(
    facts: &HolderFacts,
    made: &ReproductionFacts,
    rows: &BTreeMap<SiteId, Workplace>,
) -> BTreeMap<SiteId, i128> {
    let own = |site: SiteId, row: &Workplace, merchants: &BTreeMap<SiteId, i128>| {
        let sold = row.sold();
        if sold <= 0 {
            return if facts.is_merchant(site) {
                WHOLE
            } else {
                made.named_part(site)
            };
        }
        let passed: i128 = row
            .to_merchants
            .iter()
            .map(|(merchant, amount)| {
                amount * merchants.get(merchant).copied().unwrap_or(WHOLE) / WHOLE
            })
            .sum();
        ((row.to_consumers + passed) * WHOLE / sold).clamp(0, WHOLE)
    };
    let none = BTreeMap::new();
    let merchants: BTreeMap<SiteId, i128> = rows
        .iter()
        .filter(|(site, _)| facts.is_merchant(**site))
        .map(|(site, row)| (*site, own(*site, row, &none)))
        .collect();
    rows.iter()
        .map(|(site, row)| (*site, own(*site, row, &merchants)))
        .collect()
}

/// One department of one region.
#[derive(Default, Clone, Copy)]
struct Department {
    wages: i128,
    surplus: i128,
    inputs: i128,
    equipment: i128,
    wear: i128,
    sold: i128,
    /// What its merchants bought to sell again.
    restocking: i128,
    /// Sold to and bought from another region, by the department of the thing sold.
    exports: i128,
    imports: i128,
}

impl Department {
    const fn means(&self) -> i128 {
        self.inputs + self.equipment
    }

    fn add(&mut self, other: &Self) {
        self.wages += other.wages;
        self.surplus += other.surplus;
        self.inputs += other.inputs;
        self.equipment += other.equipment;
        self.wear += other.wear;
        self.sold += other.sold;
        self.restocking += other.restocking;
    }
}

/// `[region][department]`: department 0 is I, 1 is II.
type Departments = [[Department; 2]; 3];

fn departments(
    facts: &HolderFacts,
    rows: &BTreeMap<SiteId, Workplace>,
    parts: &BTreeMap<SiteId, i128>,
    paid: &Paid,
) -> Departments {
    let mut sums: Departments = [[Department::default(); 2]; 3];
    for (site, row) in rows {
        let region = money_by_holder::region(facts.seller(*site));
        let second = parts.get(site).copied().unwrap_or(WHOLE);
        let merchant = facts.is_merchant(*site);
        for (department, part) in [(0, WHOLE - second), (1, second)] {
            let sum = &mut sums[region][department];
            sum.wages += row.wages * part / WHOLE;
            sum.surplus += row.surplus * part / WHOLE;
            sum.wear += row.wear * part / WHOLE;
            sum.sold += row.sold() * part / WHOLE;
            sum.equipment += row.equipment * part / WHOLE;
            if merchant {
                sum.restocking += row.inputs * part / WHOLE;
            } else {
                sum.inputs += row.inputs * part / WHOLE;
            }
        }
    }
    for sale in &paid.sales {
        let from = money_by_holder::region(facts.holder(sale.seller));
        let to = money_by_holder::region(facts.holder(sale.buyer));
        if from == to {
            continue;
        }
        // The department of the thing sold is its buyer's use of it.
        let second = match sale.buyer {
            AccountId::Site(buyer) if facts.is_merchant(buyer) => {
                parts.get(&buyer).copied().unwrap_or(WHOLE)
            }
            AccountId::Site(_) => 0,
            _ => WHOLE,
        };
        for (department, part) in [(0, WHOLE - second), (1, second)] {
            sums[from][department].exports += sale.amount * part / WHOLE;
            sums[to][department].imports += sale.amount * part / WHOLE;
        }
    }
    sums
}

/// One sum over another, in parts in ten thousand, as a percentage with two decimals.
fn share(part: i128, whole: i128) -> String {
    if whole == 0 {
        return "no base".to_owned();
    }
    let points = part * 10_000 / whole;
    let sign = if points < 0 { "-" } else { "" };
    let points = points.unsigned_abs();
    format!("{sign}{}.{:02}%", points / 100, points % 100)
}

/// One line that says which of two sums is larger and by how much of the second.
fn against(left_name: &str, left: i128, right_name: &str, right: i128) -> String {
    let gap = left - right;
    let verdict = match gap.cmp(&0) {
        Ordering::Greater => format!("{left_name} is larger by"),
        Ordering::Less => format!("{right_name} is larger by"),
        Ordering::Equal => "the two are equal, a gap of".to_owned(),
    };
    format!(
        "{left_name} {} against {right_name} {}: {verdict} {}, {} of {right_name}",
        money_circuit::bn(left),
        money_circuit::bn(right),
        money_circuit::bn(gap.abs()),
        share(gap.abs(), right),
    )
}

fn department_text(name: &str, sum: &Department) -> String {
    format!(
        "department {name}: wages {}, surplus {}, means of production bought {} (inputs {}, equipment {}), wear booked {}, sold {}, its merchants' restocking {}, sold to another region {}, bought from another region {}",
        money_circuit::bn(sum.wages),
        money_circuit::bn(sum.surplus),
        money_circuit::bn(sum.means()),
        money_circuit::bn(sum.inputs),
        money_circuit::bn(sum.equipment),
        money_circuit::bn(sum.wear),
        money_circuit::bn(sum.sold),
        money_circuit::bn(sum.restocking),
        money_circuit::bn(sum.exports),
        money_circuit::bn(sum.imports),
    )
}

/// The first reading: the departments of each region and the balance.
fn balance_lines(period: u64, sums: &Departments, unnamed: u64) -> Vec<String> {
    let mut lines = Vec::new();
    for (region, name) in REGIONS.iter().enumerate() {
        lines.push(format!(
            "{TAG} {period} 1 {name}: {}; {}",
            department_text("I", &sums[region][0]),
            department_text("II", &sums[region][1]),
        ));
    }
    let counties = &sums[0];
    let earned = counties[0].wages + counties[0].surplus;
    lines.push(format!(
        "{TAG} {period} 1-BALANCE the counties alone: {}",
        against(
            "I's wages and surplus",
            earned,
            "II's means of production",
            counties[1].means()
        ),
    ));
    lines.push(format!(
        "{TAG} {period} 1-BALANCE the counties alone, with wear: {}",
        against(
            "I's wages and surplus",
            earned,
            "II's means of production and wear",
            counties[1].means() + counties[1].wear
        ),
    ));
    // Means of production the counties bought from outside add to what I offers II; those sold outside leave.
    let traded = earned + counties[0].imports - counties[0].exports;
    lines.push(format!(
        "{TAG} {period} 1-BALANCE the counties with the other regions (means of production bought from them {} and sold to them {}; consumption bought from them {} and sold to them {}): {}",
        money_circuit::bn(counties[0].imports),
        money_circuit::bn(counties[0].exports),
        money_circuit::bn(counties[1].imports),
        money_circuit::bn(counties[1].exports),
        against(
            "I's wages and surplus with the means of production bought outside less those sold outside",
            traded,
            "II's means of production",
            counties[1].means()
        ),
    ));
    let mut whole = [Department::default(); 2];
    for region in sums {
        whole[0].add(&region[0]);
        whole[1].add(&region[1]);
    }
    lines.push(format!(
        "{TAG} {period} 1 every region together: {}; {}",
        department_text("I", &whole[0]),
        department_text("II", &whole[1]),
    ));
    lines.push(format!(
        "{TAG} {period} 1-BALANCE every region together: {}; settlements and wage payments whose payer is not named: {unnamed}",
        against(
            "I's wages and surplus",
            whole[0].wages + whole[0].surplus,
            "II's means of production",
            whole[1].means()
        ),
    ));
    lines
}

/// What the period asked one workplace to pay: its wages due, and what it wished to buy of goods and of services
/// at the prices of the period.
fn asked(stepped: &BenchPeriod) -> BTreeMap<SiteId, (i128, i128)> {
    let mut sums: BTreeMap<SiteId, (i128, i128)> = BTreeMap::new();
    for row in &stepped.receipts.wage_accruals {
        if let AccountId::Site(site) = row.employer {
            sums.entry(site).or_default().0 += row.amount.micro_units();
        }
    }
    for row in &stepped.receipts.procurement {
        sums.entry(row.buyer_site_id).or_default().1 +=
            i128::from(row.desired_quantity) * row.unit_price.micro_units();
    }
    for row in &stepped.receipts.service_performance {
        if let AccountId::Site(site) = row.buyer {
            sums.entry(site).or_default().1 +=
                i128::from(row.requested_quantity) * row.unit_price.micro_units();
        }
    }
    sums
}

/// One kind of business in the second reading.
#[derive(Default)]
struct Turnover {
    businesses: u64,
    cash: i128,
    wages: i128,
    inputs: i128,
    /// Cash under one period's payments, one to two, over two, and businesses the period asked nothing of.
    bands: [u64; 4],
    /// The same against two periods' payments.
    two_periods: [u64; 3],
}

fn band(cash: i128, due: i128) -> usize {
    if cash < due {
        0
    } else if cash <= 2 * due {
        1
    } else {
        2
    }
}

/// The second reading: the counties' businesses by kind, their cash at the open against what the period asked.
fn turnover_lines(
    facts: &HolderFacts,
    made: &ReproductionFacts,
    open: &ReproductionOpen,
    stepped: &BenchPeriod,
) -> Vec<String> {
    const KINDS: [&str; 4] = [
        "goods makers",
        "service providers",
        "merchants",
        "public-owned workplaces",
    ];
    let asked = asked(stepped);
    let mut sums: BTreeMap<String, Turnover> = BTreeMap::new();
    for (kind, name) in KINDS.iter().enumerate() {
        for site in facts.sites_of(MAKERS + kind) {
            let label = if kind > 0 {
                (*name).to_owned()
            } else if made.equipment_makers.contains(&site) {
                "goods makers of equipment".to_owned()
            } else {
                format!(
                    "goods makers of {}",
                    made.products
                        .get(&site)
                        .map_or("no product", String::as_str)
                )
            };
            let cash = open.cash.get(&AccountId::Site(site)).copied().unwrap_or(0);
            let (wages, inputs) = asked.get(&site).copied().unwrap_or((0, 0));
            let sum = sums.entry(label).or_default();
            sum.businesses += 1;
            sum.cash += cash;
            sum.wages += wages;
            sum.inputs += inputs;
            let due = wages + inputs;
            if due == 0 {
                sum.bands[3] += 1;
            } else {
                sum.bands[band(cash, due)] += 1;
                sum.two_periods[band(cash, 2 * due)] += 1;
            }
        }
    }
    sums.iter()
        .map(|(label, sum)| {
            let asked_of = i128::from(sum.businesses - sum.bands[3]);
            let part = |count: u64| share(i128::from(count), asked_of);
            format!(
                "{TAG} {} 2 the counties' {label}: {} businesses with cash at the open {}; the period asked them wages {} and purchases {}, so their cash is {} periods of it; cash against one period's payments: under it {} ({}), one to two {} ({}), over two {} ({}), asked nothing {}; against two periods' payments: under them {} ({}), one to two {} ({}), over two {} ({})",
                open.period,
                sum.businesses,
                money_circuit::bn(sum.cash),
                money_circuit::bn(sum.wages),
                money_circuit::bn(sum.inputs),
                turns(sum.cash, sum.wages + sum.inputs),
                sum.bands[0],
                part(sum.bands[0]),
                sum.bands[1],
                part(sum.bands[1]),
                sum.bands[2],
                part(sum.bands[2]),
                sum.bands[3],
                sum.two_periods[0],
                part(sum.two_periods[0]),
                sum.two_periods[1],
                part(sum.two_periods[1]),
                sum.two_periods[2],
                part(sum.two_periods[2]),
            )
        })
        .collect()
}

/// A sum over the stock of money as a number of turns with three decimals.
fn turns(sold: i128, stock: i128) -> String {
    if stock <= 0 {
        return "no stock".to_owned();
    }
    let thousandths = (sold * 1_000 / stock).unsigned_abs();
    format!("{}.{:03}", thousandths / 1_000, thousandths % 1_000)
}

/// The third reading: what was sold against the stock of money, and the money that paid nothing.
fn circulation_lines(facts: &HolderFacts, open: &ReproductionOpen, paid: &Paid) -> Vec<String> {
    let mut sold = [0_i128; 3];
    for sale in &paid.sales {
        sold[match sale.kind {
            SaleKind::Equipment | SaleKind::Goods => 0,
            SaleKind::Service => 1,
        }] += sale.amount;
    }
    sold[2] = paid.wages.values().sum();
    // By region: the accounts, their money at the open, the accounts that paid nothing and their money, and the
    // part of each account's money at the open above all it paid out in the period.
    let mut regions = [Still::default(); 3];
    for (account, cash) in &open.cash {
        let sum = &mut regions[money_by_holder::region(facts.holder(*account))];
        let out = paid.outlays.get(account).copied().unwrap_or(0);
        sum.accounts += 1;
        sum.held += cash;
        sum.above += (cash - out).max(0);
        if out == 0 {
            sum.idle_accounts += 1;
            sum.idle += cash;
        }
    }
    let commodities = sold[0] + sold[1];
    let idle: i128 = regions.iter().map(|row| row.idle).sum();
    let above: i128 = regions.iter().map(|row| row.above).sum();
    let provision: i128 = paid.provision.values().sum();
    let mut lines = vec![format!(
        "{TAG} {} 3 sold in the period: goods {}, services {}, labour power (wages paid) {}; public transfers paid to workplaces, not counted as sold here, {}; the stock of money {}; the goods and services turned it {} times, and with the wages {} times; the money at the open of the accounts that paid nothing in the period {} ({} of the stock); the money at the open that its account did not need for all it paid out in the period {} ({} of the stock)",
        open.period,
        money_circuit::bn(sold[0]),
        money_circuit::bn(sold[1]),
        money_circuit::bn(sold[2]),
        money_circuit::bn(provision),
        money_circuit::bn(open.stock),
        turns(commodities, open.stock),
        turns(commodities + sold[2], open.stock),
        money_circuit::bn(idle),
        share(idle, open.stock),
        money_circuit::bn(above),
        share(above, open.stock),
    )];
    for (sum, name) in regions.iter().zip(REGIONS) {
        lines.push(format!(
            "{TAG} {} 3-STILL accounts of {name}: {} of {} paid nothing and held {} at the open; of the accounts' {} at the open, {} was above all its account paid out in the period ({})",
            open.period,
            sum.idle_accounts,
            sum.accounts,
            money_circuit::bn(sum.idle),
            money_circuit::bn(sum.held),
            money_circuit::bn(sum.above),
            share(sum.above, sum.held),
        ));
    }
    lines
}

/// The accounts of one region in the third reading.
#[derive(Default, Clone, Copy)]
struct Still {
    accounts: u64,
    held: i128,
    idle_accounts: u64,
    idle: i128,
    above: i128,
}

/// The three readings of the close just stepped.
pub fn close(
    facts: &HolderFacts,
    made: &ReproductionFacts,
    open: &ReproductionOpen,
    stepped: &BenchPeriod,
    state: &MaterialCircuitState,
    carried: &mut ReproductionCarried,
) -> Vec<String> {
    carried.note(facts, state);
    for receipt in &stepped.receipts.investment {
        carried.equipment.insert(receipt.order_id);
    }
    let paid = paid(carried, open, stepped);
    let rows = workplaces(facts, &paid, stepped);
    let parts = consumption_parts(facts, made, &rows);
    let sums = departments(facts, &rows, &parts, &paid);
    let mut lines = balance_lines(open.period, &sums, paid.unnamed);
    lines.extend(turnover_lines(facts, made, open, stepped));
    lines.extend(circulation_lines(facts, open, &paid));
    let equipment = rows
        .iter()
        .map(|(site, row)| (*site, row.equipment))
        .collect();
    let read = EarningsPeriod {
        period: open.period,
        cash: &open.cash,
        outlays: &paid.outlays,
        equipment: &equipment,
    };
    lines.extend(earnings::lines(
        facts,
        &made.earnings,
        &read,
        stepped,
        state,
        &mut carried.earnings,
    ));
    lines
}

/// The readings over one run of the bench, asked for by `COUNT_REPRODUCTION`; without it every call is idle.
pub struct ReproductionRun {
    asked: Option<(HolderFacts, ReproductionFacts)>,
    carried: ReproductionCarried,
    open: Option<ReproductionOpen>,
}

impl ReproductionRun {
    pub fn asked(opening: &EconomicOpening, catalog: &MaterialCatalog) -> Self {
        Self {
            asked: std::env::var_os("COUNT_REPRODUCTION").map(|_| {
                let facts = HolderFacts::read(opening, catalog);
                let made = ReproductionFacts::read(&facts, catalog);
                (facts, made)
            }),
            carried: ReproductionCarried::default(),
            open: None,
        }
    }

    /// Reads the state at the open of its period.
    pub fn open(&mut self, state: &MaterialCircuitState) {
        if let Some((facts, _)) = &self.asked {
            self.open = Some(ReproductionOpen::read(facts, &mut self.carried, state));
        }
    }

    /// The lines of the close just stepped.
    pub fn close(&mut self, stepped: &BenchPeriod, state: &MaterialCircuitState) -> Vec<String> {
        match (&self.asked, &self.open) {
            (Some((facts, made)), Some(open)) => {
                close(facts, made, open, stepped, state, &mut self.carried)
            }
            _ => Vec::new(),
        }
    }
}
