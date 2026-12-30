//! What the households of the counties got for their money in one period (ADR461), as lines of print for a play of
//! the game: for each product, the money paid, the part of it that was wages, the hours of labour in it and the
//! part of those hours worked abroad; what crosses from one country to another as goods, services and profit; the two classes that sell their labour; and each region's public accounts.
//! The hours are a ledger's that this print keeps from the play's opening (ADR322 H1): the opening's stocks at their
//! recipe hours, then each period's work. The hours worked abroad are what is left when a second ledger,
//! where no hour is worked abroad but the few that install machines, is taken from it.
use super::{economy_health, value_lines};
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, FinalDemandPrincipalId, GoodId, MaterialCatalog,
    MaterialCircuitState, MerchantHandlingReceipt, MoneyLocation, MoneyTransferPurpose,
    OutboundOrderId, SiteId,
};
use babylon_persistence::economic_catalog::EconomicOpening;
use babylon_persistence::national_economy::ValueOpening;
use babylon_recorded_labor::{
    self as labor, Book, Carry, Claim, FoldedPeriod, LaborNode, LaborReceiptFamily, PeriodView,
    Purses, ReceiptView,
};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::MaterialTickReceipts;
use babylon_tick::profit_rate::RecipeHours;
use std::collections::{BTreeMap, BTreeSet};

type Session = MaterialReplaySession<HypergraphStore>;

/// The world as a period opens.
pub struct BasketOpen {
    state: MaterialCircuitState,
}

impl BasketOpen {
    pub fn read(live: &Session) -> Option<Self> {
        let world = live.material();
        world.class_hours()?;
        Some(Self {
            state: world.state().clone(),
        })
    }
}

pub struct Basket {
    goods: BTreeMap<GoodId, String>,
    places: Places,
    homes: BTreeSet<FinalDemandPrincipalId>,
    abroad: BTreeSet<SiteId>,
    /// The catalog in which a batch abroad takes one hour, the least a recipe may take.
    at_home: Option<MaterialCatalog>,
    /// The hours in every stock, and each household's money by kind.
    whole: Option<(Book, Purses)>,
    /// The hours worked at home in every stock.
    book: Option<Book>,
}

#[derive(Default)]
struct Bought {
    money: f64,
    wages: f64,
    hours: f64,
    through_wages: f64,
    abroad: f64,
}

#[allow(
    clippy::cast_precision_loss,
    reason = "a printed figure keeps six digits, and a double holds fifteen"
)]
fn real(value: i128) -> f64 {
    value as f64
}

fn hours(micro_hours: u128) -> f64 {
    real(micro_hours.cast_signed()) / 1e6
}

