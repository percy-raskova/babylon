//! The money circuit of the rebuilt country (PER-370), read after each close and never asserted: where the
//! period's money came from and went, by kind of holder. Every figure is the engine's own: the postings of the
//! step's money transfers, the book at the open and after the step, and the step's receipts at the prices the
//! engine posted. Nothing is worked out again from quantities but the value of what was on offer. Whole numbers:
//! money is summed as `i128` micros and printed in thousand millions of dollars with three decimals, rounded
//! down; ordered maps only.
use super::country_bench::BenchPeriod;
use super::economy_health;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CircuitAccounting, CommodityKind, FinalDemandPrincipalId,
    GoodId, MaterialCatalog, MaterialCircuitState, MoneyLocation, MoneyTransferPurpose, OrderId,
    OutboundOrderId, ProcessId, SiteId, UnitId,
};
use babylon_persistence::economic_catalog::EconomicOpening;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// A kind of holder of money. The two reserves are money on its way: paid in by a buyer or an employer and not
/// yet paid out to a seller or a worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Holder {
    Earners,
    NoEarner,
    Makers,
    Services,
    Merchants,
    PublicWorkplaces,
    Companies,
    Organizations,
    PublicAccounts,
    Abroad,
    PurchaseReserve,
    PayrollReserve,
    Unknown,
}

const HOLDERS: [Holder; 13] = [
    Holder::Earners,
    Holder::NoEarner,
    Holder::Makers,
    Holder::Services,
    Holder::Merchants,
    Holder::PublicWorkplaces,
    Holder::Companies,
    Holder::Organizations,
    Holder::PublicAccounts,
    Holder::Abroad,
    Holder::PurchaseReserve,
    Holder::PayrollReserve,
    Holder::Unknown,
];

/// The private workplaces of the counties.
const BUSINESS: [Holder; 3] = [Holder::Makers, Holder::Services, Holder::Merchants];
/// Every workplace of the counties that sells.
const SELLERS: [Holder; 4] = [
    Holder::Makers,
    Holder::Services,
    Holder::Merchants,
    Holder::PublicWorkplaces,
];
const HOUSEHOLDS: [Holder; 2] = [Holder::Earners, Holder::NoEarner];

impl Holder {
    const fn index(self) -> usize {
        self as usize
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Earners => "households with an earner",
            Self::NoEarner => "households with no earner",
            Self::Makers => "goods makers",
            Self::Services => "services",
            Self::Merchants => "merchants",
            Self::PublicWorkplaces => "public-owned workplaces",
            Self::Companies => "companies",
            Self::Organizations => "organizations",
            Self::PublicAccounts => "public accounts",
            Self::Abroad => "abroad",
            Self::PurchaseReserve => "purchase reserve",
            Self::PayrollReserve => "payroll reserve",
            Self::Unknown => "unknown",
        }
    }
}

/// What a transfer was for. A purchase is named by its buyer; the three legs of one purchase (the buyer's money
/// into the reserve, the reserve to the seller, the reserve back to the buyer) are in the buyer's row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Flow {
    Wages,
    HouseholdGoods,
    HouseholdServices,
    InputGoods,
    Restock,
    InputServices,
    Equipment,
    PublicPurchases,
    AbroadPurchases,
    OtherPurchases,
    Taxes,
    PublicTransfers,
    Payouts,
    Contributions,
    HouseholdTransfers,
    MutualAid,
    Transport,
    TradeCredit,
    Rent,
    Street,
}

const FLOWS: [Flow; 20] = [
    Flow::Wages,
    Flow::HouseholdGoods,
    Flow::HouseholdServices,
    Flow::InputGoods,
    Flow::Restock,
    Flow::InputServices,
    Flow::Equipment,
    Flow::PublicPurchases,
    Flow::AbroadPurchases,
    Flow::OtherPurchases,
    Flow::Taxes,
    Flow::PublicTransfers,
    Flow::Payouts,
    Flow::Contributions,
    Flow::HouseholdTransfers,
    Flow::MutualAid,
    Flow::Transport,
    Flow::TradeCredit,
    Flow::Rent,
    Flow::Street,
];

/// The purchases of the counties' private workplaces that their product needs: not equipment.
const INPUTS: [Flow; 3] = [Flow::InputGoods, Flow::Restock, Flow::InputServices];
const PURCHASES: [Flow; 9] = [
    Flow::HouseholdGoods,
    Flow::HouseholdServices,
    Flow::InputGoods,
    Flow::Restock,
    Flow::InputServices,
    Flow::Equipment,
    Flow::PublicPurchases,
    Flow::AbroadPurchases,
    Flow::OtherPurchases,
];

impl Flow {
    const fn index(self) -> usize {
        self as usize
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Wages => "wages",
            Self::HouseholdGoods => "households buy goods",
            Self::HouseholdServices => "households buy services",
            Self::InputGoods => "makers and services buy goods as inputs",
            Self::Restock => "merchants buy goods to sell",
            Self::InputServices => "private workplaces buy services",
            Self::Equipment => "workplaces buy equipment",
            Self::PublicPurchases => "public workplaces and accounts buy",
            Self::AbroadPurchases => "buyers abroad buy",
            Self::OtherPurchases => "companies, organizations and unknown buyers buy",
            Self::Taxes => "taxes",
            Self::PublicTransfers => "public transfers",
            Self::Payouts => "payouts to owners",
            Self::Contributions => "owners' contributions",
            Self::HouseholdTransfers => "transfers between households",
            Self::MutualAid => "mutual aid",
            Self::Transport => "transport services",
            Self::TradeCredit => "bills between businesses",
            Self::Rent => "rent and what landlords pay out of it",
            Self::Street => "street sales and thefts",
        }
    }
}

