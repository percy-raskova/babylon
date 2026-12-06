//! A stoppage at one workplace on the tick, and what its suppliers and buyers do (ADR343, criterion 4).
//!
//! The workplace is chosen at the stoppage's first period from the receipts of the period before: of the
//! workplaces that pay wages, the one with the most buyers and suppliers among other workplaces, the smaller of
//! the two counts first, then what it sold, then its identity. A run with the stoppage and a run without it, under
//! the same session name, choose the same workplace, because they are the same until the stoppage begins. Each
//! period prints one `STRIKE-READ` line of the workplace, its suppliers and its buyers; a script pairs the two runs.

use super::household_accounts::Session;
use babylon_material_circuit::{
    CircuitAccounting, GoodId, LaborCompensation, OrderId, PeriodOrders, SiteId, WithheldOrder,
};
use babylon_tick::material_world::MaterialTickReceipts;
use std::collections::{BTreeMap, BTreeSet};

const TAG: &str = "STRIKE-READ";

/// The workplace, and its suppliers and buyers as they stood before the stoppage.
pub struct Struck {
    site: SiteId,
    suppliers: BTreeSet<SiteId>,
    buyers: BTreeSet<SiteId>,
    goods: BTreeSet<GoodId>,
}

/// What the reading keeps between periods: each order's supplier, buyer and good, the last period's trade, and
/// the workplace once chosen.
#[derive(Default)]
pub struct StrikeReading {
    orders: BTreeMap<OrderId, (SiteId, SiteId, GoodId)>,
    last: Option<Trade>,
    struck: Option<Struck>,
}

/// One period's trade between workplaces: (supplier, buyer, good) to quantity handed over, and what each made.
#[derive(Default)]
struct Trade {
    handed: BTreeMap<(SiteId, SiteId, GoodId), u64>,
    made: BTreeMap<SiteId, u64>,
    employed: BTreeMap<SiteId, u64>,
}

fn short(site: SiteId) -> String {
    let bytes = site.as_bytes();
    format!(
        "{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3]
    )
}

impl StrikeReading {
    /// Reads the orders the period opens with, before it closes.
    pub fn open(&mut self, live: &Session) {
        for row in &live.material().state().orders {
            self.orders.insert(
                row.order_id,
                (row.supplier_site_id, row.buyer_site_id, row.good_id),
            );
        }
    }

    /// Chooses the workplace from the last period's trade, and prints the choice. `None` when no workplace that
    /// pays wages both buys from and sells to other workplaces.
    pub fn choose(&mut self, live: &Session) -> Option<SiteId> {
        let last = self.last.as_ref()?;
        let CircuitAccounting::Monetary(economy) = &live.material().state().accounting else {
            return None;
        };
        let paying: BTreeSet<SiteId> = economy
            .employment
            .iter()
            .filter(|terms| matches!(terms.compensation, LaborCompensation::Wage(_)))
            .map(|terms| terms.site_id)
            .collect();
        let mut suppliers: BTreeMap<SiteId, BTreeSet<SiteId>> = BTreeMap::new();
        let mut buyers: BTreeMap<SiteId, BTreeSet<SiteId>> = BTreeMap::new();
        let mut sold: BTreeMap<SiteId, u64> = BTreeMap::new();
        for (&(supplier, buyer, _), &quantity) in &last.handed {
            if supplier != buyer && quantity > 0 {
                suppliers.entry(buyer).or_default().insert(supplier);
                buyers.entry(supplier).or_default().insert(buyer);
                *sold.entry(supplier).or_default() += quantity;
            }
        }
        let site = paying
            .iter()
            .filter_map(|site| {
                let up = suppliers.get(site).map_or(0, BTreeSet::len);
                let down = buyers.get(site).map_or(0, BTreeSet::len);
                (up > 0 && down > 0).then(|| {
                    (
                        up.min(down),
                        up + down,
                        sold.get(site).copied().unwrap_or(0),
                        std::cmp::Reverse(*site),
                    )
                })
            })
            .max()
            .map(|(.., std::cmp::Reverse(site))| site)?;
        let goods = last
            .handed
            .keys()
            .filter(|(supplier, buyer, _)| *supplier == site && *buyer != site)
            .map(|(_, _, good)| *good)
            .collect();
        let struck = Struck {
            site,
            suppliers: suppliers.remove(&site).unwrap_or_default(),
            buyers: buyers.remove(&site).unwrap_or_default(),
            goods,
        };
        println!(
            "{TAG} chosen {}: {} suppliers, {} buyers, {} goods sold to workplaces, {} employed",
            short(site),
            struck.suppliers.len(),
            struck.buyers.len(),
            struck.goods.len(),
            last.employed.get(&site).copied().unwrap_or(0),
        );
        self.struck = Some(struck);
        Some(site)
    }

