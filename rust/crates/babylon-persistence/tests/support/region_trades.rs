//! Every region's people at work, machines and sales by trade at a close (ADR463), so a rule's cost can be read where
//! it falls. Printed after each close and never asserted. `REGION k place|trade|owner`: the people at work at the
//! close, those hired and let go; the machines installed, wanted, paid for and ordered; the batches planned and made;
//! and what was paid at delivery, in micros, by buyers of the same place, of another place abroad, of the counties and
//! of the public accounts. `REGION-MACHINES k buyer>maker`: the machines ordered at the close, by where the buyer and
//! the chosen maker stand. The counties are one place. `UNFILLED k`: the
//! openings the counties' workplaces have left at the close under the bound on hiring, after the moves between the
//! workplaces of a county, by trade and beside the people still looking in the same county.
//! `WAYNE k`: the people at work in Wayne's workplaces by trade, and the people living there who work or look for
//! work. `SERVICE-PRICES k`: by trade of the counties' providers, what was done, and the posted price and the direct cost
//! of a unit of it, each weighed by what was done, in micros.
use super::country_bench::BenchPeriod;
use super::economy_health;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, FinalDemandPrincipalId, MaterialCircuitState, MoneyLocation,
    MoneyTransferPurpose, OutboundOrderId, SiteId,
};
use babylon_persistence::economic_catalog::EconomicOpening;
use std::collections::{BTreeMap, BTreeSet};

const COUNTIES: &str = "counties";
const WAYNE: &str = "county:26163";

fn place(location: &str) -> String {
    match economy_health::scope(location) {
        "domestic" => COUNTIES.to_owned(),
        "foreign" => location.trim_start_matches("foreign:").to_owned(),
        other => other.to_owned(),
    }
}

/// Where each workplace and household stands, and each workplace's trade and owner.
pub struct RegionFacts {
    sites: BTreeMap<SiteId, (String, String, bool)>,
    counties: BTreeMap<SiteId, String>,
    households: BTreeMap<FinalDemandPrincipalId, String>,
}

#[derive(Default)]
struct Row {
    at_work: u64,
    hires: u64,
    let_go: u64,
    installed: u64,
    wanted: u64,
    paid_for: u64,
    ordered: u64,
    planned: u128,
    made: u128,
    /// Paid at delivery by buyers of the same place, of another place abroad, of the counties, public accounts.
    sold: [i128; 4],
}

impl RegionFacts {
    pub fn read(opening: &EconomicOpening) -> Self {
        let public: BTreeSet<SiteId> = opening
            .institutions
            .ownership
            .iter()
            .filter(|claim| matches!(claim.beneficiary, AccountId::Public(_)))
            .map(|claim| claim.issuer_site_id)
            .collect();
        Self {
            sites: opening
                .sites
                .iter()
                .map(|site| {
                    let at = place(&site.location.to_string());
                    let trade = format!("{:?}", site.function);
                    (site.site_id, (at, trade, public.contains(&site.site_id)))
                })
                .collect(),
            counties: opening
                .sites
                .iter()
                .map(|site| (site.site_id, site.location.to_string()))
                .filter(|(_, at)| economy_health::scope(at) == "domestic")
                .collect(),
            households: opening
                .households
                .iter()
                .map(|home| (home.principal_id, place(&home.location.to_string())))
                .collect(),
        }
    }

    fn buyer(&self, account: AccountId) -> Option<&str> {
        match account {
            AccountId::Site(site) => self.sites.get(&site).map(|(at, _, _)| at.as_str()),
            AccountId::Household(home) => self.households.get(&home).map(String::as_str),
            _ => None,
        }
    }

    /// Who buys on each open order.
    pub fn buyers(state: &MaterialCircuitState) -> BTreeMap<OutboundOrderId, AccountId> {
        economy_health::economy(state)
            .book
            .purchases()
            .map(|purchase| (purchase.order, purchase.buyer))
            .collect()
    }