/// One sum for each kind of holder.
type Sums = [i128; HOLDERS.len()];
/// One row of sums for each flow.
type Grid = [Sums; FLOWS.len()];
type OfferKey = (SiteId, GoodId, UnitId);

/// Money in thousand millions of dollars with three decimals, rounded toward zero (the amount is in micros).
pub fn bn(micros: i128) -> String {
    const SCALE: u128 = 1_000_000_000_000_000;
    let sign = if micros < 0 { "-" } else { "" };
    let value = micros.unsigned_abs();
    format!(
        "{sign}{}.{:03}",
        value / SCALE,
        value % SCALE * 1_000 / SCALE
    )
}

fn value(quantity: u64, price: i128) -> i128 {
    i128::from(quantity) * price
}

fn over(sums: &Sums, holders: &[Holder]) -> i128 {
    holders.iter().map(|holder| sums[holder.index()]).sum()
}

fn rows(grid: &Grid, flows: &[Flow], holders: &[Holder]) -> i128 {
    flows
        .iter()
        .map(|flow| over(&grid[flow.index()], holders))
        .sum()
}

/// What is read of the opening once.
pub struct CircuitFacts {
    sites: BTreeMap<SiteId, Holder>,
    /// The workplaces of the United States dependencies, which `sites` counts abroad, by their place and trade.
    dependencies: BTreeMap<SiteId, String>,
    goods: BTreeMap<GoodId, String>,
    households: BTreeMap<FinalDemandPrincipalId, Holder>,
    /// The companies, organizations and public accounts the opening places outside the counties.
    abroad: BTreeSet<AccountId>,
    storable: BTreeSet<(GoodId, UnitId)>,
    outputs: BTreeMap<ProcessId, (GoodId, UnitId, u64)>,
    /// The line of the opening's rules for money that leaves a workplace.
    rules: String,
}

fn site_holder(function: EconomicFunction) -> Holder {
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
        | EconomicFunction::Manufacturing => Holder::Makers,
        EconomicFunction::BusinessServices
        | EconomicFunction::HouseholdServices
        | EconomicFunction::LeisureHospitality => Holder::Services,
        EconomicFunction::DistributionTransport => Holder::Merchants,
        EconomicFunction::PublicProvisioning => Holder::PublicWorkplaces,
    }
}

impl CircuitFacts {
    /// Reads the opening: who each account is. A workplace is public-owned when a public account holds a claim on
    /// it or its function is public provision; a household has an earner when a member of it is employed at the
    /// opening (as the bench's `no_earner` program reads it), and keeps that kind through the run.
    pub fn read(opening: &EconomicOpening, catalog: &MaterialCatalog) -> Self {
        let domestic = |location: String| economy_health::scope(&location) == "domestic";
        let public: BTreeSet<SiteId> = opening
            .institutions
            .ownership
            .iter()
            .filter(|claim| matches!(claim.beneficiary, AccountId::Public(_)))
            .map(|claim| claim.issuer_site_id)
            .collect();
        let sites: BTreeMap<SiteId, Holder> = opening
            .sites
            .iter()
            .map(|site| {
                let holder = if !domestic(site.location.to_string()) {
                    Holder::Abroad
                } else if public.contains(&site.site_id) {
                    Holder::PublicWorkplaces
                } else {
                    site_holder(site.function)
                };
                (site.site_id, holder)
            })
            .collect();
        let dependencies = opening
            .sites
            .iter()
            .filter_map(|site| match site.location {
                EconomicLocation::Dependency(place) => {
                    Some((site.site_id, format!("{place:?} {:?}", site.function)))
                }
                EconomicLocation::County(_) | EconomicLocation::Foreign(_) => None,
            })
            .collect();
        let goods = opening
            .commodity_labels
            .iter()
            .map(|row| (row.good_id, row.key.clone()))
            .collect();
        let mut employed: BTreeMap<FinalDemandPrincipalId, u64> = BTreeMap::new();
        for member in opening.staffing.iter().flat_map(|pool| &pool.members) {
            *employed.entry(member.member.household_id()).or_default() += member.employed;
        }
        let households: BTreeMap<FinalDemandPrincipalId, Holder> = opening
            .households
            .iter()
            .map(|household| {
                let holder = if !domestic(household.location.to_string()) {
                    Holder::Abroad
                } else if employed.get(&household.principal_id).copied().unwrap_or(0) == 0 {
                    Holder::NoEarner
                } else {
                    Holder::Earners
                };
                (household.principal_id, holder)
            })
            .collect();
        let abroad = opening
            .institutions
            .locations
            .iter()
            .filter(|row| !domestic(row.location.to_string()))
            .map(|row| row.account)
            .collect();
        let storable = catalog
            .commodities
            .iter()
            .filter(|c| matches!(c.kind, CommodityKind::Storable { .. }))
            .map(|c| (c.good_id, c.unit_id))
            .collect();
        let outputs = catalog
            .process_outputs
            .iter()
            .map(|o| (o.process_id, (o.good_id, o.unit_id, o.quantity_per_batch)))
            .collect();
        let mut facts = Self {
            sites,
            dependencies,
            goods,
            households,
            abroad,
            storable,
            outputs,
            rules: String::new(),
        };
        facts.rules = facts.rules_line(opening, catalog);
        facts
    }

    fn holder(&self, account: AccountId) -> Holder {
        if self.abroad.contains(&account) {
            return Holder::Abroad;
        }
        match account {
            AccountId::Site(site) => self.sites.get(&site).copied().unwrap_or(Holder::Unknown),
            AccountId::Household(principal) => self
                .households
                .get(&principal)
                .copied()
                .unwrap_or(Holder::Unknown),
            AccountId::Company(_) => Holder::Companies,
            AccountId::Organization(_) => Holder::Organizations,
            AccountId::Public(_) => Holder::PublicAccounts,
        }
    }