/// The hours in the opening's stocks, each at what its recipe takes.
fn opening_book(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> Result<Book, String> {
    let recipes = RecipeHours::of_catalog(catalog, state).map_err(|e| format!("{e:?}"))?;
    let (book, _) = recipes
        .opening_book(catalog, state)
        .map_err(|e| format!("{e:?}"))?;
    Ok(book)
}

impl Basket {
    pub fn read(opening: &EconomicOpening, value: &ValueOpening) -> Self {
        Self {
            goods: opening
                .commodity_labels
                .iter()
                .map(|row| (row.good_id, row.key.clone()))
                .collect(),
            places: Places::read(value),
            homes: opening
                .households
                .iter()
                .filter(|row| matches!(row.location, EconomicLocation::County(_)))
                .map(|row| row.principal_id)
                .collect(),
            abroad: opening
                .sites
                .iter()
                .filter(|row| matches!(row.location, EconomicLocation::Foreign(_)))
                .map(|row| row.site_id)
                .collect(),
            at_home: None,
            whole: None,
            book: None,
        }
    }

    /// The lines of one close.
    pub fn close(
        &mut self,
        open: Option<BasketOpen>,
        period: u64,
        receipts: &MaterialTickReceipts,
        live: &Session,
    ) -> (Vec<String>, BTreeMap<String, i128>) {
        let mut trade = BTreeMap::new();
        let Some(open) = open else {
            return (Vec::new(), trade);
        };
        let mut lines = match self.bought(&open, receipts, live) {
            Ok((rows, across)) => {
                trade = net_trade(&across);
                rows.into_iter()
                .map(|(good, row)| {
                    format!(
                        "VALUE {period} BASKET {good}: paid {:.3}, of it wages {:.3} (thousand million dollars); holds {:.4}, of it through wages {:.4} and worked abroad {:.4} (thousand million hours)",
                        row.money / 1e9,
                        row.wages / 1e9,
                        row.hours / 1e9,
                        row.through_wages / 1e9,
                        row.abroad / 1e9,
                    )
                })
                .chain(across.into_iter().map(|((from, to), row)| {
                    format!(
                        "VALUE {period} ACROSS {from} to {to}: goods hold {:.5} for {:.4}, services hold {:.5} for {:.4}, profit {:.4} (thousand million hours and dollars)",
                        row.goods.0 / 1e9,
                        row.goods.1 / 1e9,
                        row.services.0 / 1e9,
                        row.services.1 / 1e9,
                        row.profit / 1e9,
                    )
                }))
                .collect()
            }
            Err(error) => vec![format!("VALUE {period} BASKET refused: {error}")],
        };
        lines.extend(classes(period, live));
        lines.extend(public_accounts(period, receipts, live));
        (lines, trade)
    }

    fn bought(
        &mut self,
        open: &BasketOpen,
        receipts: &MaterialTickReceipts,
        live: &Session,
    ) -> Result<(BTreeMap<String, Bought>, Across), String> {
        let shown = |error: &dyn std::fmt::Debug| format!("{error:?}");
        let catalog = live.catalog();
        if self.at_home.is_none() {
            let mut definition = catalog.clone().into_definition();
            let abroad: BTreeSet<_> = definition
                .process_outputs
                .iter()
                .filter(|row| self.abroad.contains(&row.site_id))
                .map(|row| row.process_id)
                .collect();
            for row in &mut definition.labor_coefficients {
                if abroad.contains(&row.process_id) {
                    row.quantity_per_batch = 1;
                }
            }
            let at_home = MaterialCatalog::try_new(definition).map_err(|e| shown(&e))?;
            self.book = Some(opening_book(&at_home, &open.state)?);
            self.at_home = Some(at_home);
        }
        let (book, mut purses) = match self.whole.take() {
            Some(whole) => whole,
            None => (
                opening_book(catalog, &open.state)?,
                Purses::open(&open.state).map_err(|e| shown(&e))?,
            ),
        };
        let handling: Vec<_> = receipts
            .handling
            .iter()
            .map(|row| MerchantHandlingReceipt {
                used_hours: if self.abroad.contains(&row.site_id) {
                    0
                } else {
                    row.used_hours
                },
                ..row.clone()
            })
            .collect();
        let after = live.material().state();
        let fold = |catalog, book: &Book, handling| -> Result<FoldedPeriod, String> {
            let view = view(&open.state, after, receipts, handling);
            labor::fold_period(book, catalog, &view, Carry::Hours).map_err(|e| shown(&e))
        };
        let whole = fold(catalog, &book, &receipts.handling)?;
        let (Some(at_home), Some(home_book)) = (&self.at_home, &self.book) else {
            return Err("no second ledger".to_owned());
        };
        let part = fold(at_home, home_book, &handling)?;
        let paid = purses
            .follow(&receipts.money_transfers)
            .map_err(|e| shown(&e))?;
        let mut rows = BTreeMap::<String, Bought>::new();
        for (whole, part) in whole.handed.iter().zip(&part.handed) {
            let LaborNode::HouseholdStock {
                household, good, ..
            } = whole.to
            else {
                continue;
            };
            if !self
                .homes
                .contains(&FinalDemandPrincipalId::from_bytes(household.0))
            {
                continue;
            }
            let ordinal = whole.receipt.ordinal;
            let order = match whole.receipt.family {
                LaborReceiptFamily::LocalFulfillments => {
                    OutboundOrderId::LocalFinalDemand(receipts.local_fulfillments[ordinal].order_id)
                }
                LaborReceiptFamily::ServicePerformance => {
                    OutboundOrderId::Service(receipts.service_performance[ordinal].order_id)
                }
                family => return Err(format!("a hand-over of {family:?}")),
            };
            let mix = paid.get(&order).ok_or("a hand-over nothing paid for")?;
            let micro_hours = whole.basis.recorded_micro_hours;
            let split = labor::split_hours(micro_hours, mix).map_err(|e| shown(&e))?;
            let good = GoodId::from_bytes(good.0);
            let row = rows
                .entry(self.goods.get(&good).cloned().unwrap_or_default())
                .or_default();
            row.money += real(mix.total().map_err(|e| shown(&e))?) / 1e6;
            row.wages += real(mix.amount(Claim::Work)) / 1e6;
            row.hours += hours(micro_hours);
            row.through_wages += hours(split.work);
            row.abroad += hours(micro_hours) - hours(part.basis.recorded_micro_hours);
        }
        self.book = Some(part.closing);
        let across = self.across((&open.state, after), receipts, &whole);
        self.whole = Some((whole.closing, purses));
        Ok((rows, across))
    }
}

/// What went from one country to another in a period: the hours in the goods and the services and the money paid for
/// them, and the profit sent to owners.
#[derive(Default)]
struct Crossing {
    goods: (f64, f64),
    services: (f64, f64),
    profit: f64,
    /// The hours in the goods and the services, to the millionth.
    micro_hours: i128,
}
type Across = BTreeMap<(String, String), Crossing>;

/// The hours that came into each country in goods and services less those that went out, in millionths.
fn net_trade(across: &Across) -> BTreeMap<String, i128> {
    let mut net = BTreeMap::<String, i128>::new();
    for ((from, to), row) in across {
        *net.entry(from.clone()).or_default() -= row.micro_hours;
        *net.entry(to.clone()).or_default() += row.micro_hours;
    }
    net
}

/// The same country for each payer and owner as on the value page, including companies.
struct Places(BTreeMap<AccountId, String>);

impl Places {
    fn read(value: &ValueOpening) -> Self {
        Self(
            value
                .countries
                .iter()
                .map(|(&account, &location)| (account, value_lines::country_name(location)))
                .collect(),
        )
    }

    /// Two countries, or none where both accounts stand in one.
    fn pair(&self, from: AccountId, to: AccountId) -> Option<(String, String)> {
        let (from, to) = (self.0.get(&from)?, self.0.get(&to)?);
        (from != to).then(|| (from.clone(), to.clone()))
    }
}

impl Basket {
    fn across(
        &self,
        (before, after): (&MaterialCircuitState, &MaterialCircuitState),
        receipts: &MaterialTickReceipts,
        whole: &FoldedPeriod,
    ) -> Across {
        let lots: BTreeMap<_, _> = after.freight.iter().map(|lot| (lot.lot_id, lot)).collect();
        // A delivery is paid for as it arrives, periods after it was sent, so its money is read by its order.
        let deliveries: BTreeMap<_, _> = before
            .orders
            .iter()
            .chain(&after.orders)
            .map(|row| (row.order_id, (row.supplier_site_id, row.buyer_site_id)))
            .collect();
        let services: BTreeMap<_, _> = receipts
            .service_performance
            .iter()
            .map(|row| (row.order_id, (row.provider_site_id, row.buyer)))
            .collect();
        let mut across = Across::new();
        for row in &receipts.money_transfers {
            match (row.purpose, row.debit.location, row.credit.location) {
                (MoneyTransferPurpose::DeliverySettlement(order), _, _) => {
                    let paid = real(row.credit.delta.micro_units()) / 1e6;
                    let sides = match order {
                        OutboundOrderId::Delivery(id) => deliveries
                            .get(&id)
                            .map(|&(from, to)| (from, AccountId::Site(to), true)),
                        OutboundOrderId::Service(id) => {
                            services.get(&id).map(|&(from, to)| (from, to, false))
                        }
                        OutboundOrderId::LocalFinalDemand(_) => None,
                    };
                    let Some((from, to, goods)) = sides else {
                        continue;
                    };
                    if let Some(pair) = self.places.pair(AccountId::Site(from), to) {
                        let crossing = across.entry(pair).or_default();
                        if goods {
                            crossing.goods.1 += paid;
                        } else {
                            crossing.services.1 += paid;
                        }
                    }
                }
                (
                    MoneyTransferPurpose::Cash(CashTransferPurpose::OwnershipDistribution),
                    MoneyLocation::Cash(from),
                    MoneyLocation::Cash(to),
                ) => {
                    if let Some(pair) = self.places.pair(from, to) {
                        across.entry(pair).or_default().profit +=
                            real(row.credit.delta.micro_units()) / 1e6;
                    }
                }
                _ => {}
            }
        }
        for row in &whole.handed {
            let held = hours(row.basis.recorded_micro_hours);
            let ordinal = row.receipt.ordinal;
            match row.receipt.family {
                LaborReceiptFamily::Dispatches => {
                    let sent = &receipts.dispatches[ordinal];
                    let Some(lot) = lots.get(&sent.lot_id) else {
                        continue;
                    };
                    if let Some(pair) = self.places.pair(
                        AccountId::Site(lot.source_site_id),
                        AccountId::Site(lot.destination_site_id),
                    ) {
                        let crossing = across.entry(pair).or_default();
                        crossing.goods.0 += held;
                        crossing.micro_hours += row.basis.recorded_micro_hours.cast_signed();
                    }
                }
                LaborReceiptFamily::ServicePerformance => {
                    let done = &receipts.service_performance[ordinal];
                    if let Some(pair) = self
                        .places
                        .pair(AccountId::Site(done.provider_site_id), done.buyer)
                    {
                        let crossing = across.entry(pair).or_default();
                        crossing.services.0 += held;
                        crossing.micro_hours += row.basis.recorded_micro_hours.cast_signed();
                    }
                }
                _ => {}
            }
        }
        across
    }
}

fn view<'a>(
    before: &'a MaterialCircuitState,
    after: &'a MaterialCircuitState,
    receipts: &'a MaterialTickReceipts,
    handling: &'a [MerchantHandlingReceipt],
) -> PeriodView<'a> {
    PeriodView {
        period: before.period,
        before,
        after,
        receipts: ReceiptView {
            aid: &receipts.aid,
            collections: &receipts.collections,
            agency: &[],
            installation: &receipts.installation,
            equipment_wear: &receipts.equipment_wear,
            maintenance: receipts.maintenance.as_ref(),
            production: &receipts.production,
            adjustments: &receipts.adjustments,
            dispatches: &receipts.dispatches,
            losses: &receipts.losses,
            arrivals: &receipts.arrivals,
            handling,
            local_fulfillments: &receipts.local_fulfillments,
            local_transfers: &receipts.local_transfers,
            procurement: &receipts.procurement,
            service_outputs: &receipts.service_outputs,
            service_performance: &receipts.service_performance,
            household_services: &receipts.household_services,
            household_wants: &receipts.household_wants,
            household_consumption: &receipts.household_consumption,
            common_harvests: receipts.common_harvests.clone(),
        },
    }
}

