//! The household account of the first periods (PER-370), read after each close and never asserted: what the
//! counties' households were paid by source, what they put into goods and into services, how much of it was
//! above the sellers' posted prices, and what they asked of the service providers of each trade against what
//! they were admitted. Every figure is the engine's own: the postings of the step's money transfers, the book
//! at the open and after the step, the market clearing receipts and the service performance receipts. Whole
//! numbers: money is summed as `i128` micros and printed in thousand millions of dollars with three decimals,
//! rounded toward zero; ordered maps only.
use super::country_bench::BenchPeriod;
use super::economy_health;
use super::first_periods::Facts;
use super::money_circuit;
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, FinalDemandPrincipalId, GoodId, MarketMoment,
    MaterialCircuitState, MoneyLocation, MoneyTransferPurpose, OutboundOrderId, SiteId, UnitId,
};
use babylon_persistence::economic_catalog::EconomicOpening;
use std::collections::{BTreeMap, BTreeSet};

type Product = (SiteId, GoodId, UnitId);

/// What is read of the opening once.
pub struct AccountFacts {
    /// The counties' household accounts, and whether a member of each is employed at the opening.
    earner: BTreeMap<FinalDemandPrincipalId, bool>,
    labels: BTreeMap<(GoodId, UnitId), String>,
}

impl AccountFacts {
    /// Reads the opening: the counties' household accounts and the products' names.
    pub fn read(opening: &EconomicOpening) -> Self {
        let mut employed: BTreeMap<FinalDemandPrincipalId, u64> = BTreeMap::new();
        for member in opening.staffing.iter().flat_map(|pool| &pool.members) {
            *employed.entry(member.member.household_id()).or_default() += member.employed;
        }
        let earner = opening
            .households
            .iter()
            .filter(|h| economy_health::scope(&h.location.to_string()) == "domestic")
            .map(|h| {
                (
                    h.principal_id,
                    employed.get(&h.principal_id).copied().unwrap_or(0) > 0,
                )
            })
            .collect();
        let labels = opening
            .commodity_labels
            .iter()
            .map(|label| ((label.good_id, label.unit_id), label.key.clone()))
            .collect();
        Self { earner, labels }
    }
}

/// What is read of the state at the open of a period, before the step.
pub struct AccountOpen {
    cash: BTreeMap<FinalDemandPrincipalId, i128>,
    prices: BTreeMap<Product, i128>,
}

fn household_cash(state: &MaterialCircuitState) -> BTreeMap<FinalDemandPrincipalId, i128> {
    economy_health::economy(state)
        .book
        .snapshot()
        .accounts
        .iter()
        .filter_map(|account| match account.id {
            AccountId::Household(principal) => Some((principal, account.cash.micro_units())),
            _ => None,
        })
        .collect()
}

impl AccountOpen {
    /// Reads the state at the open of its period.
    pub fn read(state: &MaterialCircuitState) -> Self {
        let prices = economy_health::economy(state)
            .recurring
            .iter()
            .flat_map(|recurring| recurring.offers.iter())
            .map(|offer| {
                (
                    (offer.site_id, offer.good_id, offer.unit_id),
                    offer.unit_price.micro_units(),
                )
            })
            .collect();
        Self {
            cash: household_cash(state),
            prices,
        }
    }
}

/// What the print keeps from one close to the next.
#[derive(Default)]
pub struct AccountCarried {
    /// The household accounts a payout to owners has reached in a closed period.
    owners: BTreeSet<FinalDemandPrincipalId>,
    /// The posted prices at the open of the first period read.
    base: BTreeMap<Product, i128>,
}

/// One kind of household's money of a period, in micros.
#[derive(Clone, Copy, Default)]
struct Money {
    accounts: u64,
    open: i128,
    close: i128,
    wages: i128,
    payouts: i128,
    public: i128,
    taxes: i128,
    other: i128,
    goods: i128,
    services: i128,
}

const KINDS: [&str; 4] = [
    "owners with an earner",
    "owners with no earner",
    "other households with an earner",
    "other households with no earner",
];

