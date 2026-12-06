//! One periphery region traced through its opening and its first periods on the adjusted country, with
//! `[abroad.periphery_technique]` off and on (PER-378). Read, never asserted.
//!
//! `TRACE_REGION` names the region (default `india`), `TRACE_PERIODS` the closes (default 3), `TRACE_OUT` a
//! file prefix: the print goes to `<prefix>-off.txt` and `<prefix>-on.txt`, or to standard output without it.
//! `TRACE_BASKET=engel` adds the reading's designed periphery basket; `TRACE_SWITCH=on` or `off` traces one side.
//! `TRACE_FOLLOWS_STAFF=on` turns on `[economy_adjustment] equipment_follows_staff`; `TRACE_FACTOR_CAP=<bps>` sets
//! `factor_cap_bps`. `TRACE_OWNERSHIP=bea` adds the reading's BEA ownership table and `TRACE_SESSION` names the
//! session (default `periphery/trace`, seed 319), so a trace under `adjusted/tick-third` follows that reading's run;
//! `TRACE_FROM` prints periods from that close on (default 1).
//!
//! `cargo test --release -p babylon-persistence --test national_periphery_trace -- --ignored --nocapture`
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{AccountId, FinalDemandPrincipalId, GoodId, SiteId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog, EconomicOpening};
use babylon_persistence::identity::CampaignId;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, MaterialTickReceipts};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use uuid::Uuid;

const REBUILT: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/defines.toml");
const OPENING_CUSTOM: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/opening-custom.toml");
/// The BEA ownership table of `national_world_reading`.
const OWNERSHIP_BEA: &[u8] = include_bytes!("support/abroad_ownership_bea_2024.toml");
/// The data table of `national_world_reading`.
const PERIPHERY: &[u8] = b"
[abroad.periphery_technique]
periphery_below_bps = 3000
price_distortion_bps = 18300
[abroad.periphery_technique.output_per_worker_bps]
canada = 6385
european_union = 5027
remaining_europe = 4452
japan = 3922
russia = 1766
mexico = 1623
china = 1543
west_asia_north_africa = 1188
latin_america_caribbean = 1113
remaining_asia_pacific = 818
india = 301
sub_saharan_africa = 183
";