/// The two classes of the counties that sell their labour: persons, hours, pay, and what the pay brought back.
fn classes(period: u64, live: &Session) -> Vec<String> {
    let graph = live.graph_session().graph();
    let mut sums = [[0.0_f64; 4]; 2];
    for class in graph.hyperedges("CLASS") {
        let relation = graph
            .hyperedge_attribute(class, "class/relation")
            .unwrap_or(-1.0);
        let row = if relation.to_bits() == 0.0_f64.to_bits() {
            &mut sums[0]
        } else if relation.to_bits() == 1.0_f64.to_bits() {
            &mut sums[1]
        } else {
            continue;
        };
        for member in graph.members_of(class).unwrap_or_default() {
            let read = |field| {
                graph
                    .membership_attribute(class, member, field)
                    .unwrap_or(0.0)
            };
            row[0] += read("class/persons");
            row[1] += read("class/hours");
            row[2] += graph
                .membership_attribute_currency(class, member, "class/income")
                .map_or(0.0, |amount| real(amount.micro_units()) / 1e6);
            row[3] += read("class/hours-commanded");
        }
    }
    ["proletariat", "labour_aristocracy"]
        .iter()
        .zip(sums)
        .map(|(name, [persons, given, pay, commanded])| {
            format!(
                "VALUE {period} CLASS {name}: persons {:.3} million; gave {:.4}, pay {:.3} thousand million dollars, which commands {:.4} over the world (thousand million hours)",
                persons / 1e6,
                given / 1e9,
                pay / 1e9,
                commanded / 1e9,
            )
        })
        .collect()
}