fn income(
    facts: &AccountFacts,
    open: &AccountOpen,
    stepped: &BenchPeriod,
    after: &MaterialCircuitState,
    carried: &mut AccountCarried,
) -> [Money; 4] {
    let transfers = &stepped.receipts.money_transfers;
    for transfer in transfers {
        if transfer.purpose
            != MoneyTransferPurpose::Cash(CashTransferPurpose::OwnershipDistribution)
        {
            continue;
        }
        for posting in [&transfer.debit, &transfer.credit] {
            if let MoneyLocation::Cash(AccountId::Household(principal)) = posting.location {
                if posting.delta.micro_units() > 0 && facts.earner.contains_key(&principal) {
                    carried.owners.insert(principal);
                }
            }
        }
    }
    let kind = |principal: &FinalDemandPrincipalId| {
        facts.earner.get(principal).map(|earner| {
            usize::from(!carried.owners.contains(principal)) * 2 + usize::from(!*earner)
        })
    };
    let mut sums = [Money::default(); 4];
    let close = household_cash(after);
    for principal in facts.earner.keys() {
        let Some(index) = kind(principal) else {
            continue;
        };
        sums[index].accounts += 1;
        sums[index].open += open.cash.get(principal).copied().unwrap_or(0);
        sums[index].close += close.get(principal).copied().unwrap_or(0);
    }
    for transfer in transfers {
        for posting in [&transfer.debit, &transfer.credit] {
            let MoneyLocation::Cash(AccountId::Household(principal)) = posting.location else {
                continue;
            };
            let Some(index) = kind(&principal) else {
                continue;
            };
            let entry = &mut sums[index];
            let delta = posting.delta.micro_units();
            match transfer.purpose {
                MoneyTransferPurpose::PurchaseReservation(order)
                | MoneyTransferPurpose::DeliverySettlement(order)
                | MoneyTransferPurpose::PurchaseRefund(order) => {
                    if matches!(order, OutboundOrderId::Service(_)) {
                        entry.services -= delta;
                    } else {
                        entry.goods -= delta;
                    }
                }
                MoneyTransferPurpose::Cash(CashTransferPurpose::Tax) => entry.taxes -= delta,
                MoneyTransferPurpose::Cash(CashTransferPurpose::PublicTransfer) => {
                    entry.public += delta;
                }
                MoneyTransferPurpose::Cash(CashTransferPurpose::OwnershipDistribution) => {
                    entry.payouts += delta;
                }
                MoneyTransferPurpose::Cash(_) => entry.other += delta,
                _ => entry.wages += delta,
            }
        }
    }
    sums
}

fn income_lines(period: u64, sums: &[Money; 4]) -> Vec<String> {
    let bn = money_circuit::bn;
    KINDS
        .iter()
        .zip(sums)
        .map(|(name, m)| {
            format!(
                "HOUSEHOLD-ACCOUNT {period} INCOME {name}: {} accounts; cash at the open {}; wages {}, payouts to owners {}, public transfers {}, other transfers {}, taxes paid {}; put into goods {} and services {} (less what came back); cash after the close {}",
                m.accounts,
                bn(m.open),
                bn(m.wages),
                bn(m.payouts),
                bn(m.public),
                bn(m.other),
                bn(m.taxes),
                bn(m.goods),
                bn(m.services),
                bn(m.close),
            )
        })
        .collect()
}

/// The short household goods markets of one product at the counties' sellers, in micros at the quotes.
#[derive(Clone, Copy, Default)]
struct Short {
    markets: u64,
    above_quote: u64,
    sold: i128,
    above: i128,
    unmet: i128,
}