    /// The name of the kind of holder a workplace is.
    pub fn kind(&self, site: SiteId) -> &'static str {
        self.holder(AccountId::Site(site)).name()
    }

    /// The name of the kind of holder a workplace is, with the dependencies apart from the regions abroad.
    pub fn place_kind(&self, site: SiteId) -> &'static str {
        if self.dependencies.contains_key(&site) {
            "dependencies"
        } else {
            self.kind(site)
        }
    }

    /// The place and the trade of a workplace in a dependency; `None` elsewhere.
    pub fn dependency(&self, site: SiteId) -> Option<&str> {
        self.dependencies.get(&site).map(String::as_str)
    }

    /// The opening's name for a good.
    pub fn good(&self, good: GoodId) -> &str {
        self.goods.get(&good).map_or("unnamed", String::as_str)
    }

    /// The workplaces of each kind and those of them holding under one dollar of cash.
    pub fn without_cash(&self, state: &MaterialCircuitState) -> BTreeMap<&'static str, (u64, u64)> {
        let mut kinds = BTreeMap::new();
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            return kinds;
        };
        for site in self.sites.keys() {
            let cash = economy
                .book
                .cash(AccountId::Site(*site))
                .map_or(0, Currency::micro_units);
            let entry: &mut (u64, u64) = kinds.entry(self.kind(*site)).or_default();
            entry.0 += 1;
            entry.1 += u64::from(cash < 1_000_000);
        }
        kinds
    }

    /// Whether a workplace is one of the counties'.
    pub fn is_domestic(&self, site: SiteId) -> bool {
        SELLERS.contains(&self.holder(AccountId::Site(site)))
    }

    fn place(&self, location: MoneyLocation) -> Holder {
        match location {
            MoneyLocation::Cash(account) => self.holder(account),
            MoneyLocation::PurchaseReserve(_) => Holder::PurchaseReserve,
            MoneyLocation::PayrollReserve(_) => Holder::PayrollReserve,
        }
    }

    /// The opening's rules by which money leaves a workplace other than for wages and purchases, counted over the
    /// counties' private workplaces: payouts to owners, taxes and equipment.
    fn rules_line(&self, opening: &EconomicOpening, catalog: &MaterialCatalog) -> String {
        let private = |site: SiteId| {
            self.sites
                .get(&site)
                .is_some_and(|holder| BUSINESS.contains(holder))
        };
        let institutions = &opening.institutions;
        let payouts: Vec<_> = institutions
            .distributions
            .iter()
            .filter(|row| private(row.issuer_site_id))
            .collect();
        let shares: BTreeSet<u16> = payouts.iter().map(|r| r.earnings_fraction_bps).collect();
        let caps: i128 = payouts.iter().map(|r| r.period_cap.micro_units()).sum();
        let floors: i128 = payouts.iter().map(|r| r.cash_floor.micro_units()).sum();
        let mut claims: Sums = [0; HOLDERS.len()];
        let mut issuers: BTreeSet<SiteId> = BTreeSet::new();
        for claim in &institutions.ownership {
            if private(claim.issuer_site_id) {
                claims[self.holder(claim.beneficiary).index()] += 1;
                issuers.insert(claim.issuer_site_id);
            }
        }
        let owners: BTreeSet<AccountId> = institutions
            .ownership
            .iter()
            .filter(|claim| private(claim.issuer_site_id))
            .map(|claim| claim.beneficiary)
            .filter(|owner| HOUSEHOLDS.contains(&self.holder(*owner)))
            .collect();
        let taxed = institutions
            .taxes
            .iter()
            .filter(|row| matches!(row.payer, AccountId::Site(site) if private(site)))
            .count();
        let equipment = catalog.equipment_content().map_or(0, |content| {
            content
                .investment_policies
                .iter()
                .filter(|policy| {
                    content
                        .bindings
                        .iter()
                        .any(|b| b.process_id == policy.process_id && private(b.site_id))
                })
                .count()
        });
        let mut text = format!(
            "MONEY-CIRCUIT OPENING RULES: of the counties' {} private workplaces, {} have a payout policy (shares of earnings in bps {shares:?}; the caps of a period sum to {}, the cash floors to {}) and {} have an owner's claim: claims held by",
            self.sites.values().filter(|h| BUSINESS.contains(h)).count(),
            payouts.len(),
            bn(caps),
            bn(floors),
            issuers.len(),
        );
        for holder in HOLDERS {
            if claims[holder.index()] != 0 {
                let _ = write!(text, " {} {};", holder.name(), claims[holder.index()]);
            }
        }
        let households = |kind: Holder| self.households.values().filter(|h| **h == kind).count();
        let _ = write!(
            text,
            " {} county household accounts own a claim, of {} with an earner and {} with none; company payout policies {}; tax rows on these workplaces {}; equipment purchase policies of these workplaces {}; public budgets {}, standing public allocations {}, public programs {}",
            owners.len(),
            households(Holder::Earners),
            households(Holder::NoEarner),
            opening.policies.company_payouts.len(),
            taxed,
            equipment,
            institutions.public_budgets.len(),
            institutions.public_allocations.len(),
            institutions.programs.len(),
        );
        text
    }

    /// The line of the opening's rules, for the head of the print.
    pub fn rules(&self) -> &str {
        &self.rules
    }

    /// The money of each kind of holder in a state's book: cash, and the two reserves.
    fn balances(&self, state: &MaterialCircuitState) -> Sums {
        let book = economy_health::economy(state).book.snapshot();
        let mut sums: Sums = [0; HOLDERS.len()];
        for account in &book.accounts {
            sums[self.holder(account.id).index()] += account.cash.micro_units();
        }
        for purchase in &book.purchases {
            sums[Holder::PurchaseReserve.index()] += purchase
                .reserved_amount()
                .expect("a valid purchase reserve")
                .micro_units();
        }
        for shift in &book.shifts {
            sums[Holder::PayrollReserve.index()] += shift
                .reserved_amount()
                .expect("a valid payroll reserve")
                .micro_units();
        }
        sums
    }

    /// The stock each kind of seller holds of what it offers, at its own posted price.
    fn stock_on_offer(&self, state: &MaterialCircuitState) -> Sums {
        let prices = prices(state);
        let mut sums: Sums = [0; HOLDERS.len()];
        for row in &state.inventory {
            if let Some(price) = prices.get(&(row.site_id, row.good_id, row.unit_id)) {
                let holder = self.holder(AccountId::Site(row.site_id));
                sums[holder.index()] += value(row.quantity, *price);
            }
        }
        sums
    }
}