    fn wayne(&self, stepped: &BenchPeriod) -> String {
        let mut trades: BTreeMap<&str, u64> = BTreeMap::new();
        let mut lives = [0_u64; 2];
        for row in &stepped.receipts.staffing_members {
            if self
                .counties
                .get(&row.site_id)
                .is_some_and(|at| at == WAYNE)
            {
                let (_, trade, _) = &self.sites[&row.site_id];
                *trades.entry(trade).or_default() += row.closing_employed;
            }
            if row.member.residence().to_string() == WAYNE {
                lives[0] += row.closing_employed;
                lives[1] += row.closing_reserve;
            }
        }
        format!(
            "WAYNE {}: at work there {}; living there, at work {} and looking {}; by trade: {}",
            stepped.period,
            trades.values().sum::<u64>(),
            lives[0],
            lives[1],
            trades
                .iter()
                .map(|(trade, people)| format!("{trade} {people}"))
                .collect::<Vec<_>>()
                .join("; ")
        )
    }

    fn service_prices(&self, stepped: &BenchPeriod) -> String {
        let mut trades: BTreeMap<&str, (i128, i128, i128)> = BTreeMap::new();
        for row in &stepped.receipts.service_markets {
            if !self.counties.contains_key(&row.site_id) {
                continue;
            }
            let (_, trade, _) = &self.sites[&row.site_id];
            let done = i128::from(row.performed_quantity);
            let sums = trades.entry(trade).or_default();
            sums.0 += done;
            sums.1 += done * row.old_price.micro_units();
            sums.2 += row.direct_cost.micro_units();
        }
        format!(
            "SERVICE-PRICES {}: {}",
            stepped.period,
            trades
                .iter()
                .map(|(trade, (done, paid, cost))| {
                    let each = (*done).max(1);
                    format!(
                        "{trade} done {done} price {} cost {}",
                        paid / each,
                        cost / each
                    )
                })
                .collect::<Vec<_>>()
                .join("; ")
        )
    }

