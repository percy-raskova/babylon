//! Where the money of the rebuilt country is, close by close (PER-378), read after each close and never asserted.
//!
//! Four tables, each from the engine's own state and receipts: (A) the book's money by kind of holder, summing to
//! the book's total; (B) every kind of holder's postings of the period by what the transfer was for, and what
//! the households asked of the sellers against what they got; (C) what each kind of seller made, sent, kept and
//! planned, and what the bound on hiring cut; (D) what the buyers of one region paid the sellers of another.
//! A holder's kind is read once from the opening. Whole numbers: money is summed as `i128` micros and printed in
//! thousand millions of dollars with three decimals, rounded toward zero; units and batches as `u128`; ordered
//! maps only.
use super::country_bench::BenchPeriod;
use super::economy_health;
use super::money_circuit;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CashTransferPurpose, CommodityKind, FinalDemandPrincipalId,
    GoodId, HiringLimit, MaterialCatalog, MaterialCircuitState, MoneyLocation,
    MoneyTransferPurpose, MoneyTransferReceipt, OrderId, OutboundOrderId, ProcessId,
    PublicSpendingRule, RestartTest, ServicePriceDecision, ShiftId, SiteId, StopHold, UnitId,
};
use babylon_persistence::economic_catalog::EconomicOpening;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The kinds of holder, in the order of the print: the counties', abroad's, the dependencies' as one, the
/// book's reserves by what the money waits for, and an account the opening does not name.
pub const HOLDERS: [&str; 24] = [
    "counties' households with an earner",
    "counties' households with no earner",
    "counties' goods makers",
    "counties' service providers",
    "counties' merchants",
    "counties' public-owned workplaces",
    "counties' companies",
    "counties' organizations",
    "counties' public accounts",
    "national fund",
    "abroad's households",
    "abroad's goods makers",
    "abroad's service providers",
    "abroad's merchants",
    "abroad's public-owned workplaces",
    "abroad's companies and organizations",
    "abroad's public accounts",
    "dependencies (every account)",
    "purchase reserve on equipment orders",
    "purchase reserve on other goods orders",
    "purchase reserve on households' goods orders",
    "purchase reserve on service orders",
    "payroll reserve",
    "unknown",
];
const EARNERS: usize = 0;
const NO_EARNER: usize = 1;
pub const MAKERS: usize = 2;
const PUBLIC_ACCOUNTS: usize = 8;
const FUND: usize = 9;
const ABROAD: usize = 10;
const ABROAD_OWNERS: usize = 15;
const ABROAD_PUBLIC: usize = 16;
const DEPENDENCIES: usize = 17;
const RESERVE: usize = 18;
const PAYROLL: usize = 22;
const UNKNOWN: usize = 23;
/// The kinds that are households, and the kinds that sell.
const HOUSEHOLDS: [usize; 3] = [EARNERS, NO_EARNER, ABROAD];
const SELLERS: [usize; 9] = [2, 3, 4, 5, 11, 12, 13, 14, DEPENDENCIES];

pub const REGIONS: [&str; 3] = ["the counties", "abroad", "the dependencies"];

/// What an order buys: the four kinds of purchase reserve, in the reserves' order.
const CLASSES: [&str; 4] = ["equipment", "other goods", "households' goods", "services"];
const LEGS: [&str; 3] = ["reserved", "settled", "refunded"];
const CASH: [&str; 24] = [
    "taxes",
    "public transfers",
    "transfers between households",
    "payouts to owners",
    "owners' contributions",
    "transport services",
    "mutual aid",
    "trade credit",
    "bills paid",
    "organization payments",
    "bonds sold",
    "bond interest",
    "bonds repaid",
    "rent",
    "rent withheld",
    "rent released",
    "rent returned",
    "mortgage payments",
    "rent to owners",
    "street sales",
    "thefts",
    "home loan interest",
    "home loan repayments",
    "homes bought",
];
/// Flows: three of payroll, a purchase's three legs for each class, then the cash purposes.
const FLOWS: usize = 3 + CLASSES.len() * LEGS.len() + CASH.len();
const PAYROLL_RESERVED: usize = 0;
const PAYROLL_RETURNED: usize = 1;
const WAGES: usize = 2;
const SETTLED: usize = 1;

fn flow_name(flow: usize) -> String {
    match flow {
        PAYROLL_RESERVED => "payroll reserved".to_owned(),
        PAYROLL_RETURNED => "payroll returned".to_owned(),
        WAGES => "wages".to_owned(),
        _ if flow < 3 + CLASSES.len() * LEGS.len() => {
            let at = flow - 3;
            format!("{} {}", CLASSES[at / LEGS.len()], LEGS[at % LEGS.len()])
        }
        _ => CASH[flow - 3 - CLASSES.len() * LEGS.len()].to_owned(),
    }
}

const fn purchase_flow(class: usize, leg: usize) -> usize {
    3 + class * LEGS.len() + leg
}

