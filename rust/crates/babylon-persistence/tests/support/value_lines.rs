//! Value against price and imperial rent as each period closes (ADR461), as lines of print for a play of the game:
//! the world's rate by the ledger's definition and by Kliman and Freeman's, and each country's and each trade's hours
//! and money. Printing rounds; the accounts do not.
use super::country_bench::BenchPeriod;
use super::economy_health;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::{AccountId, FinalDemandPrincipalId, MaterialCircuitState, SiteId};
use babylon_persistence::economic_catalog::EconomicOpening;
use babylon_persistence::national_economy::ValueOpening;
use babylon_persistence::ProductionValueAgainstPrice;
use babylon_tick::labour_access;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::value_accounts::{self, ValueAgainstPricePage, ValueReceipts};
use babylon_tick::value_price::{LabourAndMoney, LabourGain};
use std::collections::{BTreeMap, BTreeSet};

/// What the lines know of the opening.
pub struct ValueFacts {
    opening: ValueOpening,
    sites: BTreeMap<SiteId, (EconomicLocation, EconomicFunction)>,
    homes: BTreeMap<FinalDemandPrincipalId, EconomicLocation>,
}

/// What Kliman and Freeman's rate carries from period to period: the rate, and the hours that all the stock and
/// machines held at their cost stood for when they were bought.
#[derive(Default)]
pub struct ValueCarried {
    rate: Option<f64>,
    held_hours: f64,
    held_money: f64,
    /// The hours that came into each country in goods and services this period less those that went out.
    pub trade: BTreeMap<String, i128>,
}

/// One place's or one trade's sums.
#[derive(Clone, Copy, Default)]
struct Sums {
    making: f64,
    unpaid: f64,
    clock: f64,
    money: f64,
    wages: f64,
}

/// The value and trade tables use the same key, including one per dependency.
pub(super) fn country_name(location: Option<EconomicLocation>) -> String {
    location.map_or_else(|| "united_states".to_owned(), place)
}

fn place(location: EconomicLocation) -> String {
    match location {
        EconomicLocation::County(_) => "united_states".to_owned(),
        EconomicLocation::Dependency(_) => location.to_string(),
        EconomicLocation::Foreign(region) => region.as_str().to_owned(),
    }
}

#[allow(
    clippy::cast_precision_loss,
    reason = "a printed figure keeps six digits, and a double holds fifteen"
)]
fn real(value: i128) -> f64 {
    value as f64
}

fn hours_of(member: &LabourAndMoney) -> f64 {
    real(i128::from(member.micro_hours)) / 1e6
}

impl ValueFacts {
    /// Whether the accounts take the workplace: its trade sells something for a price.
    fn sells(&self, site: SiteId) -> bool {
        self.opening
            .trades
            .iter()
            .any(|trade| trade.making_bps.is_some() && trade.sites.contains(&site))
    }

    pub fn read(opening: &EconomicOpening, value: ValueOpening) -> Self {
        Self {
            opening: value,
            sites: opening
                .sites
                .iter()
                .map(|site| (site.site_id, (site.location, site.function)))
                .collect(),
            homes: opening
                .households
                .iter()
                .map(|home| (home.principal_id, home.location))
                .collect(),
        }
    }