/// Every seller's posted price in a state, in micros.
fn prices(state: &MaterialCircuitState) -> BTreeMap<OfferKey, i128> {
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
pub struct CircuitOpen {
    period: u64,
    balances: Sums,
    /// The buyer of each purchase whose money is in the reserve at the open.
    buyers: BTreeMap<OutboundOrderId, AccountId>,
    prices: BTreeMap<OfferKey, i128>,
    stock: Sums,
}

impl CircuitOpen {
    /// Reads the state at the open of its period.
    pub fn read(facts: &CircuitFacts, state: &MaterialCircuitState) -> Self {
        let buyers = economy_health::economy(state)
            .book
            .purchases()
            .map(|purchase| (purchase.order, purchase.buyer))
            .collect();
        Self {
            period: state.period,
            balances: facts.balances(state),
            buyers,
            prices: prices(state),
            stock: facts.stock_on_offer(state),
        }
    }
}

/// What the print keeps from one close to the next: the orders that buy equipment.
#[derive(Default)]
pub struct Carried {
    equipment: BTreeSet<OrderId>,
}

/// The postings of one period, summed.
struct Postings {
    /// Every posting, by flow and by where it landed. A transfer's two postings are in one row, so a row sums
    /// to 0.
    grid: Grid,
    /// What sellers were paid at delivery, by the buyer's flow and the seller's kind.
    receipts: Grid,
    /// What buyers put into the purchase reserve less what came back to them, by flow and the buyer's kind.
    outlay: Grid,
    /// What employers put into the payroll reserve less what came back to them.
    payroll: Sums,
    /// Purchase postings whose buyer was not in the reserve at the open and not reserved in the period.
    unknown_buyers: u64,
}

fn purchase_flow(order: OutboundOrderId, buyer: Holder, carried: &Carried) -> Flow {
    let is_service = matches!(order, OutboundOrderId::Service(_));
    match buyer {
        Holder::Earners | Holder::NoEarner if is_service => Flow::HouseholdServices,
        Holder::Earners | Holder::NoEarner => Flow::HouseholdGoods,
        Holder::PublicWorkplaces | Holder::PublicAccounts => Flow::PublicPurchases,
        Holder::Abroad => Flow::AbroadPurchases,
        Holder::Makers | Holder::Services | Holder::Merchants => match order {
            OutboundOrderId::Delivery(id) if carried.equipment.contains(&id) => Flow::Equipment,
            OutboundOrderId::Service(_) => Flow::InputServices,
            _ if buyer == Holder::Merchants => Flow::Restock,
            _ => Flow::InputGoods,
        },
        Holder::Companies
        | Holder::Organizations
        | Holder::PurchaseReserve
        | Holder::PayrollReserve
        | Holder::Unknown => Flow::OtherPurchases,
    }
}

const fn cash_flow(purpose: CashTransferPurpose) -> Flow {
    match purpose {
        CashTransferPurpose::Tax => Flow::Taxes,
        CashTransferPurpose::PublicTransfer => Flow::PublicTransfers,
        CashTransferPurpose::HouseholdTransfer => Flow::HouseholdTransfers,
        CashTransferPurpose::OwnershipDistribution => Flow::Payouts,
        CashTransferPurpose::CapitalContribution => Flow::Contributions,
        CashTransferPurpose::TransportService => Flow::Transport,
        CashTransferPurpose::MutualAid | CashTransferPurpose::OrganizationPayment => {
            Flow::MutualAid
        }
        CashTransferPurpose::TradeCredit
        | CashTransferPurpose::TradeCreditPayment
        | CashTransferPurpose::PublicDebtSale
        | CashTransferPurpose::PublicDebtInterest
        | CashTransferPurpose::PublicDebtRepayment => Flow::TradeCredit,
        CashTransferPurpose::Rent
        | CashTransferPurpose::RentWithheld
        | CashTransferPurpose::RentReleased
        | CashTransferPurpose::RentReturned
        | CashTransferPurpose::MortgagePayment
        | CashTransferPurpose::HomeLoanInterest
        | CashTransferPurpose::HomeLoanPrincipal
        | CashTransferPurpose::HomePurchase
        | CashTransferPurpose::RentTake => Flow::Rent,
        CashTransferPurpose::StreetSale | CashTransferPurpose::Theft => Flow::Street,
    }
}

fn postings(
    facts: &CircuitFacts,
    open: &CircuitOpen,
    stepped: &BenchPeriod,
    carried: &Carried,
) -> Postings {
    let transfers = &stepped.receipts.money_transfers;
    let mut buyers = open.buyers.clone();
    for transfer in transfers {
        let MoneyTransferPurpose::PurchaseReservation(order) = transfer.purpose else {
            continue;
        };
        for posting in [&transfer.debit, &transfer.credit] {
            if let MoneyLocation::Cash(buyer) = posting.location {
                buyers.insert(order, buyer);
            }
        }
    }
    let mut sums = Postings {
        grid: [[0; HOLDERS.len()]; FLOWS.len()],
        receipts: [[0; HOLDERS.len()]; FLOWS.len()],
        outlay: [[0; HOLDERS.len()]; FLOWS.len()],
        payroll: [0; HOLDERS.len()],
        unknown_buyers: 0,
    };
    for transfer in transfers {
        let purchase = match transfer.purpose {
            MoneyTransferPurpose::PurchaseReservation(order)
            | MoneyTransferPurpose::DeliverySettlement(order)
            | MoneyTransferPurpose::PurchaseRefund(order) => Some(order),
            _ => None,
        };
        let flow = match (transfer.purpose, purchase) {
            (_, Some(order)) => {
                let buyer = buyers.get(&order).map_or_else(
                    || {
                        sums.unknown_buyers += 1;
                        Holder::Unknown
                    },
                    |buyer| facts.holder(*buyer),
                );
                purchase_flow(order, buyer, carried)
            }
            (MoneyTransferPurpose::Cash(purpose), None) => cash_flow(purpose),
            _ => Flow::Wages,
        };
        let is_settlement = matches!(
            transfer.purpose,
            MoneyTransferPurpose::DeliverySettlement(_)
        );
        for posting in [&transfer.debit, &transfer.credit] {
            let holder = facts.place(posting.location).index();
            let delta = posting.delta.micro_units();
            sums.grid[flow.index()][holder] += delta;
            if !matches!(posting.location, MoneyLocation::Cash(_)) {
                continue;
            }
            match (purchase.is_some(), flow) {
                (true, _) if is_settlement => sums.receipts[flow.index()][holder] += delta,
                (true, _) => sums.outlay[flow.index()][holder] -= delta,
                (false, Flow::Wages)
                    if !matches!(transfer.purpose, MoneyTransferPurpose::WagePayment(_)) =>
                {
                    sums.payroll[holder] -= delta;
                }
                _ => {}
            }
        }
    }
    sums
}

/// One kind of seller's product of the period at the prices posted at the open.
#[derive(Clone, Copy, Default)]
struct Offered {
    /// Goods: the batches the period's production receipts planned and made.
    goods_planned: i128,
    goods_made: i128,
    /// Services: what the period's capacity allowed, what was made, and what of it went to a buyer.
    service_capacity: i128,
    service_made: i128,
    service_taken: i128,
    /// Production receipts of a storable product whose seller posted no price for it.
    unpriced: u64,
}

fn offered(
    facts: &CircuitFacts,
    open: &CircuitOpen,
    stepped: &BenchPeriod,
) -> [Offered; HOLDERS.len()] {
    let mut sums = [Offered::default(); HOLDERS.len()];
    for row in &stepped.receipts.production {
        let Some((good, unit, per_batch)) = facts.outputs.get(&row.process_id).copied() else {
            continue;
        };
        if !facts.storable.contains(&(good, unit)) {
            continue;
        }
        let entry = &mut sums[facts.holder(AccountId::Site(row.site_id)).index()];
        let Some(price) = open.prices.get(&(row.site_id, good, unit)) else {
            entry.unpriced += 1;
            continue;
        };
        entry.goods_planned += value(row.planned_batches, *price) * i128::from(per_batch);
        entry.goods_made += value(row.produced_batches, *price) * i128::from(per_batch);
    }
    for row in &stepped.receipts.service_markets {
        sums[facts.holder(AccountId::Site(row.site_id)).index()].service_capacity +=
            value(row.available_capacity, row.old_price.micro_units());
    }
    for row in &stepped.receipts.service_outputs {
        let entry = &mut sums[facts.holder(AccountId::Site(row.site_id)).index()];
        let Some(price) = open.prices.get(&(row.site_id, row.good_id, row.unit_id)) else {
            entry.unpriced += 1;
            continue;
        };
        entry.service_made += value(row.produced_quantity, *price);
        entry.service_taken += value(row.allocated_quantity, *price);
    }
    sums
}

/// What the period made, in micros at the prices posted at the open, from the figures of the OUTPUT lines.
#[derive(Clone, Copy, Default)]
pub struct Made {
    /// Goods made by every kind of seller.
    pub goods: i128,
    /// Services made by every kind of seller, and the part of the private service providers.
    pub services: i128,
    pub private_services: i128,
}

/// The goods and the services made in the period.
pub fn made(facts: &CircuitFacts, open: &CircuitOpen, stepped: &BenchPeriod) -> Made {
    let sums = offered(facts, open, stepped);
    let mut made = Made {
        private_services: sums[Holder::Services.index()].service_made,
        ..Made::default()
    };
    for holder in SELLERS {
        made.goods += sums[holder.index()].goods_made;
        made.services += sums[holder.index()].service_made;
    }
    made
}

/// What one kind of household needed and asked of the sellers, at the prices it was quoted.
#[derive(Clone, Copy, Default)]
struct Asked {
    /// Goods: the period's requirement and what was wanted with the stock target (each once for an account and
    /// a product, at the first seller's quote), what was asked of the sellers, admitted and handed over.
    required: i128,
    desired: i128,
    requested: i128,
    admitted: i128,
    fulfilled: i128,
    /// Services: asked, admitted and performed.
    service_requested: i128,
    service_admitted: i128,
    service_performed: i128,
}

fn asked(facts: &CircuitFacts, stepped: &BenchPeriod) -> [Asked; HOLDERS.len()] {
    let mut sums = [Asked::default(); HOLDERS.len()];
    let mut seen: BTreeSet<(FinalDemandPrincipalId, GoodId, UnitId)> = BTreeSet::new();
    for row in &stepped.receipts.household_demand {
        let entry = &mut sums[facts.holder(AccountId::Household(row.principal_id)).index()];
        let price = row.unit_price.micro_units();
        if seen.insert((row.principal_id, row.good_id, row.unit_id)) {
            entry.required += value(row.required_quantity, price);
            entry.desired += value(row.desired_quantity, price);
        }
        entry.requested += value(row.requested_quantity, price);
        entry.admitted += value(row.admitted_quantity, price);
        entry.fulfilled += value(row.fulfilled_quantity, price);
    }
    for row in &stepped.receipts.service_performance {
        let entry = &mut sums[facts.holder(row.buyer).index()];
        let price = row.unit_price.micro_units();
        entry.service_requested += value(row.requested_quantity, price);
        entry.service_admitted += value(row.admitted_quantity, price);
        entry.service_performed += value(row.performed_quantity, price);
    }
    sums
}

fn flow_lines(period: u64, sums: &Postings) -> Vec<String> {
    let mut lines = Vec::new();
    for flow in FLOWS {
        let row = &sums.grid[flow.index()];
        if row.iter().all(|sum| *sum == 0) {
            continue;
        }
        let mut text = format!("MONEY-CIRCUIT {period} FLOW {}:", flow.name());
        for holder in HOLDERS {
            if row[holder.index()] != 0 {
                let _ = write!(text, " {} {};", holder.name(), bn(row[holder.index()]));
            }
        }
        let _ = write!(text, " the row sums to {} micros", row.iter().sum::<i128>());
        lines.push(text);
    }
    if sums.unknown_buyers != 0 {
        lines.push(format!(
            "MONEY-CIRCUIT {period} FLOW purchase postings with no known buyer: {}",
            sums.unknown_buyers
        ));
    }
    lines
}

/// The money of each kind of holder at the open and after the step, against the period's postings. Returns the
/// lines and the sum of the residuals' sizes.
fn cash_lines(period: u64, open: &Sums, close: &Sums, grid: &Grid) -> (Vec<String>, i128) {
    let mut lines = Vec::new();
    let mut unexplained = 0_i128;
    for holder in HOLDERS {
        let (at_open, at_close) = (open[holder.index()], close[holder.index()]);
        let posted: i128 = grid.iter().map(|row| row[holder.index()]).sum();
        let residual = at_close - at_open - posted;
        unexplained += residual.abs();
        if at_open == 0 && at_close == 0 && posted == 0 {
            continue;
        }
        lines.push(format!(
            "MONEY-CIRCUIT {period} CASH {}: open {}, close {}, change {}, postings {}, residual {residual} micros",
            holder.name(),
            bn(at_open),
            bn(at_close),
            bn(at_close - at_open),
            bn(posted),
        ));
    }
    lines.push(format!(
        "MONEY-CIRCUIT {period} CASH all holders: open {}, close {}, change {} micros, residuals {unexplained} micros",
        bn(open.iter().sum()),
        bn(close.iter().sum()),
        close.iter().sum::<i128>() - open.iter().sum::<i128>(),
    ));
    (lines, unexplained)
}

/// What the counties' sellers were paid at delivery, by who bought, and what the sellers abroad were paid.
fn sales_lines(period: u64, sums: &Postings) -> Vec<String> {
    let mut text =
        format!("MONEY-CIRCUIT {period} SALES of the counties' sellers, paid at delivery:");
    for flow in PURCHASES {
        let paid = over(&sums.receipts[flow.index()], &SELLERS);
        if paid != 0 {
            let _ = write!(text, " {} {};", flow.name(), bn(paid));
        }
    }
    let abroad = |flows: &[Flow]| rows(&sums.receipts, flows, &[Holder::Abroad]);
    let _ = write!(
        text,
        " in all {}; sellers abroad were paid {} by buyers of the counties and {} by buyers abroad",
        bn(rows(&sums.receipts, &PURCHASES, &SELLERS)),
        bn(abroad(&PURCHASES) - abroad(&[Flow::AbroadPurchases])),
        bn(abroad(&[Flow::AbroadPurchases])),
    );
    vec![text]
}

fn output_lines(
    period: u64,
    facts: &CircuitFacts,
    open: &CircuitOpen,
    after: &MaterialCircuitState,
    stepped: &BenchPeriod,
    sums: &Postings,
) -> (Vec<String>, i128) {
    let made = offered(facts, open, stepped);
    let closing = facts.stock_on_offer(after);
    let mut lines = Vec::new();
    let mut total = 0_i128;
    for holder in SELLERS {
        let row = made[holder.index()];
        total += row.goods_made + row.service_made;
        lines.push(format!(
            "MONEY-CIRCUIT {period} OUTPUT {} at the prices posted at the open: goods planned {}, goods made {}; services the capacity allowed {}, services made {}, of them taken by a buyer {}; stock on offer at the open {} and after the close at the prices then {}; paid at delivery {}; unpriced receipts {}",
            holder.name(),
            bn(row.goods_planned),
            bn(row.goods_made),
            bn(row.service_capacity),
            bn(row.service_made),
            bn(row.service_taken),
            bn(open.stock[holder.index()]),
            bn(closing[holder.index()]),
            bn(rows(&sums.receipts, &PURCHASES, &[holder])),
            row.unpriced,
        ));
    }
    (lines, total)
}

fn household_lines(
    period: u64,
    facts: &CircuitFacts,
    open: &CircuitOpen,
    close: &Sums,
    stepped: &BenchPeriod,
    sums: &Postings,
) -> Vec<String> {
    let needs = asked(facts, stepped);
    let mut lines = Vec::new();
    for holder in HOUSEHOLDS {
        let i = holder.index();
        let need = needs[i];
        let got = |flow: Flow| sums.grid[flow.index()][i];
        lines.push(format!(
            "MONEY-CIRCUIT {period} HOUSEHOLDS {}: cash at the open {}; wages {}, payouts {}, public transfers {}, taxes {}, other transfers {}; put into goods {} and services {} (less what came back); cash after the close {}; goods at the quotes: required {}, wanted with the stock target {}, asked {}, admitted {}, handed over {}; services at the quotes: asked {}, admitted {}, performed {}",
            holder.name(),
            bn(open.balances[i]),
            bn(got(Flow::Wages)),
            bn(got(Flow::Payouts)),
            bn(got(Flow::PublicTransfers)),
            bn(got(Flow::Taxes)),
            bn(got(Flow::HouseholdTransfers) + got(Flow::MutualAid) + got(Flow::Contributions)),
            bn(sums.outlay[Flow::HouseholdGoods.index()][i]),
            bn(sums.outlay[Flow::HouseholdServices.index()][i]),
            bn(close[i]),
            bn(need.required),
            bn(need.desired),
            bn(need.requested),
            bn(need.admitted),
            bn(need.fulfilled),
            bn(need.service_requested),
            bn(need.service_admitted),
            bn(need.service_performed),
        ));
    }
    lines
}

/// The surplus of one group of workplaces and what became of it: receipts less wages less inputs, then taxes,
/// payouts, equipment and the rest, and what stayed in their cash.
fn surplus_line(period: u64, name: &str, holders: &[Holder], sums: &Postings) -> (String, i128) {
    let receipts = rows(&sums.receipts, &PURCHASES, holders);
    let wages = over(&sums.payroll, holders);
    let inputs = rows(&sums.outlay, &INPUTS, holders);
    let surplus = receipts - wages - inputs;
    let equipment = over(&sums.outlay[Flow::Equipment.index()], holders);
    let taxes = -over(&sums.grid[Flow::Taxes.index()], holders);
    let payouts = -over(&sums.grid[Flow::Payouts.index()], holders);
    let grants = over(&sums.grid[Flow::PublicTransfers.index()], holders);
    let contributions = over(&sums.grid[Flow::Contributions.index()], holders);
    let idle = rows(&sums.grid, &FLOWS, holders);
    let other = surplus - equipment - taxes - payouts + grants + contributions - idle;
    let text = format!(
        "MONEY-CIRCUIT {period} SURPLUS {name}: receipts {}, wages {}, inputs {}, surplus {}; of it taxes {}, payouts to owners {}, equipment {}, less public transfers received {} and owners' contributions received {}, other outlays {}; left in their cash {}",
        bn(receipts),
        bn(wages),
        bn(inputs),
        bn(surplus),
        bn(taxes),
        bn(payouts),
        bn(equipment),
        bn(grants),
        bn(contributions),
        bn(other),
        bn(idle),
    );
    (text, surplus)
}

/// What the engine's own receipts say of payouts, equipment and taxes at the counties' private workplaces.
fn decision_lines(period: u64, facts: &CircuitFacts, stepped: &BenchPeriod) -> Vec<String> {
    let private = |site: SiteId| {
        facts
            .sites
            .get(&site)
            .is_some_and(|holder| BUSINESS.contains(holder))
    };
    let receipts = &stepped.receipts;
    let mut issuers: BTreeMap<SiteId, (i128, i128)> = BTreeMap::new();
    let mut paid = 0_i128;
    for row in &receipts.distributions {
        if private(row.issuer_site_id) {
            issuers.insert(
                row.issuer_site_id,
                (
                    row.eligible_earnings.micro_units(),
                    row.declared_total.micro_units(),
                ),
            );
            paid += row.paid.micro_units();
        }
    }
    let earning = issuers.values().filter(|(earned, _)| *earned > 0).count();
    let silent = issuers
        .values()
        .filter(|(earned, declared)| *earned > 0 && *declared == 0)
        .count();
    let company: i128 = receipts
        .company_distributions
        .iter()
        .map(|row| row.paid.micro_units())
        .sum();
    let mut lines = vec![format!(
        "MONEY-CIRCUIT {period} PAYOUT RECEIPTS private workplaces: {} with a receipt, {earning} with earnings to pay from summing to {}, declared {}, paid {paid_text}; {silent} with earnings declared nothing; companies paid their owners {}",
        issuers.len(),
        bn(issuers.values().map(|(earned, _)| *earned).sum()),
        bn(issuers.values().map(|(_, declared)| *declared).sum()),
        bn(company),
        paid_text = bn(paid),
    )];
    let (mut rows, mut buying) = (0_u64, 0_u64);
    let (mut asked, mut admitted, mut free, mut budget) = (0_i128, 0_i128, 0_i128, 0_i128);
    for row in &receipts.investment {
        if !private(row.site_id) {
            continue;
        }
        let price = row.unit_price.micro_units();
        rows += 1;
        buying += u64::from(row.admitted_units > 0);
        asked += value(
            row.replacement_requested_units + row.expansion_requested_units,
            price,
        );
        admitted += value(row.admitted_units, price);
        free += row.free_cash.micro_units();
        budget += row.earnings_budget.micro_units();
    }
    lines.push(format!(
        "MONEY-CIRCUIT {period} EQUIPMENT RECEIPTS private workplaces: {rows} decisions, {buying} bought; asked (replacement and expansion) {}, admitted {}; their cash above the floor {}, their budgets from earnings {}",
        bn(asked),
        bn(admitted),
        bn(free),
        bn(budget),
    ));
    let (mut assessed, mut collected) = (0_i128, 0_i128);
    for row in &receipts.taxes {
        assessed += row.assessed.micro_units();
        collected += row.collected.micro_units();
    }
    lines.push(format!(
        "MONEY-CIRCUIT {period} TAX RECEIPTS all payers: assessed {}, collected {}",
        bn(assessed),
        bn(collected),
    ));
    lines
}

/// The lines of one close. `open` is the state before the step, `after` the state after it; `carried` holds the
/// equipment orders of the closes before and takes this close's.
///
/// # Errors
/// A state at the open of another period than the step's.
pub fn close(
    facts: &CircuitFacts,
    open: &CircuitOpen,
    stepped: &BenchPeriod,
    after: &MaterialCircuitState,
    carried: &mut Carried,
) -> Result<Vec<String>, String> {
    let period = stepped.period;
    if open.period != period {
        return Err(format!(
            "the state at the open is of period {}, the step closed period {period}",
            open.period
        ));
    }
    carried.equipment.extend(
        stepped
            .receipts
            .investment
            .iter()
            .filter(|row| row.admitted_units > 0)
            .map(|row| row.order_id),
    );
    let sums = postings(facts, open, stepped, carried);
    let closing = facts.balances(after);
    let mut lines = flow_lines(period, &sums);
    let (cash, residual) = cash_lines(period, &open.balances, &closing, &sums.grid);
    lines.extend(cash);
    lines.extend(sales_lines(period, &sums));
    let (output, made) = output_lines(period, facts, open, after, stepped, &sums);
    lines.extend(output);
    lines.extend(household_lines(
        period, facts, open, &closing, stepped, &sums,
    ));
    for holder in BUSINESS {
        lines.push(surplus_line(period, holder.name(), &[holder], &sums).0);
    }
    let (all, surplus) = surplus_line(period, "all private workplaces", &BUSINESS, &sums);
    lines.push(all);
    lines.push(
        surplus_line(
            period,
            "public-owned workplaces",
            &[Holder::PublicWorkplaces],
            &sums,
        )
        .0,
    );
    lines.extend(decision_lines(period, facts, stepped));
    let change = |holders: &[Holder]| over(&closing, holders) - over(&open.balances, holders);
    let household = |flows: &[Flow]| rows(&sums.grid, flows, &HOUSEHOLDS);
    lines.push(format!(
        "MONEY-CIRCUIT {period} SUMMARY: wages to households {}; other household income {}; household spending {}; private input spending {}; private equipment spending {}; output made at posted prices {}; sellers paid {}; private surplus {}; change in cash: households {}, private workplaces {}, public workplaces and accounts {}, abroad {}, companies and organizations {}, reserves {}; residual {residual} micros",
        bn(household(&[Flow::Wages])),
        bn(household(&[Flow::Payouts, Flow::PublicTransfers, Flow::HouseholdTransfers, Flow::MutualAid])),
        bn(rows(&sums.outlay, &[Flow::HouseholdGoods, Flow::HouseholdServices], &HOUSEHOLDS)),
        bn(rows(&sums.outlay, &INPUTS, &BUSINESS)),
        bn(over(&sums.outlay[Flow::Equipment.index()], &BUSINESS)),
        bn(made),
        bn(rows(&sums.receipts, &PURCHASES, &SELLERS)),
        bn(surplus),
        bn(change(&HOUSEHOLDS)),
        bn(change(&BUSINESS)),
        bn(change(&[Holder::PublicWorkplaces, Holder::PublicAccounts])),
        bn(change(&[Holder::Abroad])),
        bn(change(&[Holder::Companies, Holder::Organizations, Holder::Unknown])),
        bn(change(&[Holder::PurchaseReserve, Holder::PayrollReserve])),
    ));
    Ok(lines)
}

/// The text of the new lines for a reader of the print.
pub fn header() -> String {
    "MONEY-CIRCUIT lines (PER-370), printed after each close's work limits and never asserted. Money is in thousand millions of dollars, rounded toward zero; a residual is in micros. Holders: the counties' household accounts with and with no earner at the opening; the counties' private workplaces as goods makers, services and merchants (distribution and transport); the counties' public-owned workplaces; companies, organizations and public accounts; every account outside the counties as abroad; and the two reserves, money a buyer or an employer has paid in and a seller or a worker has not yet been paid. FLOW k gives each kind of transfer's postings by where they landed, and each row sums to 0: wages are the three payroll transfers; a purchase is in the row of its buyer with its three transfers (into the reserve, to the seller at delivery, back to the buyer). An order is equipment when an equipment decision of the run admitted it; an equipment order open at the opening is read as an input. CASH k gives each holder's money in the book at the open and after the step, the sum of its postings, and the residual between them. SALES k gives what the sellers were paid at delivery by the buyer's row. OUTPUT k values what each kind of seller planned and made at the price it posted at the open, beside its stock of what it offers and what it was paid. HOUSEHOLDS k gives what each kind of household was paid and paid, and the value of what it needed, asked and was admitted at the quotes (the goods rows are the household demand receipts alone, an ask is valued at the quote of its own period and may be counted at more than one seller, so only the admitted and handed-over figures are sums of money). SURPLUS k is receipts at delivery less the payroll paid in less the inputs paid in, and what became of it. The RECEIPTS lines are the engine's own payout, equipment and tax receipts.".to_owned()
}

#[cfg(test)]
mod tests {
    use super::bn;

    #[test]
    fn money_is_printed_in_thousand_millions_toward_zero() {
        assert_eq!(bn(1_234_567_890_123_456_789), "1234.567");
        assert_eq!(bn(-1_999_999_999_999), "-0.001");
        assert_eq!(bn(0), "0.000");
    }
}