const fn cash_flow(purpose: CashTransferPurpose) -> usize {
    3 + CLASSES.len() * LEGS.len()
        + match purpose {
            CashTransferPurpose::Tax => 0,
            CashTransferPurpose::PublicTransfer => 1,
            CashTransferPurpose::HouseholdTransfer => 2,
            CashTransferPurpose::OwnershipDistribution => 3,
            CashTransferPurpose::CapitalContribution => 4,
            CashTransferPurpose::TransportService => 5,
            CashTransferPurpose::MutualAid => 6,
            CashTransferPurpose::TradeCredit => 7,
            CashTransferPurpose::TradeCreditPayment => 8,
            CashTransferPurpose::OrganizationPayment => 9,
            CashTransferPurpose::PublicDebtSale => 10,
            CashTransferPurpose::PublicDebtInterest => 11,
            CashTransferPurpose::PublicDebtRepayment => 12,
            CashTransferPurpose::Rent => 13,
            CashTransferPurpose::RentWithheld => 14,
            CashTransferPurpose::RentReleased => 15,
            CashTransferPurpose::RentReturned => 16,
            CashTransferPurpose::MortgagePayment => 17,
            CashTransferPurpose::RentTake => 18,
            CashTransferPurpose::StreetSale => 19,
            CashTransferPurpose::Theft => 20,
            CashTransferPurpose::HomeLoanInterest => 21,
            CashTransferPurpose::HomeLoanPrincipal => 22,
            CashTransferPurpose::HomePurchase => 23,
        }
}

/// What a payment across or inside the regions was for: wages, the four classes of purchase at settlement, then
/// the cash purposes.
const PAYMENTS: usize = 1 + CLASSES.len() + CASH.len();

fn payment_name(payment: usize) -> &'static str {
    match payment {
        0 => "wages",
        _ if payment <= CLASSES.len() => CLASSES[payment - 1],
        _ => CASH[payment - 1 - CLASSES.len()],
    }
}

type Sums = [i128; HOLDERS.len()];
type Product = (SiteId, GoodId, UnitId);

pub const fn region(holder: usize) -> usize {
    if holder < ABROAD {
        0
    } else if holder < DEPENDENCIES {
        1
    } else {
        2
    }
}

const fn place_of(location: EconomicLocation) -> usize {
    match location {
        EconomicLocation::County(_) => 0,
        EconomicLocation::Foreign(_) => 1,
        EconomicLocation::Dependency(_) => 2,
    }
}

/// A workplace's kind among the four of a region: goods makers, service providers, merchants, public-owned.
const fn trade_kind(function: EconomicFunction) -> usize {
    match function {
        EconomicFunction::CapitalGoods
        | EconomicFunction::ConstructionHousing
        | EconomicFunction::ConsumerGoods
        | EconomicFunction::Cars
        | EconomicFunction::Chips
        | EconomicFunction::Copper
        | EconomicFunction::IronOre
        | EconomicFunction::Steel
        | EconomicFunction::Lithium
        | EconomicFunction::Cobalt
        | EconomicFunction::EnergyUtilities
        | EconomicFunction::Extraction
        | EconomicFunction::Food
        | EconomicFunction::Manufacturing => 0,
        EconomicFunction::BusinessServices
        | EconomicFunction::HouseholdServices
        | EconomicFunction::LeisureHospitality => 1,
        EconomicFunction::DistributionTransport => 2,
        EconomicFunction::PublicProvisioning => 3,
    }
}

/// What is read of the opening once.
pub struct HolderFacts {
    sites: BTreeMap<SiteId, (usize, EconomicFunction)>,
    households: BTreeMap<FinalDemandPrincipalId, usize>,
    /// Companies, organizations and public accounts the opening places.
    others: BTreeMap<AccountId, usize>,
    equipment: BTreeSet<(GoodId, UnitId)>,
    storable: BTreeSet<(GoodId, UnitId)>,
    outputs: BTreeMap<ProcessId, (SiteId, GoodId, UnitId, u64)>,
    labels: BTreeMap<(GoodId, UnitId), String>,
}

impl HolderFacts {
    /// A workplace by its kind and trade, and by whether it stands in the counties.
    pub fn workplace(&self, site: SiteId) -> (&'static str, String) {
        self.sites.get(&site).map_or_else(
            || (HOLDERS[UNKNOWN], "unknown".to_owned()),
            |&(holder, function)| (HOLDERS[holder], format!("{function:?}")),
        )
    }