    /// The orders of `period` withholding every hour of the chosen workplace's waged members.
    pub fn orders(&self, live: &Session, period: u64) -> Option<PeriodOrders> {
        let struck = self.struck.as_ref()?;
        let CircuitAccounting::Monetary(economy) = &live.material().state().accounting else {
            return None;
        };
        let mut withheld: Vec<WithheldOrder> = economy
            .employment
            .iter()
            .filter(|terms| {
                terms.site_id == struck.site
                    && matches!(terms.compensation, LaborCompensation::Wage(_))
            })
            .map(|terms| WithheldOrder {
                member_id: terms.member_id,
                share_bps: 10_000,
            })
            .collect();
        withheld.sort_by_key(|row| row.member_id);
        withheld.dedup_by_key(|row| row.member_id);
        Some(PeriodOrders {
            withheld,
            ..PeriodOrders::none(period)
        })
    }

    /// Reads a closed period's receipts and prints its line once a workplace is chosen.
    pub fn read(&mut self, period: u64, receipts: &MaterialTickReceipts, struck_now: bool) {
        for row in &receipts.procurement {
            self.orders.insert(
                row.order_id,
                (row.supplier_site_id, row.buyer_site_id, row.good_id),
            );
        }
        let mut trade = Trade::default();
        for row in &receipts.local_transfers {
            *trade
                .handed
                .entry((row.supplier_site_id, row.buyer_site_id, row.good_id))
                .or_default() += row.quantity;
        }
        for row in &receipts.deliveries {
            if let Some(&key) = self.orders.get(&row.order_id) {
                *trade.handed.entry(key).or_default() += row.quantity;
            }
        }
        for row in &receipts.production {
            *trade.made.entry(row.site_id).or_default() += row.produced_batches;
        }
        for row in &receipts.staffing_members {
            *trade.employed.entry(row.site_id).or_default() += row.closing_employed;
        }
        if let Some(struck) = &self.struck {
            println!("{}", line(period, struck, &trade, struck_now, receipts));
        }
        self.last = Some(trade);
    }
}

fn line(
    period: u64,
    struck: &Struck,
    trade: &Trade,
    struck_now: bool,
    receipts: &MaterialTickReceipts,
) -> String {
    let site = struck.site;
    let handed = |pick: &dyn Fn(SiteId, SiteId, GoodId) -> bool| -> u64 {
        trade
            .handed
            .iter()
            .filter(|((supplier, buyer, good), _)| pick(*supplier, *buyer, *good))
            .map(|(_, quantity)| *quantity)
            .sum()
    };
    let made = |sites: &BTreeSet<SiteId>| -> u64 {
        sites
            .iter()
            .map(|site| trade.made.get(site).copied().unwrap_or(0))
            .sum()
    };
    let employed = |sites: &BTreeSet<SiteId>| -> u64 {
        sites
            .iter()
            .map(|site| trade.employed.get(site).copied().unwrap_or(0))
            .sum()
    };
    let withheld: u64 = receipts.withheld.iter().map(|row| row.withheld_hours).sum();
    let one = BTreeSet::from([site]);
    format!(
        "{TAG} p{period} {} struck={struck_now} withheld_hours={withheld} | struck: made={} sold_to_workplaces={} bought={} employed={} | suppliers: sold_to_struck={} made={} sold_all={} employed={} | buyers: bought_from_struck={} bought_its_goods={} made={} employed={}",
        short(site),
        made(&one),
        handed(&|s, b, _| s == site && b != site),
        handed(&|s, b, _| b == site && s != site),
        employed(&one),
        handed(&|s, b, _| struck.suppliers.contains(&s) && b == site),
        made(&struck.suppliers),
        handed(&|s, b, _| struck.suppliers.contains(&s) && b != s),
        employed(&struck.suppliers),
        handed(&|s, b, _| s == site && struck.buyers.contains(&b)),
        handed(&|s, b, g| struck.buyers.contains(&b) && s != b && struck.goods.contains(&g)),
        made(&struck.buyers),
        employed(&struck.buyers),
    )
}