fn goods_lines(
    first: &Facts,
    facts: &AccountFacts,
    stepped: &BenchPeriod,
    put_in: i128,
) -> Vec<String> {
    let bn = money_circuit::bn;
    let period = stepped.period;
    let mut rows: BTreeMap<String, Short> = BTreeMap::new();
    let mut all = Short::default();
    for row in &stepped.market_clearings {
        if row.moment != MarketMoment::HouseholdGoods || first.trade(row.site_id).is_none() {
            continue;
        }
        let (quote, price) = (
            row.quote_price.micro_units(),
            row.clearing_price.micro_units(),
        );
        let name = facts
            .labels
            .get(&(row.good_id, row.unit_id))
            .map_or("?", String::as_str);
        for entry in [rows.entry(name.to_owned()).or_default(), &mut all] {
            entry.markets += 1;
            entry.above_quote += u64::from(price > quote);
            entry.sold += i128::from(row.sold_quantity) * quote;
            entry.above += i128::from(row.sold_quantity) * (price - quote);
            entry.unmet += i128::from(row.demand_at_quote.saturating_sub(row.supply)) * quote;
        }
    }
    let mut lines = vec![format!(
        "HOUSEHOLD-ACCOUNT {period} GOODS all: the counties' households put into goods {}; of it paid above the quotes at the counties' short markets {}, the rest {}",
        bn(put_in),
        bn(all.above),
        bn(put_in - all.above),
    )];
    rows.insert("every product".to_owned(), all);
    for (name, s) in rows {
        lines.push(format!(
            "HOUSEHOLD-ACCOUNT {period} GOODS SHORT {name}: {} short markets at the counties' sellers, {} priced above the quote; sold at the quotes {}, paid above the quotes {}, asked at the quotes and not on offer {}",
            s.markets,
            s.above_quote,
            bn(s.sold),
            bn(s.above),
            bn(s.unmet),
        ));
    }
    lines
}

/// What the counties' households asked of one trade's providers, and the providers' own market rows, in micros.
#[derive(Clone, Copy, Default)]
struct Trade {
    asked: i128,
    admitted: i128,
    paid: i128,
    above: i128,
    priced_out: i128,
    rationed: i128,
    elsewhere: i128,
    asked_base: i128,
    admitted_base: i128,
    /// The providers' rows: every buyer's ask, what was admitted and performed, the capacity and the plan.
    row_asked: i128,
    row_admitted: i128,
    row_performed: i128,
    row_capacity: i128,
    row_plan: i128,
}

fn service_sums(
    first: &Facts,
    facts: &AccountFacts,
    open: &AccountOpen,
    stepped: &BenchPeriod,
    carried: &AccountCarried,
) -> BTreeMap<(String, bool), Trade> {
    let value = |quantity: u64, price: i128| i128::from(quantity) * price;
    // A short service market's price over its quote: above it, or at it.
    let short: BTreeMap<Product, bool> = stepped
        .market_clearings
        .iter()
        .filter(|row| {
            matches!(
                row.moment,
                MarketMoment::LocalService | MarketMoment::Utility
            )
        })
        .map(|row| {
            (
                (row.site_id, row.good_id, row.unit_id),
                row.clearing_price > row.quote_price,
            )
        })
        .collect();
    let mut sums: BTreeMap<(String, bool), Trade> = BTreeMap::new();
    for row in &stepped.receipts.service_performance {
        let AccountId::Household(principal) = row.buyer else {
            continue;
        };
        let Some(trade) = first.trade(row.provider_site_id) else {
            continue;
        };
        if !facts.earner.contains_key(&principal) {
            continue;
        }
        let key = (row.provider_site_id, row.good_id, row.unit_id);
        let paid = row.unit_price.micro_units();
        let quote = open.prices.get(&key).copied().unwrap_or(paid);
        let base = carried.base.get(&key).copied().unwrap_or(quote);
        let entry = sums
            .entry((trade.to_owned(), first.is_public(row.provider_site_id)))
            .or_default();
        entry.asked += value(row.requested_quantity, quote);
        entry.admitted += value(row.admitted_quantity, quote);
        entry.paid += value(row.performed_quantity, paid);
        entry.above += value(row.performed_quantity, paid - quote);
        entry.asked_base += value(row.requested_quantity, base);
        entry.admitted_base += value(row.admitted_quantity, base);
        let unmet = value(
            row.requested_quantity.saturating_sub(row.admitted_quantity),
            quote,
        );
        match short.get(&key) {
            Some(true) => entry.priced_out += unmet,
            Some(false) => entry.rationed += unmet,
            None => entry.elsewhere += unmet,
        }
    }
    for row in &stepped.receipts.service_markets {
        let Some(trade) = first.trade(row.site_id) else {
            continue;
        };
        let entry = sums
            .entry((trade.to_owned(), first.is_public(row.site_id)))
            .or_default();
        let price = row.old_price.micro_units();
        entry.row_asked += value(row.requested_quantity, price);
        entry.row_admitted += value(row.admitted_quantity, price);
        entry.row_performed += value(row.performed_quantity, price);
        entry.row_capacity += value(row.available_capacity, price);
        entry.row_plan += value(row.planned_quantity, price);
    }
    sums
}

