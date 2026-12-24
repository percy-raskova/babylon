//! A stoppage at one workplace on the tick, and what its suppliers and buyers do (ADR343, criterion 4).
//!
//! The workplace is chosen at the stoppage's first period from the receipts of the period before: of the
//! workplaces that pay wages, the one with the most buyers and suppliers among other workplaces, the smaller of
//! the two counts first, then what it sold, then its identity. A run with the stoppage and a run without it, under
//! the same session name, choose the same workplace, because they are the same until the stoppage begins. Each
//! period prints one `STRIKE-READ` line of the workplace, its suppliers and its buyers; a script pairs the two runs.

use super::household_accounts::Session;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CircuitAccounting, GoodId, LaborCompensation, MoneyLocation,
    MoneyTransferReceipt, OrderId, PeriodOrders, RestartTest, SiteId, StopHold, WithheldOrder,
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

fn short_good(good: GoodId) -> String {
    let bytes = good.as_bytes();
    format!("{:02x}{:02x}", bytes[0], bytes[1])
}

fn short(site: SiteId) -> String {
    let bytes = site.as_bytes();
    format!(
        "{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3]
    )
}

/// Each workplace's trade, as the good it makes and that good's units a batch.
fn makes(live: &Session) -> String {
    let rows: Vec<String> = live
        .catalog()
        .process_outputs
        .iter()
        .map(|row| {
            format!(
                "{}:{}:{}",
                short(row.site_id),
                short_good(row.good_id),
                row.quantity_per_batch
            )
        })
        .collect();
    rows.join(" ")
}

fn names_of(sites: &BTreeSet<SiteId>) -> String {
    let names: Vec<String> = sites.iter().map(|site| short(*site)).collect();
    names.join(" ")
}