    /// The openings the counties' workplaces have left after the people of their place moved between them.
    fn unfilled(&self, stepped: &BenchPeriod) -> Vec<String> {
        // Each pool's workplace, hours a person, hours staffed and people still looking on its list.
        let mut pools: BTreeMap<_, (SiteId, u64, u64, u64)> = BTreeMap::new();
        for row in &stepped.receipts.staffing_members {
            let pool =
                pools
                    .entry(row.pool_id)
                    .or_insert((row.site_id, row.hours_per_person, 0, 0));
            pool.2 += row.next_opening_hours;
            pool.3 += row.closing_reserve;
        }
        let mut allowed: BTreeMap<SiteId, u64> = BTreeMap::new();
        for row in &stepped.adjustments {
            match row {
                AdjustmentReceipt::HiringBound(bound) => {
                    *allowed.entry(bound.site_id).or_default() += bound.bound_hours;
                }
                AdjustmentReceipt::PlaceMove(moved) => {
                    if let Some(host) = pools.get_mut(&moved.host_pool) {
                        host.2 += moved.persons * host.1;
                    }
                    if let Some(from) = pools.get_mut(&moved.from_pool) {
                        from.3 -= moved.persons;
                    }
                }
                _ => {}
            }
        }
        let mut trades: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
        // By county: the openings left and the people still looking.
        let mut counties: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
        for (site, a_person, hours, looking) in pools.values() {
            let (Some(county), Some((_, trade, _))) =
                (self.counties.get(site), self.sites.get(site))
            else {
                continue;
            };
            let bound = allowed.get(site).copied().unwrap_or(*hours);
            let short = bound.saturating_sub(*hours) / (*a_person).max(1);
            let at = counties.entry(county).or_default();
            at.0 += short;
            at.1 += looking;
            if short > 0 {
                let sums = trades.entry(trade).or_default();
                sums.0 += 1;
                sums.1 += short;
            }
        }
        let count = |of: &dyn Fn(u64, u64) -> bool| {
            counties
                .values()
                .filter(|(openings, looking)| of(*openings, *looking))
                .fold((0_u64, 0_u64, 0_u64), |sums, (openings, looking)| {
                    (sums.0 + 1, sums.1 + openings, sums.2 + looking)
                })
        };
        let (empty, unmet, _) = count(&|openings, looking| openings > 0 && looking == 0);
        let (both, open, near) = count(&|openings, looking| openings > 0 && looking > 0);
        let (idle, _, waiting) = count(&|openings, looking| openings == 0 && looking > 0);
        vec![
            format!(
                "UNFILLED {} by trade, workplaces and openings left: {}",
                stepped.period,
                trades
                    .iter()
                    .map(|(trade, (sites, short))| format!("{trade} {sites} {short}"))
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
            format!(
                "UNFILLED {} by county: with openings and nobody looking {empty} ({unmet} openings); with openings and people looking {both} ({open} openings, {near} people); with people looking and no openings {idle} ({waiting} people)",
                stepped.period,
            ),
        ]
    }

    /// The lines of one close; `buyers` are those of the orders open before it.
    pub fn close(
        &self,
        stepped: &BenchPeriod,
        mut buyers: BTreeMap<OutboundOrderId, AccountId>,
    ) -> Vec<String> {
        let period = stepped.period;
        let receipts = &stepped.receipts;
        let mut rows: BTreeMap<&(String, String, bool), Row> = BTreeMap::new();
        for row in &receipts.staffing_members {
            let Some(key) = self.sites.get(&row.site_id) else {
                continue;
            };
            let sums = rows.entry(key).or_default();
            sums.at_work += row.closing_employed;
            sums.hires += row.hires;
            sums.let_go += row.separations;
        }
        let mut ways: BTreeMap<(&str, &str), u64> = BTreeMap::new();
        for row in &receipts.investment {
            let Some(key) = self.sites.get(&row.site_id) else {
                continue;
            };
            let sums = rows.entry(key).or_default();
            let wanted = row.replacement_requested_units + row.expansion_requested_units;
            sums.installed += row.installed_units;
            sums.wanted += wanted;
            sums.ordered += row.admitted_units;
            if wanted > 0 {
                let price = row.unit_price.micro_units();
                sums.paid_for +=
                    u64::try_from((row.free_cash.micro_units() / price).min(i128::from(wanted)))
                        .expect("no more than is wanted");
            }
            if row.admitted_units > 0 {
                let maker = self
                    .sites
                    .get(&row.supplier_site_id)
                    .map_or("unknown", |(at, _, _)| at.as_str());
                *ways.entry((key.0.as_str(), maker)).or_default() += row.admitted_units;
            }
        }
        for row in &receipts.production {
            if let Some(key) = self.sites.get(&row.site_id) {
                let sums = rows.entry(key).or_default();
                sums.planned += u128::from(row.planned_batches);
                sums.made += u128::from(row.produced_batches);
            }
        }
        for transfer in &receipts.money_transfers {
            if let MoneyTransferPurpose::PurchaseReservation(order) = transfer.purpose {
                for posting in [&transfer.debit, &transfer.credit] {
                    if let MoneyLocation::Cash(buyer) = posting.location {
                        buyers.insert(order, buyer);
                    }
                }
            }
        }
        for transfer in &receipts.money_transfers {
            let MoneyTransferPurpose::DeliverySettlement(order) = transfer.purpose else {
                continue;
            };
            for posting in [&transfer.debit, &transfer.credit] {
                let MoneyLocation::Cash(AccountId::Site(seller)) = posting.location else {
                    continue;
                };
                let Some(key) = self.sites.get(&seller) else {
                    continue;
                };
                let buyer = buyers.get(&order).and_then(|buyer| self.buyer(*buyer));
                let at = match buyer {
                    Some(at) if at == key.0 => 0,
                    Some(COUNTIES) => 2,
                    Some(_) => 1,
                    None => 3,
                };
                rows.entry(key).or_default().sold[at] += posting.delta.micro_units();
            }
        }
        let mut lines: Vec<String> = rows
            .iter()
            .map(|((at, trade, public), row)| {
                let owner = if *public { "public" } else { "private" };
                let [own, abroad, counties, accounts] = row.sold;
                format!(
                    "REGION {period} {at}|{trade}|{owner}: at work {}, hired {}, let go {}; machines installed {}, wanted {}, paid for {}, ordered {}; batches planned {}, made {}; paid at delivery by its own place {own}, by other places abroad {abroad}, by the counties {counties}, by public accounts {accounts}",
                    row.at_work, row.hires, row.let_go, row.installed, row.wanted, row.paid_for,
                    row.ordered, row.planned, row.made,
                )
            })
            .collect();
        lines.push(format!(
            "REGION-MACHINES {period}: {}",
            ways.iter()
                .map(|((buyer, maker), units)| format!("{buyer}>{maker} {units}"))
                .collect::<Vec<_>>()
                .join("; ")
        ));
        lines.push(self.wayne(stepped));
        lines.push(self.service_prices(stepped));
        lines.extend(self.unfilled(stepped));
        lines
    }
}