fn capture(on: bool) -> CapturedEconomicCatalog {
    let mut defines = REBUILT.to_vec();
    defines.push(b'\n');
    defines.extend_from_slice(OPENING_CUSTOM);
    defines.extend_from_slice(b"\n[economy_adjustment]\nenabled = true\n");
    if std::env::var("TRACE_FOLLOWS_STAFF").is_ok_and(|v| v == "on") {
        defines.extend_from_slice(b"equipment_follows_staff = true\n");
    }
    if on {
        let table = std::str::from_utf8(PERIPHERY).expect("the table is text");
        let table = match std::env::var("TRACE_FACTOR_CAP") {
            Ok(cap) => table.replacen(
                "price_distortion_bps = 18300\n",
                &format!("price_distortion_bps = 18300\nfactor_cap_bps = {cap}\n"),
                1,
            ),
            Err(_) => table.to_owned(),
        };
        defines.extend_from_slice(table.as_bytes());
        if std::env::var("TRACE_BASKET").is_ok_and(|v| v == "engel") {
            defines.extend_from_slice(
                b"
[abroad.periphery_technique.need_weight_bps]
food = 5000
housing = 7000
utility = 7000
materials = 8000
household_services = 10000
public_provision = 10000
",
            );
        }
    }
    if std::env::var("TRACE_OWNERSHIP").is_ok_and(|v| v == "bea") {
        defines.extend_from_slice(OWNERSHIP_BEA);
    }
    let input = economic_catalog::national_catalog_input_for(&defines).expect("the defines parse");
    CapturedEconomicCatalog::capture_national_campaign(
        input,
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the adjusted country captures")
}

fn session(capture: CapturedEconomicCatalog) -> MaterialReplaySession<HypergraphStore> {
    let name = std::env::var("TRACE_SESSION").unwrap_or_else(|_| "periphery/trace".into());
    capture
        .create_foundation(
            ReplaySessionId::try_from(name.as_str()).expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("a typed replay session")
}

fn advance(live: &mut MaterialReplaySession<HypergraphStore>) -> MaterialTickReceipts {
    let session = live.graph_session().session_identity().clone();
    let actions = if let Some(config) = live.material().organizer_config() {
        babylon_practice_contract::organizer_action_batch(
            config,
            live.material()
                .organizer_state()
                .expect("current organizer"),
            None,
            session,
        )
        .expect("an ordinary organizer period")
    } else {
        OrderedPracticeActionBatch::empty(session, live.completed_tick() + 1)
            .expect("an observer-only period")
    };
    let tick = live.prepare_advance(&actions).expect("a closed period");
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .expect("the period's receipts decode");
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period publishes");
    receipts
}

fn usd(micros: i128) -> String {
    let sign = if micros < 0 { "-" } else { "" };
    let m = micros.unsigned_abs();
    format!("{sign}{}.{:03}", m / 1_000_000, (m % 1_000_000) / 1_000)
}

struct Region {
    sites: BTreeMap<SiteId, String>,
    /// Every workplace's place and trade, to name a buyer of the region's goods.
    everywhere: BTreeMap<SiteId, String>,
    households: BTreeSet<FinalDemandPrincipalId>,
    goods: BTreeMap<GoodId, String>,
}

fn region(opening: &EconomicOpening, at: EconomicLocation) -> Region {
    Region {
        sites: opening
            .sites
            .iter()
            .filter(|s| s.location == at)
            .map(|s| (s.site_id, s.function.source_key().to_string()))
            .collect(),
        everywhere: opening
            .sites
            .iter()
            .map(|s| {
                let place = match s.location {
                    EconomicLocation::County(_) => "counties".to_owned(),
                    other => other.to_string(),
                };
                (s.site_id, format!("{place}/{}", s.function.source_key()))
            })
            .collect(),
        households: opening
            .households
            .iter()
            .filter(|h| h.location == at)
            .map(|h| h.principal_id)
            .collect(),
        goods: opening
            .commodity_labels
            .iter()
            .map(|l| (l.good_id, l.key.clone()))
            .collect(),
    }
}

fn opening_lines(out: &mut String, opening: &EconomicOpening, r: &Region) {
    let recipes: BTreeMap<_, _> = opening.recipes.iter().map(|x| (x.id, x)).collect();
    for s in opening
        .sites
        .iter()
        .filter(|s| r.sites.contains_key(&s.site_id))
    {
        let wage = opening
            .employment
            .iter()
            .filter(|t| t.site_id == s.site_id)
            .map(|t| t.compensation.wage_rate().micro_units())
            .max()
            .unwrap_or(0);
        let staff: u64 = opening
            .staffing
            .iter()
            .filter(|p| p.workplace == s.subject)
            .flat_map(|p| &p.members)
            .map(|m| m.employed)
            .sum();
        let (batches, buffer, hours) = s.processes.first().map_or((0, 0, 0), |p| {
            (
                p.planned_batches,
                p.output_buffer,
                recipes[&p.recipe]
                    .labor
                    .as_ref()
                    .map_or(0, |l| l.hours_per_batch),
            )
        });
        let stock: Vec<String> = s
            .opening_stock
            .iter()
            .map(|x| {
                format!(
                    "{}={} (${})",
                    r.goods.get(&x.amount.good_id).map_or("?", String::as_str),
                    x.amount.quantity,
                    usd(x.total_cost.micro_units())
                )
            })
            .collect();
        let sold: u64 = opening
            .orders
            .goods
            .iter()
            .filter(|o| o.supplier_site_id == s.site_id)
            .map(|o| o.ordered)
            .sum();
        let bought: u64 = opening
            .orders
            .goods
            .iter()
            .filter(|o| o.buyer_site_id == s.site_id)
            .map(|o| o.ordered)
            .sum();
        let retail: u64 = opening
            .orders
            .final_demand
            .iter()
            .filter(|o| o.retailer_site_id == s.site_id)
            .map(|o| o.ordered)
            .sum();
        let _ = writeln!(
            out,
            "OPEN site {:<24} staff {staff:>12} wage/h ${} hours/batch {hours:>6} planned_batches {batches:>10} buffer {buffer:>8} orders sold {sold:>10} bought {bought:>10} final {retail:>10} cash ${} stock {}",
            r.sites[&s.site_id],
            usd(wage),
            usd(s.opening_cash.micro_units()),
            stock.join(" ")
        );
    }
    for h in opening
        .households
        .iter()
        .filter(|h| r.households.contains(&h.principal_id))
    {
        let _ = writeln!(
            out,
            "OPEN households {:?} persons {} households {} cash ${}",
            h.kind,
            h.persons,
            h.households,
            usd(h.opening_cash.micro_units())
        );
    }
}

/// The region's sales of goods to businesses by buyer (place and trade, the counties together): what each
/// asked for, what was admitted, and its stock target and stock on hand.
fn buyer_lines(out: &mut String, period: u64, x: &MaterialTickReceipts, r: &Region) {
    let mut rows: BTreeMap<(String, String), [u64; 4]> = BTreeMap::new();
    for p in &x.procurement {
        if !r.sites.contains_key(&p.supplier_site_id) {
            continue;
        }
        let good = r
            .goods
            .get(&p.good_id)
            .cloned()
            .unwrap_or_else(|| "?".into());
        let buyer = r
            .everywhere
            .get(&p.buyer_site_id)
            .cloned()
            .unwrap_or_else(|| "?".into());
        let e = rows.entry((good, buyer)).or_default();
        e[0] += p.desired_quantity;
        e[1] += p.admitted_quantity;
        e[2] += p.target_stock;
        e[3] += p.on_hand;
    }
    let mut equipment: BTreeMap<String, [u64; 7]> = BTreeMap::new();
    for i in &x.investment {
        if !r.sites.contains_key(&i.supplier_site_id) {
            continue;
        }
        let buyer = r
            .everywhere
            .get(&i.site_id)
            .cloned()
            .unwrap_or_else(|| "?".into());
        let e = equipment.entry(buyer).or_default();
        e[0] += i.installed_units;
        e[1] += i.pending_units;
        e[2] += i.outstanding_inbound_units;
        e[3] += i.replacement_requested_units;
        e[4] += i.expansion_requested_units;
        e[5] += i.admitted_units;
        e[6] += i.captured_plan_batches;
    }
    for (buyer, [installed, pending, inbound, replace, expand, admitted, plan]) in equipment {
        let _ = writeln!(
            out,
            "P{period} equipment buyer {buyer:<44} installed {installed:>12} pending {pending:>12} inbound {inbound:>12} replace {replace:>10} expand {expand:>10} admitted {admitted:>10} plan {plan:>12}"
        );
    }
    let mut services: BTreeMap<(String, String), [u64; 3]> = BTreeMap::new();
    for o in &x.service_performance {
        let Some(provider) = r.sites.get(&o.provider_site_id) else {
            continue;
        };
        let buyer = match o.buyer {
            AccountId::Site(site) => r
                .everywhere
                .get(&site)
                .cloned()
                .unwrap_or_else(|| "?".into()),
            AccountId::Household(h) if r.households.contains(&h) => "region households".into(),
            other => format!("{other:?}").chars().take(24).collect(),
        };
        let e = services.entry((provider.clone(), buyer)).or_default();
        e[0] += o.requested_quantity;
        e[1] += o.admitted_quantity;
        e[2] += o.performed_quantity;
    }
    for ((provider, buyer), [requested, admitted, performed]) in services {
        let _ = writeln!(
            out,
            "P{period} service buyer {provider:<22} {buyer:<44} requested {requested:>14} admitted {admitted:>14} performed {performed:>14}"
        );
    }
    for ((good, buyer), [desired, admitted, target, on_hand]) in rows {
        let _ = writeln!(
            out,
            "P{period} buyer {good:<14} {buyer:<44} desired {desired:>12} admitted {admitted:>12} target {target:>12} on_hand {on_hand:>12}"
        );
    }
}

fn period_lines(out: &mut String, period: u64, x: &MaterialTickReceipts, r: &Region) {
    buyer_lines(out, period, x, r);
    let name = |site: &SiteId| r.sites.get(site).map(String::as_str);
    let mut wages: BTreeMap<SiteId, (u64, i128)> = BTreeMap::new();
    for w in &x.wage_accruals {
        if let AccountId::Site(site) = w.employer {
            let e = wages.entry(site).or_default();
            e.0 += w.obligated_hours;
            e.1 += w.amount.micro_units();
        }
    }
    for l in &x.labor_use {
        let Some(n) = name(&l.site_id) else { continue };
        let (obligated, paid) = wages.get(&l.site_id).copied().unwrap_or_default();
        let _ = writeln!(
            out,
            "P{period} labour {n:<24} available {:>12} planned {:>12} funded {:>12} unfunded {:>12} used {:>12} paid_idle {:>12} unpaid_idle {:>12} wage_hours {obligated:>12} wages ${}",
            l.available_hours, l.planned_hours, l.funded_hours, l.unfunded_hours, l.used_hours,
            l.paid_idle_hours, l.unpaid_idle_hours, usd(paid)
        );
    }
    for p in &x.production_plans {
        let Some(n) = name(&p.site_id) else { continue };
        let _ = writeln!(
            out,
            "P{period} plan {n:<24} dispatched {:>12} unshipped {:>12} closing_stock {:>12} buffer {:>10} next_planned_batches {:>10}",
            p.dispatched_quantity, p.unshipped_quantity, p.closing_output_stock, p.output_buffer, p.planned_batches
        );
    }
    for p in &x.production {
        let Some(n) = name(&p.site_id) else { continue };
        let _ = writeln!(
            out,
            "P{period} made {n:<24} batches {:>12}",
            p.produced_batches
        );
    }
    for m in &x.service_markets {
        let Some(n) = name(&m.site_id) else { continue };
        let _ = writeln!(
            out,
            "P{period} service {n:<24} requested {:>12} admitted {:>12} performed {:>12} capacity {:>12} planned {:>12} price ${} -> ${} ({:?})",
            m.requested_quantity, m.admitted_quantity, m.performed_quantity, m.available_capacity,
            m.planned_quantity, usd(m.old_price.micro_units()), usd(m.next_price.micro_units()), m.reason
        );
    }
    let mut demand: BTreeMap<&str, (u64, u64, u64, u64, i128)> = BTreeMap::new();
    for d in x
        .household_demand
        .iter()
        .filter(|d| r.households.contains(&d.principal_id))
    {
        let e = demand
            .entry(r.goods.get(&d.good_id).map_or("?", String::as_str))
            .or_default();
        e.0 += d.required_quantity;
        e.1 += d.desired_quantity;
        e.2 += d.requested_quantity;
        e.3 += d.fulfilled_quantity;
        e.4 += i128::from(d.fulfilled_quantity) * d.unit_price.micro_units();
    }
    for (good, (required, desired, requested, fulfilled, spent)) in demand {
        let _ = writeln!(
            out,
            "P{period} households buy {good:<24} required {required:>12} desired {desired:>12} requested {requested:>12} fulfilled {fulfilled:>12} spent ${}",
            usd(spent)
        );
    }
    let mut services: BTreeMap<&str, (u64, u64, u64, u64)> = BTreeMap::new();
    for s in x
        .household_services
        .iter()
        .filter(|s| r.households.contains(&s.principal_id))
    {
        let e = services
            .entry(r.goods.get(&s.good_id).map_or("?", String::as_str))
            .or_default();
        e.0 += s.required_quantity;
        e.1 += s.performed_quantity;
        e.2 += s.satisfied_quantity;
        e.3 += s.unmet_quantity;
    }
    for (good, (required, performed, satisfied, unmet)) in services {
        let _ = writeln!(
            out,
            "P{period} households services {good:<24} required {required:>12} performed {performed:>12} satisfied {satisfied:>12} unmet {unmet:>12}"
        );
    }
}

#[test]
#[ignore = "a national run traced for one region; read, never asserted"]
fn trace_one_periphery_region() {
    let name = std::env::var("TRACE_REGION").unwrap_or_else(|_| "india".into());
    let at = EconomicLocation::Foreign(
        *ForeignCounterpart::ALL
            .iter()
            .find(|c| c.as_str() == name)
            .expect("a region abroad"),
    );
    let periods: u64 = std::env::var("TRACE_PERIODS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3);
    let from: u64 = std::env::var("TRACE_FROM")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let sides: &[bool] = match std::env::var("TRACE_SWITCH").as_deref() {
        Ok("on") => &[true],
        Ok("off") => &[false],
        _ => &[false, true],
    };
    for &on in sides {
        let capture = capture(on);
        let r = region(capture.opening(), at);
        let mut out = String::new();
        opening_lines(&mut out, capture.opening(), &r);
        let mut live = session(capture);
        for _ in 0..periods {
            let receipts = advance(&mut live);
            if live.completed_tick() >= from {
                period_lines(&mut out, live.completed_tick(), &receipts, &r);
            }
        }
        let tag = if on { "on" } else { "off" };
        match std::env::var("TRACE_OUT") {
            Ok(prefix) => {
                std::fs::write(format!("{prefix}-{tag}.txt"), out).expect("the print writes");
            }
            Err(_) => println!("== {tag}\n{out}"),
        }
    }
}