    /// The lines of one close.
    pub fn close(
        &self,
        stepped: &BenchPeriod,
        state: &MaterialCircuitState,
        carried: &mut ValueCarried,
        live: &MaterialReplaySession<HypergraphStore>,
    ) -> Vec<String> {
        let period = stepped.period;
        let receipts = ValueReceipts {
            labor_use: &stepped.receipts.member_labor_use,
            wages: &stepped.receipts.wage_accruals,
            income: &stepped.receipts.income,
            household_time: &stepped.receipts.household_time,
        };
        let page = match value_accounts::read(&receipts, &self.opening.trades) {
            Ok(page) => page,
            Err(error) => return vec![format!("VALUE {period}: refused: {error:?}")],
        };
        let Some(melt) = page.melt else {
            return vec![format!("VALUE {period}: no rate")];
        };
        let rate = real(melt.money_micros.cast_signed())
            / 1e6
            / (real(i128::from(melt.micro_hours)) / 1e6);
        let (places, trades) = self.sums(&page, stepped);
        let paid_hours: f64 = places.values().map(|sums| sums.making).sum();
        let mut lines = vec![self.rates(stepped, state, carried, rate, paid_hours, &page)];
        let hours = bought_and_given(live);
        for (name, sums) in &places {
            let (given, bought) = hours.get(name).copied().unwrap_or_default();
            lines.push(format!(
                "VALUE {period} PLACE {name}: made {:.3}, unpaid {:.3}, on the clock {:.3}, money stands for {:.3}, gets less gives {:.3}; wages stand for {:.3}, pay bought {:.3} of {:.3} given, rent {:.3}; idle or in a trade that takes {:.3}, workplaces beyond wages {:.3}, wages beyond what they bought {:.3}, left over {:.0} hours (thousand million hours)",
                sums.making / 1e9,
                sums.unpaid / 1e9,
                sums.clock / 1e9,
                sums.money / rate / 1e9,
                (sums.money / rate - sums.making - sums.unpaid) / 1e9,
                sums.wages / rate / 1e9,
                bought / 1e9,
                given / 1e9,
                (bought - given) / 1e9,
                (sums.clock - sums.making) / 1e9,
                (sums.money - sums.wages) / rate / 1e9,
                (sums.wages / rate - bought) / 1e9,
                (sums.money / rate - sums.making - sums.unpaid)
                    - ((bought - given) - sums.unpaid
                        + (sums.clock - sums.making)
                        + (sums.money - sums.wages) / rate
                        + (sums.wages / rate - bought)),
            ));
        }
        lines.extend(self.gains(stepped, &carried.trade, live));
        for (name, sums) in &trades {
            lines.push(format!(
                "VALUE {period} TRADE {name}: made {:.3}, money stands for {:.3}, gets less gives {:.3} (thousand million hours)",
                sums.making / 1e9,
                sums.money / rate / 1e9,
                (sums.money / rate - sums.making) / 1e9,
            ));
        }
        lines
    }

    /// Each country's gain in its three parts, from the rows the client gets and the hours in what crossed borders.
    /// The parts are not measured alike: profit is money at the world's average, trade is hours in goods.
    fn gains(
        &self,
        stepped: &BenchPeriod,
        trade: &BTreeMap<String, i128>,
        live: &MaterialReplaySession<HypergraphStore>,
    ) -> Vec<String> {
        let period = stepped.period;
        let rows = match ProductionValueAgainstPrice::read(&stepped.receipts, &self.opening) {
            Ok(rows) => rows,
            Err(error) => return vec![format!("VALUE {period} GAIN refused: {error:?}")],
        };
        let (Some(melt), Some(worlds)) = (rows.melt(), rows.worlds(&broken_away(live))) else {
            return Vec::new();
        };
        let worlds: BTreeMap<_, _> = worlds.into_iter().collect();
        rows.places
            .iter()
            .filter_map(|row| {
                let name = country_name(row.place);
                let crossed = trade.get(&name).copied().unwrap_or_default();
                let own = row.labour_and_money()?;
                let gain =
                    LabourGain::of(&own, row.profit_from_abroad_micro_units, crossed, &melt)?;
                Some(format!(
                    "VALUE {period} GAIN {name} ({}): profit from abroad {:.4}, trade {:.4}, the rest {:.4}, together {:.4} (thousand million hours)",
                    worlds.get(&row.place).map_or_else(|| "held by the US".to_owned(), |world| format!("{world:?}")),
                    real(gain.profit_from_abroad) / 1e15,
                    real(gain.trade) / 1e15,
                    real(gain.rest) / 1e15,
                    real(gain.whole()?) / 1e15,
                ))
            })
            .collect()
    }

    fn sums(
        &self,
        page: &ValueAgainstPricePage,
        stepped: &BenchPeriod,
    ) -> (BTreeMap<String, Sums>, BTreeMap<String, Sums>) {
        let mut places = BTreeMap::<String, Sums>::new();
        let mut trades = BTreeMap::<String, Sums>::new();
        let money = |member: &LabourAndMoney| real(member.money_micros) / 1e6;
        for (site, member) in &page.workplaces {
            let (location, function) = self.sites[site];
            for sums in [
                places.entry(place(location)).or_default(),
                trades.entry(format!("{function:?}")).or_default(),
            ] {
                sums.making += hours_of(member);
                sums.money += money(member);
            }
        }
        for (home, member) in &page.homes {
            if let Some(location) = self.homes.get(home) {
                places.entry(place(*location)).or_default().unpaid += hours_of(member);
            }
        }
        for row in &stepped.receipts.member_labor_use {
            if let Some((location, _)) = self.sites.get(&row.site_id) {
                places.entry(place(*location)).or_default().clock +=
                    real(i128::from(row.attended_hours));
            }
        }
        for row in &stepped.receipts.wage_accruals {
            if let AccountId::Site(site) = row.employer {
                if let Some((location, _)) = self.sites.get(&site) {
                    places.entry(place(*location)).or_default().wages +=
                        real(row.amount.micro_units()) / 1e6;
                }
            }
        }
        (places, trades)
    }