    /// Reads the opening: who each account is. A workplace is public-owned when a public account holds a claim on
    /// it or its function is public provision. A counties' household has an earner when a member of it is
    /// employed at the opening, and keeps that kind through the run. The national fund is the public account
    /// that spends in proportion.
    pub fn read(opening: &EconomicOpening, catalog: &MaterialCatalog) -> Self {
        let institutions = &opening.institutions;
        let public: BTreeSet<SiteId> = institutions
            .ownership
            .iter()
            .filter(|claim| matches!(claim.beneficiary, AccountId::Public(_)))
            .map(|claim| claim.issuer_site_id)
            .collect();
        let sites = opening
            .sites
            .iter()
            .map(|site| {
                let kind = if public.contains(&site.site_id) {
                    3
                } else {
                    trade_kind(site.function)
                };
                let holder = match place_of(site.location) {
                    0 => MAKERS + kind,
                    1 => ABROAD + 1 + kind,
                    _ => DEPENDENCIES,
                };
                (site.site_id, (holder, site.function))
            })
            .collect();
        let mut employed: BTreeMap<FinalDemandPrincipalId, u64> = BTreeMap::new();
        for member in opening.staffing.iter().flat_map(|pool| &pool.members) {
            *employed.entry(member.member.household_id()).or_default() += member.employed;
        }
        let households = opening
            .households
            .iter()
            .map(|household| {
                let earns = employed.get(&household.principal_id).copied().unwrap_or(0) > 0;
                let holder = match (place_of(household.location), earns) {
                    (0, true) => EARNERS,
                    (0, false) => NO_EARNER,
                    (1, _) => ABROAD,
                    _ => DEPENDENCIES,
                };
                (household.principal_id, holder)
            })
            .collect();
        let funds: BTreeSet<AccountId> = institutions
            .public_budgets
            .iter()
            .filter(|budget| budget.rule == PublicSpendingRule::CashInProportion)
            .map(|budget| AccountId::Public(budget.public_account))
            .collect();
        let others = institutions
            .locations
            .iter()
            .map(|row| {
                let holder = match (place_of(row.location), row.account) {
                    (_, account) if funds.contains(&account) => FUND,
                    (0, AccountId::Public(_)) => PUBLIC_ACCOUNTS,
                    (1, AccountId::Public(_)) => ABROAD_PUBLIC,
                    (1, _) => ABROAD_OWNERS,
                    (0, account) => unplaced(account),
                    _ => DEPENDENCIES,
                };
                (row.account, holder)
            })
            .collect();
        Self {
            sites,
            households,
            others,
            equipment: catalog
                .equipment_content()
                .map(|content| {
                    content
                        .definitions
                        .iter()
                        .map(|row| (row.equipment_good_id, row.equipment_unit_id))
                        .collect()
                })
                .unwrap_or_default(),
            storable: catalog
                .commodities
                .iter()
                .filter(|c| matches!(c.kind, CommodityKind::Storable { .. }))
                .map(|c| (c.good_id, c.unit_id))
                .collect(),
            outputs: catalog
                .process_outputs
                .iter()
                .map(|o| {
                    (
                        o.process_id,
                        (o.site_id, o.good_id, o.unit_id, o.quantity_per_batch),
                    )
                })
                .collect(),
            labels: opening
                .commodity_labels
                .iter()
                .map(|row| ((row.good_id, row.unit_id), row.key.clone()))
                .collect(),
        }
    }

    pub fn holder(&self, account: AccountId) -> usize {
        if let Some(holder) = self.others.get(&account) {
            return *holder;
        }
        match account {
            AccountId::Site(site) => self.sites.get(&site).map_or(UNKNOWN, |row| row.0),
            AccountId::Household(principal) => {
                self.households.get(&principal).copied().unwrap_or(UNKNOWN)
            }
            other => unplaced(other),
        }
    }

    pub fn seller(&self, site: SiteId) -> usize {
        self.holder(AccountId::Site(site))
    }

    pub fn label(&self, good: GoodId, unit: UnitId) -> String {
        self.labels
            .get(&(good, unit))
            .cloned()
            .unwrap_or_else(|| "unlabelled".to_owned())
    }

    /// A process's product: its site, the good, the unit and the units of a batch.
    pub fn output(&self, process: ProcessId) -> Option<(SiteId, GoodId, UnitId, u64)> {
        self.outputs.get(&process).copied()
    }

    /// Whether the product is a storable good.
    pub fn is_good(&self, good: GoodId, unit: UnitId) -> bool {
        self.storable.contains(&(good, unit))
    }

    /// Whether the product is a machine.
    pub fn is_equipment(&self, good: GoodId, unit: UnitId) -> bool {
        self.equipment.contains(&(good, unit))
    }

    /// Whether the workplace is a merchant: its function is distribution.
    pub fn is_merchant(&self, site: SiteId) -> bool {
        self.sites
            .get(&site)
            .is_some_and(|row| row.1 == EconomicFunction::DistributionTransport)
    }

    /// The workplaces of one kind of holder.
    pub fn sites_of(&self, holder: usize) -> impl Iterator<Item = SiteId> + '_ {
        self.sites
            .iter()
            .filter(move |(_, row)| row.0 == holder)
            .map(|(site, _)| *site)
    }

    /// The seller's trade, for a line of what households paid: the engine's function and the region.
    fn trade(&self, account: AccountId) -> String {
        match account {
            AccountId::Site(site) => self.sites.get(&site).map_or_else(
                || "an unknown workplace".to_owned(),
                |(holder, function)| format!("{function:?} of {}", REGIONS[region(*holder)]),
            ),
            _ => "an account that is no workplace".to_owned(),
        }
    }
}

/// A company or an organization the opening gives no place is the counties'; so is a public account.
const fn unplaced(account: AccountId) -> usize {
    match account {
        AccountId::Company(_) => 6,
        AccountId::Organization(_) => 7,
        AccountId::Public(_) => PUBLIC_ACCOUNTS,
        AccountId::Site(_) | AccountId::Household(_) => UNKNOWN,
    }
}

/// The orders that buy equipment, kept from one close to the next: an order may leave the state before the
/// money for it is settled.
#[derive(Default)]
pub struct HolderCarried {
    equipment: BTreeSet<OrderId>,
}

impl HolderCarried {
    fn note(&mut self, facts: &HolderFacts, state: &MaterialCircuitState) {
        for row in &state.orders {
            if facts.equipment.contains(&(row.good_id, row.unit_id)) {
                self.equipment.insert(row.order_id);
            }
        }
    }

    fn class(&self, order: OutboundOrderId) -> usize {
        match order {
            OutboundOrderId::Delivery(id) if self.equipment.contains(&id) => 0,
            OutboundOrderId::Delivery(_) => 1,
            OutboundOrderId::LocalFinalDemand(_) => 2,
            OutboundOrderId::Service(_) => 3,
        }
    }
}