fn service_lines(period: u64, sums: &BTreeMap<(String, bool), Trade>) -> Vec<String> {
    let bn = money_circuit::bn;
    sums.iter()
        .map(|((trade, public), s)| {
            format!(
                "HOUSEHOLD-ACCOUNT {period} SERVICES {trade} {}: the counties' households asked at the quotes {}, were admitted {}, paid for what was performed {}, of it above the quotes {}; asked and not admitted {} at a short market priced above its quote, {} at a short market at its quote, {} at no short market; at the first period's quotes asked {} and admitted {}; the providers' rows at their quotes: asked by every buyer {}, admitted {}, performed {}, the capacity allowed {}, planned for the next period {}",
                if *public { "public" } else { "private" },
                bn(s.asked),
                bn(s.admitted),
                bn(s.paid),
                bn(s.above),
                bn(s.priced_out),
                bn(s.rationed),
                bn(s.elsewhere),
                bn(s.asked_base),
                bn(s.admitted_base),
                bn(s.row_asked),
                bn(s.row_admitted),
                bn(s.row_performed),
                bn(s.row_capacity),
                bn(s.row_plan),
            )
        })
        .collect()
}

/// The lines of one close. `open` is the state before the step, `after` the state after it.
pub fn close(
    facts: (&Facts, &AccountFacts),
    open: &AccountOpen,
    stepped: &BenchPeriod,
    after: &MaterialCircuitState,
    carried: &mut AccountCarried,
) -> Vec<String> {
    let (first, account) = facts;
    if carried.base.is_empty() {
        carried.base.clone_from(&open.prices);
    }
    let sums = income(account, open, stepped, after, carried);
    let mut lines = income_lines(stepped.period, &sums);
    let put_in = sums.iter().map(|m| m.goods).sum();
    lines.extend(goods_lines(first, account, stepped, put_in));
    lines.extend(service_lines(
        stepped.period,
        &service_sums(first, account, open, stepped, carried),
    ));
    lines
}

/// The text of the new lines for a reader of the print.
pub fn header() -> String {
    "HOUSEHOLD-ACCOUNT lines (PER-370), printed after each close's capacity account and never asserted. Money is in thousand millions of dollars, rounded toward zero. INCOME k gives the counties' household accounts in four kinds: an owner is an account a payout to owners has reached in this or an earlier period, and an account has an earner when a member of it is employed at the opening. Each kind's money at the open and after the close is the book's; wages are the payroll postings, payouts, public transfers, taxes and other transfers the cash transfers by purpose, and what it put into goods and services its purchase postings less what came back. GOODS k sets what they put into goods against what the short household goods markets at the counties' sellers were paid above their quotes (sold units times the market's price less the quote), and GOODS SHORT k gives those markets by product: how many, how many priced above the quote, what they sold at the quotes, what was paid above them, and the demand at the quote the supply did not cover. SERVICES k reads, for the providers of each trade, the service performance rows whose buyer is a county household: what was asked and admitted at the quote the provider posted at the open (a want is asked as far as the household's money reached at the quote), what was paid at the price of the row for what was performed and how much of it is above the quote, and the ask not admitted by the provider's market of the period (short and priced above its quote, short at its quote, or not short); the same ask and admission at the quotes of the first period read; and the providers' own market rows (every buyer) at their quotes, with the quantity each plans for the next period.".to_owned()
}