    /// Both rates of the period. Kliman and Freeman's: all that was sold, over the hours of the inputs used up, each
    /// at the rate of the period it was bought in, and the hours worked. What is held is one pool, so what leaves it
    /// takes the pool's average age.
    fn rates(
        &self,
        stepped: &BenchPeriod,
        state: &MaterialCircuitState,
        carried: &mut ValueCarried,
        rate: f64,
        paid_hours: f64,
        page: &ValueAgainstPricePage,
    ) -> String {
        let mut sales = 0.0;
        let mut new_money = 0.0;
        for row in &stepped.receipts.income {
            if let AccountId::Site(site) = row.account {
                if self.sells(site) {
                    sales += real(row.statement.sales.micro_units()) / 1e6;
                }
            }
        }
        for member in page.workplaces.values() {
            new_money += real(member.money_micros) / 1e6;
        }
        let used = (sales - new_money).max(0.0);
        let hours: f64 = page
            .workplaces
            .values()
            .chain(page.homes.values())
            .map(hours_of)
            .sum();
        let costs = economy_health::economy(state).costs.snapshot();
        let held: f64 = costs
            .stocks
            .iter()
            .filter(|row| matches!(row.owner, AccountId::Site(_)))
            .map(|row| real(row.amount.micro_units()))
            .chain(
                costs
                    .freight
                    .iter()
                    .map(|row| real(row.amount.micro_units())),
            )
            .chain(
                costs
                    .equipment
                    .iter()
                    .map(|row| real(row.amount.micro_units())),
            )
            .sum::<f64>()
            / 1e6;
        let before = carried.rate.unwrap_or(rate);
        if carried.held_money <= 0.0 {
            carried.held_money = held;
            carried.held_hours = held / before;
        }
        let used_hours = used * carried.held_hours / carried.held_money.max(1.0);
        let theirs = sales / (used_hours + hours);
        let bought = held - (carried.held_money - used);
        carried.held_hours = (carried.held_hours - used_hours + bought / theirs).max(0.0);
        carried.held_money = held;
        carried.rate = Some(theirs);
        format!(
            "VALUE {} RATE: an hour stands for ${rate:.4} (new money over hours), ${theirs:.4} by Kliman and Freeman, {:+.2}%; over paid hours alone ${:.4}; sold {:.1}, used up {:.1}, new money {:.1}, held at cost {:.1} (thousand million dollars); hours making value {:.2}, unpaid at home {:.2} (thousand million)",
            stepped.period,
            (theirs / rate - 1.0) * 100.0,
            new_money / paid_hours,
            sales / 1e9,
            used / 1e9,
            new_money / 1e9,
            held / 1e9,
            paid_hours / 1e9,
            (hours - paid_hours) / 1e9,
        )
    }
}

/// The hours each country's workers gave for pay and the hours in what their pay bought, by place: the class bodies'
/// at home and each region's own abroad.
fn bought_and_given(live: &MaterialReplaySession<HypergraphStore>) -> BTreeMap<String, (f64, f64)> {
    let graph = live.graph_session().graph();
    let mut hours = BTreeMap::<String, (f64, f64)>::new();
    for node in graph.nodes("CLASS_BODY") {
        let read = |field: &str| graph.node_attribute(node, field).unwrap_or(0.0);
        let row = hours.entry("united_states".to_owned()).or_default();
        row.0 += read("class-body/hours-given");
        row.1 += read("class-body/hours-commanded");
    }
    for node in graph.nodes(labour_access::REGION) {
        let read = |field: &str| graph.node_attribute(node, field).unwrap_or(0.0);
        if let Some(region) = region_of(read("region/code")) {
            hours.insert(
                region.as_str().to_owned(),
                (
                    read(labour_access::HOURS_GIVEN),
                    read(labour_access::HOURS_BACK),
                ),
            );
        }
    }
    hours
}

fn region_of(code: f64) -> Option<ForeignCounterpart> {
    ForeignCounterpart::ALL
        .into_iter()
        .find(|region| f64::from(*region as u32).total_cmp(&code).is_eq())
}

/// The regions that their working people hold by now (`region/holder` 3, ADR392).
fn broken_away(live: &MaterialReplaySession<HypergraphStore>) -> BTreeSet<ForeignCounterpart> {
    let graph = live.graph_session().graph();
    graph
        .nodes(labour_access::REGION)
        .into_iter()
        .filter(|node| {
            graph
                .node_attribute(*node, labour_access::HOLDER)
                .is_ok_and(|holder| holder > 2.0)
        })
        .filter_map(|node| region_of(graph.node_attribute(node, "region/code").ok()?))
        .collect()
}