/// Prints the sixty workplaces with the most buyers, for a run to pick one by its id.
fn print_candidates(
    last: &Trade,
    paying: &BTreeSet<SiteId>,
    bought_from: &BTreeMap<SiteId, BTreeSet<SiteId>>,
    sold_to: &BTreeMap<SiteId, BTreeSet<SiteId>>,
) {
    let count =
        |of: &BTreeMap<SiteId, BTreeSet<SiteId>>, site| of.get(site).map_or(0, BTreeSet::len);
    let mut ranked: Vec<&SiteId> = paying.iter().collect();
    ranked.sort_by_key(|site| std::cmp::Reverse(count(bought_from, site)));
    for site in ranked.into_iter().take(60) {
        let goods: BTreeSet<String> = last
            .handed
            .keys()
            .filter(|(supplier, buyer, _)| supplier == site && buyer != site)
            .map(|(_, _, good)| short_good(*good))
            .collect();
        println!(
            "{TAG}-CANDIDATE {} buyers={} suppliers={} employed={} goods={goods:?}",
            short(*site),
            count(bought_from, site),
            count(sold_to, site),
            last.employed.get(site).copied().unwrap_or(0),
        );
    }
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
        println!("{TAG}-MAKES {}", makes(live));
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
        // Each good's makers among those that sold it to other workplaces.
        let mut makers: BTreeMap<GoodId, BTreeSet<SiteId>> = BTreeMap::new();
        for (&(supplier, buyer, good), &quantity) in &last.handed {
            if supplier != buyer && quantity > 0 {
                makers.entry(good).or_default().insert(supplier);
            }
        }
        // `BABYLON_STRIKE_PICK=shared` takes only a workplace whose every good another workplace makes too. Any
        // other value names the workplace, by the first four bytes that a `STRIKE-READ` line prints: a rule that
        // moves trade can change the choice, and two builds compare only at one workplace.
        let pick = std::env::var("BABYLON_STRIKE_PICK").unwrap_or_default();
        let shared = pick == "shared";
        let named = |site: SiteId| pick.is_empty() || shared || short(site) == pick;
        let others_make = |site: SiteId| {
            last.handed
                .keys()
                .filter(|(supplier, buyer, _)| *supplier == site && *buyer != site)
                .all(|(_, _, good)| makers.get(good).is_some_and(|sites| sites.len() > 1))
        };
        print_candidates(last, &paying, &buyers, &suppliers);
        let site = paying
            .iter()
            .filter(|&&site| named(site) && (!shared || others_make(site)))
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
        let made_by: Vec<String> = struck
            .goods
            .iter()
            .map(|good| {
                format!(
                    "{}:{}",
                    short_good(*good),
                    makers.get(good).map_or(0, BTreeSet::len)
                )
            })
            .collect();
        println!(
            "{TAG} chosen {}: {} suppliers, {} buyers, {} goods sold to workplaces, {} employed | makers {}",
            short(site),
            struck.suppliers.len(),
            struck.buyers.len(),
            struck.goods.len(),
            last.employed.get(&site).copied().unwrap_or(0),
            made_by.join(" ")
        );
        println!("{TAG}-BUYERS {}", names_of(&struck.buyers));
        println!("{TAG}-SUPPLIERS {}", names_of(&struck.suppliers));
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

    /// Prints what the workplace opens the period with, once it is chosen: for each of its processes the batches
    /// committed, its capacity, the hours its people offer and the batches they cover, and each stored input's
    /// stock and the batches it covers.
    pub fn at_open(&self, period: u64, live: &Session) {
        let Some(struck) = &self.struck else {
            return;
        };
        open_lines(period, live, struck.site, struck, "OPEN");
        let providers: BTreeSet<SiteId> = live
            .catalog()
            .service_inputs
            .iter()
            .filter(|row| row.buyer_site_id == struck.site)
            .map(|row| row.provider_site_id)
            .collect();
        for provider in providers {
            open_lines(period, live, provider, struck, "OPEN-PROVIDER");
        }
    }

    /// Prints the workplace's cash as a period closed, once it is chosen.
    pub fn cash(&self, period: u64, live: &Session) {
        let Some(struck) = &self.struck else {
            return;
        };
        let CircuitAccounting::Monetary(economy) = &live.material().state().accounting else {
            return;
        };
        let cash_of = |site: &SiteId| {
            economy
                .book
                .cash(AccountId::Site(*site))
                .map_or(0, |cash| cash.micro_units() / 1_000_000)
        };
        let broke =
            |sites: &BTreeSet<SiteId>| sites.iter().filter(|site| cash_of(site) < 1).count();
        println!(
            "{TAG}-CASH p{period} {} cash_dollars={} | suppliers cash_dollars={} without_cash={} | buyers cash_dollars={} without_cash={}",
            short(struck.site),
            cash_of(&struck.site),
            struck.suppliers.iter().map(cash_of).sum::<i128>(),
            broke(&struck.suppliers),
            struck.buyers.iter().map(cash_of).sum::<i128>(),
            broke(&struck.buyers),
        );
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
        // Every workplace's batches, so that one run without a strike is read against any number with one.
        let made: Vec<String> = trade
            .made
            .iter()
            .map(|(site, batches)| format!("{}:{batches}", short(*site)))
            .collect();
        println!("{TAG}-MADE p{period} {}", made.join(" "));
        if let Some(struck) = &self.struck {
            println!("{}", line(period, struck, &trade, struck_now, receipts));
            println!("{}", why_line(period, struck, receipts));
            println!(
                "{}",
                money_line(period, struck.site, &receipts.money_transfers)
            );
            println!("{}", service_line(period, struck.site, receipts));
            println!("{}", provider_line(period, struck.site, receipts));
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

/// What the rules made of the struck workplace and its buyers at a close: its plan, its stop and restart, its bound
/// on hiring, the orders for its goods and for its own inputs, and how its buyers' restarts went.
fn why_line(period: u64, struck: &Struck, receipts: &MaterialTickReceipts) -> String {
    let site = struck.site;
    let (mut sold, mut unshipped, mut stock, mut buffer, mut planned) = (0, 0, 0, 0, 0);
    for plan in receipts
        .production_plans
        .iter()
        .filter(|row| row.site_id == site)
    {
        sold += plan.dispatched_quantity;
        unshipped += plan.unshipped_quantity;
        stock += plan.closing_output_stock;
        buffer += plan.output_buffer;
        planned += plan.planned_batches;
    }
    let mut own = Vec::new();
    let mut buyer_restarts: BTreeMap<&str, u64> = BTreeMap::new();
    let (mut buyers_turned, mut buyers_inputs_short, mut buyers_held) = (0_u64, 0_u64, 0_u64);
    for row in &receipts.adjustments {
        match row {
            AdjustmentReceipt::Stop(stop) if stop.site_id == site => own.push(format!(
                "stop could_not_pay={} held={} limit={:?}",
                stop.could_not_pay,
                stop.hold == StopHold::Held,
                stop.limit
            )),
            AdjustmentReceipt::Stop(stop)
                if struck.buyers.contains(&stop.site_id) && stop.hold == StopHold::Held =>
            {
                buyers_held += 1;
            }
            AdjustmentReceipt::Restart(restart) if restart.site_id == site => own.push(format!(
                "restart {:?} inputs_short={} turned={} money={}",
                restart.test,
                restart.inputs_short,
                restart.turned,
                restart.money.micro_units()
            )),
            AdjustmentReceipt::Restart(restart) if struck.buyers.contains(&restart.site_id) => {
                let name = match restart.test {
                    RestartTest::NotTested => "not_tested",
                    RestartTest::Failed => "failed",
                    RestartTest::NoBuyer => "no_buyer",
                    RestartTest::Restarted => "restarted",
                    RestartTest::WithoutCash => "without_cash",
                };
                *buyer_restarts.entry(name).or_default() += 1;
                buyers_turned += restart.turned;
                buyers_inputs_short += u64::from(restart.inputs_short);
            }
            AdjustmentReceipt::HiringBound(bound) if bound.site_id == site => own.push(format!(
                "bound asked={} bound={} limit={:?}",
                bound.asked_hours, bound.bound_hours, bound.limit
            )),
            _ => {}
        }
    }
    let (mut wanted_of_it, mut had_of_it, mut asking) = (0, 0, 0);
    let (mut it_wanted, mut it_had) = (0, 0);
    for order in &receipts.procurement {
        if order.supplier_site_id == site {
            wanted_of_it += order.desired_quantity;
            had_of_it += order.admitted_quantity;
            asking += u64::from(order.desired_quantity > 0);
        }
        if order.buyer_site_id == site {
            it_wanted += order.desired_quantity;
            it_had += order.admitted_quantity;
        }
    }
    let making_buyers = receipts
        .production
        .iter()
        .filter(|row| struck.buyers.contains(&row.site_id) && row.produced_batches > 0)
        .map(|row| row.site_id)
        .collect::<BTreeSet<_>>()
        .len();
    format!(
        "{TAG}-WHY p{period} {} | plan: sold={sold} unshipped={unshipped} stock={stock} buffer={buffer} planned={planned} | {} | orders for its goods: {asking} buyers wanted {wanted_of_it} had {had_of_it} | its inputs: wanted {it_wanted} had {it_had} | buyers making {making_buyers} of {}, held {buyers_held}, restarts {:?}, turned {buyers_turned}, failed for inputs {buyers_inputs_short}",
        short(site),
        if own.is_empty() { "no rule acted".to_owned() } else { own.join("; ") },
        struck.buyers.len(),
        buyer_restarts,
    )
}

/// The workplace's own cash moved at a close, in whole dollars, by purpose: what came in and what went out.
fn money_line(period: u64, site: SiteId, transfers: &[MoneyTransferReceipt]) -> String {
    let here = MoneyLocation::Cash(AccountId::Site(site));
    let mut flows: BTreeMap<String, (i128, i128)> = BTreeMap::new();
    for transfer in transfers {
        let named = format!("{:?}", transfer.purpose);
        let purpose = if named.starts_with("Cash(") {
            named
        } else {
            named.split('(').take(2).collect::<Vec<_>>().join("(")
        };
        for posting in [&transfer.debit, &transfer.credit] {
            if posting.location == here {
                let delta = posting.delta.micro_units();
                let row = flows.entry(purpose.clone()).or_default();
                if delta >= 0 {
                    row.0 += delta;
                } else {
                    row.1 -= delta;
                }
            }
        }
    }
    let listed: Vec<String> = flows
        .iter()
        .map(|(purpose, (came, went))| {
            format!("{purpose} in={} out={}", came / 1_000_000, went / 1_000_000)
        })
        .collect();
    format!(
        "{TAG}-MONEY p{period} {} | {}",
        short(site),
        listed.join("; ")
    )
}

/// The services the workplace bought at a close: asked, admitted, performed, used and expired, and what was paid.
fn service_line(period: u64, site: SiteId, receipts: &MaterialTickReceipts) -> String {
    let buyer = AccountId::Site(site);
    let (mut asked, mut admitted, mut performed, mut used, mut expired, mut paid) =
        (0_u64, 0_u64, 0_u64, 0_u64, 0_u64, 0_i128);
    let mut by_good: BTreeMap<GoodId, (u64, u64, u64)> = BTreeMap::new();
    for row in receipts
        .service_performance
        .iter()
        .filter(|row| row.buyer == buyer)
    {
        let good = by_good.entry(row.good_id).or_default();
        good.0 += row.requested_quantity;
        good.1 += row.admitted_quantity;
        good.2 += row.performed_quantity;
        asked += row.requested_quantity;
        admitted += row.admitted_quantity;
        performed += row.performed_quantity;
        used += row.used_quantity;
        expired += row.expired_quantity;
        paid += i128::from(row.admitted_quantity) * row.unit_price.micro_units();
    }
    let goods: Vec<String> = by_good
        .iter()
        .map(|(good, (a, b, c))| format!("{}:{a}/{b}/{c}", short_good(*good)))
        .collect();
    format!(
        "{TAG}-SERVICES p{period} {} | asked={asked} admitted={admitted} performed={performed} used={used} expired={expired} paid_dollars={} | by good asked/admitted/performed {}",
        short(site),
        paid / 1_000_000,
        goods.join(" ")
    )
}

/// Each provider the workplace asked of a service at a close: its market's asked, admitted, capacity and next
/// plan, and the people it employs at the close.
fn provider_line(period: u64, site: SiteId, receipts: &MaterialTickReceipts) -> String {
    let buyer = AccountId::Site(site);
    let asked: BTreeSet<(SiteId, GoodId)> = receipts
        .service_performance
        .iter()
        .filter(|row| row.buyer == buyer)
        .map(|row| (row.provider_site_id, row.good_id))
        .collect();
    let mut employed: BTreeMap<SiteId, u64> = BTreeMap::new();
    for row in &receipts.staffing_members {
        *employed.entry(row.site_id).or_default() += row.closing_employed;
    }
    let rows: Vec<String> = asked
        .iter()
        .map(|&(provider, good)| {
            let market = receipts
                .service_markets
                .iter()
                .filter(|row| row.site_id == provider && row.good_id == good)
                .fold((0_u64, 0_u64, 0_u64, 0_u64), |sum, row| {
                    (
                        sum.0 + row.requested_quantity,
                        sum.1 + row.admitted_quantity,
                        sum.2 + row.available_capacity,
                        sum.3 + row.planned_quantity,
                    )
                });
            format!(
                "{}@{}:asked={} admitted={} capacity={} planned={} employed={}",
                short_good(good),
                short(provider),
                market.0,
                market.1,
                market.2,
                market.3,
                employed.get(&provider).copied().unwrap_or(0)
            )
        })
        .collect();
    format!(
        "{TAG}-PROVIDERS p{period} {} | {}",
        short(site),
        rows.join(" ")
    )
}

/// One `-OPEN` line for each process of a site: the batches committed, its capacity, the hours its people offer
/// and the batches they cover, and each input's stock and the batches it covers. An input the struck workplace
/// makes is marked with `*`.
fn open_lines(period: u64, live: &Session, site: SiteId, struck: &Struck, tag: &str) {
    let (catalog, state) = (live.catalog(), live.material().state());
    let hours: u64 = state
        .labor
        .iter()
        .filter(|row| row.site_id == site && row.period == state.period)
        .map(|row| row.available)
        .sum();
    for output in catalog
        .process_outputs
        .iter()
        .filter(|row| row.site_id == site)
    {
        let process = output.process_id;
        let committed: u64 = state
            .production_commitments
            .iter()
            .filter(|row| row.process_id == process && row.period == state.period)
            .map(|row| row.planned_batches)
            .sum();
        let capacity: u64 = state
            .capacities
            .iter()
            .filter(|row| row.process_id == process && row.period == state.period)
            .map(|row| row.available_batches)
            .sum();
        let labor = catalog
            .labor_coefficients
            .iter()
            .find(|row| row.process_id == process)
            .map_or(0, |row| row.quantity_per_batch);
        let inputs: Vec<String> = catalog
            .input_coefficients
            .iter()
            .filter(|row| row.process_id == process)
            .map(|row| {
                let stock = state
                    .inventory
                    .iter()
                    .find(|stock| {
                        stock.site_id == site
                            && stock.good_id == row.good_id
                            && stock.unit_id == row.unit_id
                    })
                    .map_or(0, |stock| stock.quantity);
                let mark = if struck.goods.contains(&row.good_id) {
                    "*"
                } else {
                    ""
                };
                format!(
                    "{mark}{}:{stock}/{}={}",
                    short_good(row.good_id),
                    row.quantity_per_batch,
                    stock / row.quantity_per_batch.max(1)
                )
            })
            .collect();
        println!(
            "{TAG}-{tag} p{period} {} committed={committed} capacity={capacity} hours={hours} hour_batches={} | inputs {}",
            short(site),
            hours / labor.max(1),
            inputs.join(" ")
        );
    }
}