/// Each region's public accounts: what they hold after the close, took in taxes, were asked for and paid.
fn public_accounts(period: u64, receipts: &MaterialTickReceipts, live: &Session) -> Vec<String> {
    let economy = economy_health::economy(live.material().state());
    let mut places = BTreeMap::new();
    let mut sums = BTreeMap::<String, [f64; 5]>::new();
    for row in &economy.financial.locations {
        let (AccountId::Public(account), EconomicLocation::Foreign(region)) =
            (row.account, row.location)
        else {
            continue;
        };
        places.insert(account, region.as_str().to_owned());
        let held = economy
            .book
            .cash(row.account)
            .map_or(0.0, |cash| real(cash.micro_units()));
        let row = sums.entry(region.as_str().to_owned()).or_default();
        row[0] += held;
        if held < 1e12 {
            row[4] += 1.0;
        }
    }
    for row in &receipts.taxes {
        if let Some(place) = places.get(&row.public_recipient) {
            sums.entry(place.clone()).or_default()[1] += real(row.collected.micro_units());
        }
    }
    for row in &receipts.public_budgets {
        if let Some(place) = places.get(&row.public_account) {
            let sums = sums.entry(place.clone()).or_default();
            sums[2] += real(row.requested.micro_units());
            sums[3] += real(row.paid.micro_units());
        }
    }
    sums.into_iter()
        .map(|(place, [held, taxes, asked, paid, dry])| {
            format!(
                "VALUE {period} PUBLIC {place}: holds {:.3}, took {:.3} in taxes, was asked for {:.3} and paid {:.3} (thousand million dollars); accounts under a million dollars {dry:.0}",
                held / 1e15,
                taxes / 1e15,
                asked / 1e15,
                paid / 1e15,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{net_trade, Across, Crossing, Places};
    use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart, UsDependency};
    use babylon_material_circuit::{AccountId, CompanyId, FinalDemandPrincipalId, SiteId};
    use babylon_persistence::national_economy::ValueOpening;
    use std::collections::BTreeMap;

    fn places(countries: BTreeMap<AccountId, Option<EconomicLocation>>) -> Places {
        Places::read(&ValueOpening {
            countries,
            trades: Vec::new(),
            holders: BTreeMap::new(),
            people: BTreeMap::new(),
        })
    }

    #[test]
    fn a_company_paying_a_foreign_owner_crosses_the_border_once() {
        let site = AccountId::Site(SiteId::from_bytes([1; 32]));
        let company = AccountId::Company(CompanyId::from_bytes([2; 32]));
        let owner = AccountId::Household(FinalDemandPrincipalId::from_bytes([3; 32]));
        let mexico = EconomicLocation::Foreign(ForeignCounterpart::Mexico);
        let table = places(BTreeMap::from([
            (site, None),
            (company, None),
            (owner, Some(mexico)),
        ]));
        assert_eq!(table.pair(site, company), None);
        assert_eq!(
            table.pair(company, owner),
            Some(("united_states".to_owned(), "mexico".to_owned()))
        );
    }

    #[test]
    fn two_dependencies_keep_separate_trade_balances() {
        let site = |key| AccountId::Site(SiteId::from_bytes([key; 32]));
        let dependency = |id| Some(EconomicLocation::Dependency(id));
        let table = places(BTreeMap::from([
            (site(1), None),
            (site(2), dependency(UsDependency::Guam)),
            (site(3), dependency(UsDependency::PuertoRico)),
        ]));
        let mut across = Across::new();
        for (from, to, micro_hours) in [(1, 2, 11), (3, 1, 7)] {
            let pair = table
                .pair(site(from), site(to))
                .expect("the delivery crosses a border");
            across.insert(
                pair,
                Crossing {
                    micro_hours,
                    ..Crossing::default()
                },
            );
        }
        let trade = net_trade(&across);
        assert_eq!(trade["dependency:316"], 11);
        assert_eq!(trade["dependency:630"], -7);
        assert_eq!(trade["united_states"], -4);
        assert_eq!(trade.values().sum::<i128>(), 0);
    }
}