/// The money of each kind of holder in a state's book, and the book's own total.
fn balances(
    facts: &HolderFacts,
    carried: &HolderCarried,
    state: &MaterialCircuitState,
) -> (Sums, i128) {
    let book = &economy_health::economy(state).book;
    let snapshot = book.snapshot();
    let mut sums: Sums = [0; HOLDERS.len()];
    for account in &snapshot.accounts {
        sums[facts.holder(account.id)] += account.cash.micro_units();
    }
    for purchase in &snapshot.purchases {
        sums[RESERVE + carried.class(purchase.order)] += purchase
            .reserved_amount()
            .expect("a valid purchase reserve")
            .micro_units();
    }
    for shift in &snapshot.shifts {
        sums[PAYROLL] += shift
            .reserved_amount()
            .expect("a valid payroll reserve")
            .micro_units();
    }
    let total = book
        .total_cash_and_reserves()
        .expect("the book totals")
        .micro_units();
    (sums, total)
}

pub fn prices(state: &MaterialCircuitState) -> BTreeMap<Product, i128> {
    economy_health::economy(state)
        .recurring
        .iter()
        .flat_map(|recurring| recurring.offers.iter())
        .map(|offer| {
            (
                (offer.site_id, offer.good_id, offer.unit_id),
                offer.unit_price.micro_units(),
            )
        })
        .collect()
}

/// What is read of the state at the open of a period, before the step.
pub struct HolderOpen {
    period: u64,
    balances: Sums,
    buyers: BTreeMap<OutboundOrderId, AccountId>,
    employers: BTreeMap<ShiftId, AccountId>,
    prices: BTreeMap<Product, i128>,
    capacities: BTreeMap<ProcessId, u64>,
}

impl HolderOpen {
    /// Reads the state at the open of its period.
    pub fn read(
        facts: &HolderFacts,
        carried: &mut HolderCarried,
        state: &MaterialCircuitState,
    ) -> Self {
        carried.note(facts, state);
        let book = economy_health::economy(state).book.snapshot();
        Self {
            period: state.period,
            balances: balances(facts, carried, state).0,
            buyers: book.purchases.iter().map(|p| (p.order, p.buyer)).collect(),
            employers: book.shifts.iter().map(|s| (s.id, s.employer)).collect(),
            prices: prices(state),
            capacities: state
                .capacities
                .iter()
                .filter(|row| row.period == state.period)
                .map(|row| (row.process_id, row.available_batches))
                .collect(),
        }
    }
}

/// The table A of a state: one line a kind of holder that holds money, then the sum beside the book's total.
fn balance_lines(tag: &str, sums: &Sums, total: i128) -> Vec<String> {
    let mut lines: Vec<String> = HOLDERS
        .iter()
        .zip(sums)
        .filter(|(_, sum)| **sum != 0)
        .map(|(name, sum)| {
            format!(
                "MONEY-BY-HOLDER {tag} A {name}: {}",
                money_circuit::bn(*sum)
            )
        })
        .collect();
    let sum: i128 = sums.iter().sum();
    lines.push(format!(
        "MONEY-BY-HOLDER {tag} A SUM of the kinds {} (micros {sum}); the book's total {} (micros {total}); difference in micros {}",
        money_circuit::bn(sum),
        money_circuit::bn(total),
        sum - total
    ));
    lines
}

/// The table A at the opening, before any period.
pub fn opening_lines(
    facts: &HolderFacts,
    carried: &mut HolderCarried,
    state: &MaterialCircuitState,
) -> Vec<String> {
    carried.note(facts, state);
    let (sums, total) = balances(facts, carried, state);
    balance_lines("0", &sums, total)
}

/// The postings of one period, summed.
struct Postings {
    /// What each kind of holder took in and paid out, by flow.
    taken: [Sums; FLOWS],
    paid: [Sums; FLOWS],
    /// What the payers of one region paid the payees of another, by what the payment was for:
    /// `[payment][payer's region][payee's region]`.
    between: [[[i128; 3]; 3]; PAYMENTS],
    /// What each kind of household's purchases paid at settlement, by the seller's trade.
    household_paid: BTreeMap<(usize, String), i128>,
    /// Settlements and wage payments whose payer the book and the period's postings do not name.
    unnamed: u64,
}

/// The cash account a posting moves, if it moves one.
const fn cash_of(location: MoneyLocation) -> Option<AccountId> {
    match location {
        MoneyLocation::Cash(account) => Some(account),
        MoneyLocation::PurchaseReserve(_) | MoneyLocation::PayrollReserve(_) => None,
    }
}

/// Who paid into each purchase and each shift: the book at the open, then the period's own reservations.
fn payers(
    open: &HolderOpen,
    transfers: &[MoneyTransferReceipt],
) -> (
    BTreeMap<OutboundOrderId, AccountId>,
    BTreeMap<ShiftId, AccountId>,
) {
    let mut buyers = open.buyers.clone();
    let mut employers = open.employers.clone();
    for transfer in transfers {
        let Some(payer) = cash_of(transfer.debit.location) else {
            continue;
        };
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
    (buyers, employers)
}

fn postings(
    facts: &HolderFacts,
    carried: &HolderCarried,
    open: &HolderOpen,
    stepped: &BenchPeriod,
) -> Postings {
    let transfers = &stepped.receipts.money_transfers;
    let (buyers, employers) = payers(open, transfers);
    let mut sums = Postings {
        taken: [[0; HOLDERS.len()]; FLOWS],
        paid: [[0; HOLDERS.len()]; FLOWS],
        between: [[[0; 3]; 3]; PAYMENTS],
        household_paid: BTreeMap::new(),
        unnamed: 0,
    };
    let place = |location: MoneyLocation| match location {
        MoneyLocation::Cash(account) => facts.holder(account),
        MoneyLocation::PurchaseReserve(order) => RESERVE + carried.class(order),
        MoneyLocation::PayrollReserve(_) => PAYROLL,
    };
    for transfer in transfers {
        // The flow of the transfer, and for a payment from one account to another: what it was for and who paid.
        let (flow, payment) = match transfer.purpose {
            MoneyTransferPurpose::ShiftReservation(_) => (PAYROLL_RESERVED, None),
            MoneyTransferPurpose::ShiftCancellation(_) => (PAYROLL_RETURNED, None),
            MoneyTransferPurpose::WagePayment(shift) => {
                (WAGES, Some((0, employers.get(&shift).copied())))
            }
            MoneyTransferPurpose::PurchaseReservation(order) => {
                (purchase_flow(carried.class(order), 0), None)
            }
            MoneyTransferPurpose::PurchaseRefund(order) => {
                (purchase_flow(carried.class(order), 2), None)
            }
            MoneyTransferPurpose::DeliverySettlement(order) => {
                let class = carried.class(order);
                (
                    purchase_flow(class, SETTLED),
                    Some((1 + class, buyers.get(&order).copied())),
                )
            }
            MoneyTransferPurpose::Cash(purpose) => (
                cash_flow(purpose),
                Some((
                    1 + CLASSES.len() + cash_flow(purpose) - cash_flow(CashTransferPurpose::Tax),
                    cash_of(transfer.debit.location),
                )),
            ),
        };
        for posting in [&transfer.debit, &transfer.credit] {
            let delta = posting.delta.micro_units();
            if delta >= 0 {
                sums.taken[flow][place(posting.location)] += delta;
            } else {
                sums.paid[flow][place(posting.location)] -= delta;
            }
        }
        let (Some((payment, payer)), Some(receiver)) = (payment, cash_of(transfer.credit.location))
        else {
            continue;
        };
        let Some(payer) = payer else {
            sums.unnamed += 1;
            continue;
        };
        let amount = transfer.credit.delta.micro_units();
        let from = facts.holder(payer);
        sums.between[payment][region(from)][region(facts.holder(receiver))] += amount;
        if HOUSEHOLDS.contains(&from) && (1..=CLASSES.len()).contains(&payment) {
            *sums
                .household_paid
                .entry((from, facts.trade(receiver)))
                .or_default() += amount;
        }
    }
    sums
}

/// The table B's first part: for each kind of holder, what it took in and paid out by flow, and its balance's
/// change beside the postings' net.
fn flow_lines(period: u64, sums: &Postings, opened: &Sums, closed: &Sums) -> Vec<String> {
    let mut lines = Vec::new();
    for (holder, name) in HOLDERS.iter().enumerate() {
        let mut text = format!("MONEY-BY-HOLDER {period} B {name}: in");
        let mut net = 0_i128;
        for flow in 0..FLOWS {
            let taken = sums.taken[flow][holder];
            net += taken - sums.paid[flow][holder];
            if taken != 0 {
                let _ = write!(text, " {} {};", flow_name(flow), money_circuit::bn(taken));
            }
        }
        text.push_str(" | out");
        for flow in 0..FLOWS {
            if sums.paid[flow][holder] != 0 {
                let _ = write!(
                    text,
                    " {} {};",
                    flow_name(flow),
                    money_circuit::bn(sums.paid[flow][holder])
                );
            }
        }
        let change = closed[holder] - opened[holder];
        if net == 0 && change == 0 && !text.contains(';') {
            continue;
        }
        let _ = write!(
            text,
            " | net of the postings {}; change of the balance {}; difference in micros {}",
            money_circuit::bn(net),
            money_circuit::bn(change),
            change - net
        );
        lines.push(text);
    }
    lines
}

/// What one kind of household asked of the sellers of one product, in micros at the price it was quoted, and
/// in units.
#[derive(Clone, Copy, Default)]
struct Asked {
    /// Goods: the period's requirement and what was wanted with the stock target, each once for an account and
    /// a product at the first seller's quote.
    required: i128,
    desired: i128,
    /// Asked of the sellers, admitted, and handed over or performed.
    requested: i128,
    admitted: i128,
    got: i128,
    units: [u128; 3],
}

/// The table B's second part: what the households asked for and got, by product.
fn asked_lines(facts: &HolderFacts, stepped: &BenchPeriod) -> Vec<String> {
    let mut goods: BTreeMap<(usize, String), Asked> = BTreeMap::new();
    let mut seen: BTreeSet<(FinalDemandPrincipalId, GoodId, UnitId)> = BTreeSet::new();
    for row in &stepped.receipts.household_demand {
        let holder = facts.holder(AccountId::Household(row.principal_id));
        let entry = goods
            .entry((holder, facts.label(row.good_id, row.unit_id)))
            .or_default();
        let price = row.unit_price.micro_units();
        if seen.insert((row.principal_id, row.good_id, row.unit_id)) {
            entry.required += i128::from(row.required_quantity) * price;
            entry.desired += i128::from(row.desired_quantity) * price;
        }
        add_asked(
            entry,
            [
                row.requested_quantity,
                row.admitted_quantity,
                row.fulfilled_quantity,
            ],
            price,
        );
    }
    let mut services: BTreeMap<(usize, String), Asked> = BTreeMap::new();
    for row in &stepped.receipts.service_performance {
        let holder = facts.holder(row.buyer);
        if !HOUSEHOLDS.contains(&holder) {
            continue;
        }
        add_asked(
            services
                .entry((holder, facts.label(row.good_id, row.unit_id)))
                .or_default(),
            [
                row.requested_quantity,
                row.admitted_quantity,
                row.performed_quantity,
            ],
            row.unit_price.micro_units(),
        );
    }
    let mut lines = Vec::new();
    for ((holder, label), sum) in &goods {
        lines.push(format!(
            "MONEY-BY-HOLDER {} B-ASKED {} goods {label}: required {} wanted with the stock target {} asked of the sellers {} admitted {} handed over {}; not handed over of what was asked {}; units asked {} admitted {} handed over {}",
            stepped.period,
            HOLDERS[*holder],
            money_circuit::bn(sum.required),
            money_circuit::bn(sum.desired),
            money_circuit::bn(sum.requested),
            money_circuit::bn(sum.admitted),
            money_circuit::bn(sum.got),
            money_circuit::bn(sum.requested - sum.got),
            sum.units[0],
            sum.units[1],
            sum.units[2],
        ));
    }
    for ((holder, label), sum) in &services {
        lines.push(format!(
            "MONEY-BY-HOLDER {} B-ASKED {} services {label}: asked of the providers {} admitted {} performed {}; not admitted of what was asked {}; units asked {} admitted {} performed {}",
            stepped.period,
            HOLDERS[*holder],
            money_circuit::bn(sum.requested),
            money_circuit::bn(sum.admitted),
            money_circuit::bn(sum.got),
            money_circuit::bn(sum.requested - sum.admitted),
            sum.units[0],
            sum.units[1],
            sum.units[2],
        ));
    }
    lines
}

fn add_asked(entry: &mut Asked, units: [u64; 3], price: i128) {
    entry.requested += i128::from(units[0]) * price;
    entry.admitted += i128::from(units[1]) * price;
    entry.got += i128::from(units[2]) * price;
    for (sum, quantity) in entry.units.iter_mut().zip(units) {
        *sum += u128::from(quantity);
    }
}

/// Units and their value at the seller's price posted at the open.
#[derive(Clone, Copy, Default)]
pub struct Valued {
    pub units: u128,
    pub value: i128,
}

impl Valued {
    pub fn add(&mut self, quantity: u64, price: Option<i128>) {
        self.units += u128::from(quantity);
        self.value += i128::from(quantity) * price.unwrap_or(0);
    }

    pub fn text(self) -> String {
        format!("{} ({} units)", money_circuit::bn(self.value), self.units)
    }
}

/// The batches of one kind of seller's processes of one sort (goods or services) in the period.
#[derive(Clone, Copy, Default)]
struct Batches {
    processes: u64,
    planned: u128,
    produced: u128,
    /// What the installed equipment ran in the period, summed over the processes, and over those with a row.
    capacity: u128,
    without_capacity: u64,
    /// Processes whose plan was some batches and no fewer than the equipment ran; whose plan was none; and that
    /// made fewer batches than planned.
    at_bound: u64,
    idle: u64,
    short: u64,
    /// The next period's plan beside this period's, where the close wrote a plan: lower, equal, higher.
    next: [u64; 3],
    next_planned: u128,
}

/// What one kind of seller made, sent and kept in the period, and what the close decided of it.
#[derive(Clone, Default)]
struct Seller {
    goods: Batches,
    services: Batches,
    /// Goods: made in the period; sent in it, asked and not sent, in stock at the close and the buffer, as the
    /// plan receipt carries them; offered and sold at the goods markets, as the offer receipt carries them.
    made: Valued,
    sent: Valued,
    waiting: Valued,
    stock: Valued,
    buffer: Valued,
    offered: Valued,
    market_sold: Valued,
    /// Services: made, taken by a buyer and expired; asked of the providers, admitted and performed, and what
    /// the period's capacity allowed and what the close plans for the next period, at the price that stood.
    service_made: Valued,
    service_taken: Valued,
    service_expired: Valued,
    service_asked: Valued,
    service_admitted: Valued,
    service_performed: Valued,
    service_capacity: Valued,
    service_planned: Valued,
    /// Service prices by the engine's decision: fixed, hold, funded unmet, cost pressure, spare capacity,
    /// priced out.
    decisions: [u64; 6],
    /// Products with no price posted at the open, valued at nothing.
    unpriced: u64,
    /// The bound on hiring for the next period: hours asked and allowed, and by the engine's limit (none,
    /// capacity, inputs, money, other) the rows, the hours cut and the workplaces.
    asked_hours: u128,
    allowed_hours: u128,
    limit_rows: [u64; 5],
    limit_hours: [u128; 5],
    limit_sites: [BTreeSet<SiteId>; 5],
    /// The stop rule: workplaces that could not pay, and workplaces held back. The restart's tests: not tested,
    /// failed, no buyer, restarted.
    could_not_pay: u64,
    held: u64,
    restarts: [u64; 5],
}

const fn limit_index(limit: HiringLimit) -> usize {
    match limit {
        HiringLimit::None => 0,
        HiringLimit::Capacity => 1,
        HiringLimit::Inputs => 2,
        HiringLimit::Money => 3,
        HiringLimit::Other => 4,
    }
}

type Sellers = Vec<Seller>;

fn production(facts: &HolderFacts, open: &HolderOpen, stepped: &BenchPeriod, sums: &mut Sellers) {
    let next: BTreeMap<ProcessId, u64> = stepped
        .receipts
        .production_plans
        .iter()
        .map(|row| (row.process_id, row.planned_batches))
        .collect();
    for row in &stepped.receipts.production {
        let Some((_, good, unit, per_batch)) = facts.outputs.get(&row.process_id).copied() else {
            continue;
        };
        let seller = &mut sums[facts.seller(row.site_id)];
        let is_good = facts.storable.contains(&(good, unit));
        let batches = if is_good {
            &mut seller.goods
        } else {
            &mut seller.services
        };
        batches.processes += 1;
        batches.planned += u128::from(row.planned_batches);
        batches.produced += u128::from(row.produced_batches);
        match open.capacities.get(&row.process_id) {
            Some(capacity) => {
                batches.capacity += u128::from(*capacity);
                batches.at_bound +=
                    u64::from(row.planned_batches > 0 && row.planned_batches >= *capacity);
            }
            None => batches.without_capacity += 1,
        }
        batches.idle += u64::from(row.planned_batches == 0);
        batches.short += u64::from(row.produced_batches < row.planned_batches);
        if let Some(planned) = next.get(&row.process_id) {
            batches.next_planned += u128::from(*planned);
            batches.next[match planned.cmp(&row.planned_batches) {
                Ordering::Less => 0,
                Ordering::Equal => 1,
                Ordering::Greater => 2,
            }] += 1;
        }
        if is_good {
            let price = open.prices.get(&(row.site_id, good, unit)).copied();
            seller.unpriced += u64::from(price.is_none());
            seller
                .made
                .add(row.produced_batches.saturating_mul(per_batch), price);
        }
    }
    for row in &stepped.receipts.production_plans {
        let Some((_, good, unit, _)) = facts.outputs.get(&row.process_id).copied() else {
            continue;
        };
        if !facts.storable.contains(&(good, unit)) {
            continue;
        }
        let price = open.prices.get(&(row.site_id, good, unit)).copied();
        let seller = &mut sums[facts.seller(row.site_id)];
        seller.sent.add(row.dispatched_quantity, price);
        seller.waiting.add(row.unshipped_quantity, price);
        seller.stock.add(row.closing_output_stock, price);
        seller.buffer.add(row.output_buffer, price);
    }
}

fn services(facts: &HolderFacts, open: &HolderOpen, stepped: &BenchPeriod, sums: &mut Sellers) {
    for row in &stepped.receipts.service_outputs {
        let price = open
            .prices
            .get(&(row.site_id, row.good_id, row.unit_id))
            .copied();
        let seller = &mut sums[facts.seller(row.site_id)];
        seller.unpriced += u64::from(price.is_none());
        seller.service_made.add(row.produced_quantity, price);
        seller.service_taken.add(row.allocated_quantity, price);
        seller.service_expired.add(row.expired_quantity, price);
    }
    for row in &stepped.receipts.service_markets {
        let price = Some(row.old_price.micro_units());
        let seller = &mut sums[facts.seller(row.site_id)];
        seller.service_asked.add(row.requested_quantity, price);
        seller.service_admitted.add(row.admitted_quantity, price);
        seller.service_performed.add(row.performed_quantity, price);
        seller.service_capacity.add(row.available_capacity, price);
        seller.service_planned.add(row.planned_quantity, price);
        seller.decisions[match row.reason {
            ServicePriceDecision::Fixed => 0,
            ServicePriceDecision::Hold => 1,
            ServicePriceDecision::FundedUnmet => 2,
            ServicePriceDecision::CostPressure => 3,
            ServicePriceDecision::SpareCapacity => 4,
            ServicePriceDecision::PricedOut => 5,
        }] += 1;
    }
}

fn adjustments(facts: &HolderFacts, open: &HolderOpen, stepped: &BenchPeriod, sums: &mut Sellers) {
    for adjustment in &stepped.adjustments {
        match adjustment {
            AdjustmentReceipt::HiringBound(row) => {
                let seller = &mut sums[facts.seller(row.site_id)];
                let at = limit_index(row.limit);
                seller.asked_hours += u128::from(row.asked_hours);
                seller.allowed_hours += u128::from(row.bound_hours);
                seller.limit_rows[at] += 1;
                seller.limit_hours[at] +=
                    u128::from(row.asked_hours.saturating_sub(row.bound_hours));
                seller.limit_sites[at].insert(row.site_id);
            }
            AdjustmentReceipt::Stop(row) => {
                let seller = &mut sums[facts.seller(row.site_id)];
                seller.could_not_pay += u64::from(row.could_not_pay);
                seller.held += u64::from(row.hold == StopHold::Held);
            }
            AdjustmentReceipt::Restart(row) => {
                sums[facts.seller(row.site_id)].restarts[match row.test {
                    RestartTest::NotTested => 0,
                    RestartTest::Failed => 1,
                    RestartTest::NoBuyer => 2,
                    RestartTest::Restarted => 3,
                    RestartTest::WithoutCash => 4,
                }] += 1;
            }
            AdjustmentReceipt::GoodsOffer(row) => {
                let price = open
                    .prices
                    .get(&(row.site_id, row.good_id, row.unit_id))
                    .copied();
                let seller = &mut sums[facts.seller(row.site_id)];
                seller.offered.add(row.offered, price);
                seller.market_sold.add(row.sold, price);
            }
            _ => {}
        }
    }
}

fn batches_text(batches: &Batches) -> String {
    format!(
        "{} processes planned {} batches and made {}; their equipment ran {} ({} with no capacity row); {} planned at or above what the equipment ran, {} planned none, {} made fewer than planned",
        batches.processes,
        batches.planned,
        batches.produced,
        batches.capacity,
        batches.without_capacity,
        batches.at_bound,
        batches.idle,
        batches.short,
    )
}

/// The plans the close made for the next period beside this period's, process by process. The engine writes a
/// plan receipt for a process whose product is a storable good only.
fn next_text(batches: &Batches) -> String {
    format!(
        "next period's plans {} batches: {} processes lower, {} equal, {} higher",
        batches.next_planned, batches.next[0], batches.next[1], batches.next[2],
    )
}

/// The table C: four lines a kind of seller that has a process or a bound.
fn seller_lines(period: u64, sums: &Sellers, posted: &Postings) -> Vec<String> {
    let mut lines = Vec::new();
    for holder in SELLERS {
        let seller = &sums[holder];
        let name = HOLDERS[holder];
        let settled: i128 = (0..CLASSES.len())
            .map(|class| posted.taken[purchase_flow(class, SETTLED)][holder])
            .sum();
        lines.push(format!(
            "MONEY-BY-HOLDER {period} C {name} GOODS: {}; {}; made {}; sent {}; asked and not sent {}; stock at the close {}; buffer {}; offered at the goods markets {} and sold there {}",
            batches_text(&seller.goods),
            next_text(&seller.goods),
            seller.made.text(),
            seller.sent.text(),
            seller.waiting.text(),
            seller.stock.text(),
            seller.buffer.text(),
            seller.offered.text(),
            seller.market_sold.text(),
        ));
        lines.push(format!(
            "MONEY-BY-HOLDER {period} C {name} SERVICES: {}; made {}; taken by a buyer {}; expired {}; asked of them {}; admitted {}; performed {}; capacity {}; planned for the next period {}; price decisions fixed {} hold {} funded-unmet {} cost-pressure {} spare-capacity {} priced-out {}",
            batches_text(&seller.services),
            seller.service_made.text(),
            seller.service_taken.text(),
            seller.service_expired.text(),
            seller.service_asked.text(),
            seller.service_admitted.text(),
            seller.service_performed.text(),
            seller.service_capacity.text(),
            seller.service_planned.text(),
            seller.decisions[0],
            seller.decisions[1],
            seller.decisions[2],
            seller.decisions[3],
            seller.decisions[4],
            seller.decisions[5],
        ));
        let mut cuts = String::new();
        for (at, limit) in ["none", "capacity", "inputs", "money", "other"]
            .iter()
            .enumerate()
        {
            let _ = write!(
                cuts,
                " {limit}: {} rows at {} workplaces cut {} hours;",
                seller.limit_rows[at],
                seller.limit_sites[at].len(),
                seller.limit_hours[at]
            );
        }
        lines.push(format!(
            "MONEY-BY-HOLDER {period} C {name} BOUND ON HIRING for the next period: asked {} hours, allowed {}; by the engine's limit{cuts} stop rule: {} could not pay, {} held back; restart tests: {} failed, {} passed with no owner's money, {} restarted; without cash, owners asked for wages {}",
            seller.asked_hours,
            seller.allowed_hours,
            seller.could_not_pay,
            seller.held,
            seller.restarts[1],
            seller.restarts[2],
            seller.restarts[3],
            seller.restarts[4],
        ));
        lines.push(format!(
            "MONEY-BY-HOLDER {period} C {name} PAID at settlement for what it sold {}; products with no price at the open {}",
            money_circuit::bn(settled),
            seller.unpriced,
        ));
    }
    lines
}

/// The table D: what the payers of each region paid the payees of each region, by what the payment was for.
fn between_lines(period: u64, sums: &Postings) -> Vec<String> {
    let mut lines = Vec::new();
    for (payment, grid) in sums.between.iter().enumerate() {
        let mut text = format!("MONEY-BY-HOLDER {period} D {}:", payment_name(payment));
        for (from, row) in grid.iter().enumerate() {
            for (to, amount) in row.iter().enumerate() {
                if *amount != 0 {
                    let _ = write!(
                        text,
                        " {} paid {} {};",
                        REGIONS[from],
                        REGIONS[to],
                        money_circuit::bn(*amount)
                    );
                }
            }
        }
        if text.ends_with(';') {
            lines.push(text);
        }
    }
    lines.push(format!(
        "MONEY-BY-HOLDER {period} D settlements and wage payments whose payer is not named: {}",
        sums.unnamed
    ));
    lines
}

/// The four tables of the close just stepped.
pub fn close(
    facts: &HolderFacts,
    open: &HolderOpen,
    stepped: &BenchPeriod,
    state: &MaterialCircuitState,
    carried: &mut HolderCarried,
) -> Vec<String> {
    let period = open.period;
    carried.note(facts, state);
    for receipt in &stepped.receipts.investment {
        carried.equipment.insert(receipt.order_id);
    }
    let (closed, total) = balances(facts, carried, state);
    let posted = postings(facts, carried, open, stepped);
    let mut lines = balance_lines(&period.to_string(), &closed, total);
    lines.extend(flow_lines(period, &posted, &open.balances, &closed));
    for ((holder, trade), amount) in &posted.household_paid {
        lines.push(format!(
            "MONEY-BY-HOLDER {period} B-PAID {} paid at settlement to {trade}: {}",
            HOLDERS[*holder],
            money_circuit::bn(*amount)
        ));
    }
    lines.extend(asked_lines(facts, stepped));
    let mut sellers: Sellers = vec![Seller::default(); HOLDERS.len()];
    production(facts, open, stepped, &mut sellers);
    services(facts, open, stepped, &mut sellers);
    adjustments(facts, open, stepped, &mut sellers);
    lines.extend(seller_lines(period, &sellers, &posted));
    lines.extend(between_lines(period, &posted));
    lines
}
