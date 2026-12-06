//! The world read economy by economy on the game's own tick (PER-378): the counties, each region abroad and
//! the dependencies, each against its own first period, and what crosses each border. Read, never asserted.
//!
//! `WORLD_DEFINES` chooses the defines: `shipped` (the default), `rebuilt` (the twelve-trade opening the
//! country bench counts) or `adjusted` (the rebuilt opening with its side file and `[economy_adjustment]` on,
//! the country the tick plays since PER-371). `WORLD_PERIODS` sets how many closes (default 13).
//! `WORLD_OUT` names a file for the print; without it the print goes to standard output. `WORLD_ABROAD_OWNERS=on`
//! turns on the experiment switch `[abroad] owning_class`; `WORLD_PERIPHERY=on` turns on `[abroad.periphery_technique]`
//! with the designed table `PERIPHERY` below; `WORLD_OWNERSHIP=on` adds the designed table `OWNERSHIP` below
//! (`[[abroad.ownership]]`), `WORLD_OWNERSHIP=bea` the table from BEA's positions
//! (`support/abroad_ownership_bea_2024.toml`). `WORLD_BASKET=engel` adds the designed basket `PERIPHERY_NEEDS`
//! to the periphery switch; without it every need per head falls with the region's whole factor.
//! `WORLD_FOLLOWS_STAFF=on` (adjusted only) turns on the experiment switch `[economy_adjustment]
//! equipment_follows_staff`.
//!
//! `cargo test --release -p babylon-persistence --test national_world_reading -- --ignored --nocapture`
#[path = "support/world_reading.rs"]
mod world_reading;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{AccountId, GoodId, SiteId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::national_economy;
use babylon_persistence::national_household_allocation::HouseholdBudgetKey;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, PlaceMoves};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;
use world_reading::World;

const SHIPPED: &[u8] = include_bytes!("../../../../content/scenarios/national/defines.toml");
const REBUILT: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/defines.toml");
const OPENING_CUSTOM: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/opening-custom.toml");
/// The ownership table abroad from BEA's 2024 positions; the file says what is data and what is a guess.
const OWNERSHIP_BEA: &[u8] = include_bytes!("support/abroad_ownership_bea_2024.toml");

/// The periphery table from data, except its labour share. Output per worker is each region's GDP over its
/// population against the United States' (World Bank NY.GDP.MKTP.CD and SP.POP.TOTL, 2024, current US dollars,
/// snapshot of 2026-09-20; members by `international_counterpart_reference_2024`; Taiwan and a few small
/// territories have no World Bank row and are left out). GDP a person at market exchange rates stands in for
/// output a worker until labour-force figures are in. The threshold of 3,000 falls in the gap between Japan
/// (3,922) and Russia (1,766). Each periphery region's hours a batch are the inverse of its own output a worker at
/// world prices: its figure here lifted by the price distortion factor of Hickel, Sullivan and Zoomkawala (2021,
/// New Political Economy, Figure 3: about 1.83 in 2017, read off the chart), so India's batch takes about 18 times
/// the core's hours and China's about 3.5 times.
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

/// A designed basket for the periphery (PER-378), not data: how far each need per head falls with a region's
/// factor, in basis points of the factor. The drive holds no consumption by category for other countries, so
/// the weights follow Engel's law in rough income elasticities: food falls least (half the factor), housing and
/// utility at seven tenths, materials at eight tenths, household services and public provision with the whole
/// factor. It errs toward too little food in the periphery (real food per head differs far less than half
/// India's factor of about 18) and too much of services.
const PERIPHERY_NEEDS: &[u8] = b"
[abroad.periphery_technique.need_weight_bps]
food = 5000
housing = 7000
utility = 7000
materials = 8000
household_services = 10000
public_provision = 10000
";

fn capture(defines: &[u8]) -> CapturedEconomicCatalog {
    let input = economic_catalog::national_catalog_input_for(defines).expect("the defines parse");
    CapturedEconomicCatalog::capture(input, None).expect("the national world captures")
}

/// The adjusted country is captured as the campaign captures it.
fn adjusted_capture(defines: &[u8]) -> CapturedEconomicCatalog {
    let input = economic_catalog::national_catalog_input_for(defines).expect("the defines parse");
    CapturedEconomicCatalog::capture_national_campaign(
        input,
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the adjusted country captures")
}

/// The session: `WORLD_SESSION` names it (default `world/reading`, seed 37); the adjusted country takes the
/// tick repair's seed, 319, so a run under one of its names (`adjusted/national-tick`, `adjusted/tick-read`,
/// `adjusted/tick-third`) compares with its runs.
fn session(capture: &CapturedEconomicCatalog, seed: i64) -> MaterialReplaySession<HypergraphStore> {
    let name = std::env::var("WORLD_SESSION").unwrap_or_else(|_| "world/reading".into());
    CapturedEconomicCatalog::decode(capture.canonical_bytes(), capture.digest())
        .expect("reopen the captured inputs")
        .create_foundation(
            ReplaySessionId::try_from(name.as_str()).expect("stable campaign"),
            ReplaySeed::new(seed),
        )
        .expect("the national foundation")
        .into_session()
        .expect("a typed replay session")
}

/// Close and publish one period as the game does: the organizer's ordinary period where the world has one,
/// else an observer-only period.
fn advance(live: &mut MaterialReplaySession<HypergraphStore>, world: &mut World) {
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
    let moves = PlaceMoves::new(&receipts.adjustments).expect("the period's moves");
    let mut at_work = 0_u64;
    for row in &receipts.staffing_members {
        if row.member.residence().to_string().starts_with("county:") {
            at_work += moves.closing(row).expect("a member's close").0;
        }
    }
    world.close(
        live.material().state(),
        &receipts.labor_use,
        &receipts.wage_accruals,
        &receipts.production,
        &receipts.money_transfers,
    );
    if let Some(last) = world.periods.last_mut() {
        last.counties_at_work = at_work;
    }
}

#[test]
#[ignore = "a long national run; read, never asserted"]
fn read_the_world_economy_by_economy_on_the_tick() {
    let which = std::env::var("WORLD_DEFINES").unwrap_or_else(|_| "shipped".into());
    let mut defines = match which.as_str() {
        "rebuilt" | "adjusted" => REBUILT.to_vec(),
        _ => SHIPPED.to_vec(),
    };
    if which == "adjusted" {
        defines.push(b'\n');
        defines.extend_from_slice(OPENING_CUSTOM);
        defines.extend_from_slice(b"\n[economy_adjustment]\nenabled = true\n");
        if std::env::var("WORLD_FOLLOWS_STAFF").is_ok_and(|v| v == "on") {
            defines.extend_from_slice(b"equipment_follows_staff = true\n");
        }
    }
    let periods: u64 = std::env::var("WORLD_PERIODS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(13);
    let owners = std::env::var("WORLD_ABROAD_OWNERS").is_ok_and(|v| v == "on");
    if owners {
        defines.extend_from_slice(b"\n[abroad]\nowning_class = true\n");
    }
    let periphery = std::env::var("WORLD_PERIPHERY").is_ok_and(|v| v == "on");
    if periphery {
        defines.extend_from_slice(PERIPHERY);
        if std::env::var("WORLD_BASKET").is_ok_and(|v| v == "engel") {
            defines.extend_from_slice(PERIPHERY_NEEDS);
        }
    }
    let ownership = std::env::var("WORLD_OWNERSHIP").unwrap_or_default();
    match ownership.as_str() {
        "on" => defines.extend_from_slice(OWNERSHIP),
        "bea" => defines.extend_from_slice(OWNERSHIP_BEA),
        _ => {}
    }
    let ownership = !ownership.is_empty() && ownership != "off";
    let which = [
        (owners, "owners"),
        (periphery, "periphery"),
        (ownership, "ownership"),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .fold(which, |tag, (_, name)| format!("{tag}-{name}"));
    let capture = if which.starts_with("adjusted") {
        adjusted_capture(&defines)
    } else {
        capture(&defines)
    };
    let mut live = session(
        &capture,
        if which.starts_with("adjusted") {
            319
        } else {
            37
        },
    );
    let mut world = World::read(capture.opening(), live.catalog(), live.material().state());
    for _ in 0..periods {
        advance(&mut live, &mut world);
        eprintln!(
            "world reading: closed period {} counties at work {}",
            live.completed_tick(),
            world.periods.last().map_or(0, |p| p.counties_at_work)
        );
    }
    let text = world_reading::report(&world, &format!("tick-{which}"));
    match std::env::var("WORLD_OUT") {
        Ok(path) => std::fs::write(path, text).expect("the print writes"),
        Err(_) => println!("{text}"),
    }
}

/// The opening's private claims on abroad's workplaces, by holder: (pooled households, owners abroad, others),
/// and each place abroad's household money in total.
fn abroad_claims(
    capture: &CapturedEconomicCatalog,
) -> ((u64, u64, u64), BTreeMap<EconomicLocation, i128>) {
    let opening = capture.opening();
    let abroad: BTreeMap<_, _> = opening
        .sites
        .iter()
        .filter(|s| !matches!(s.location, EconomicLocation::County(_)))
        .map(|s| (s.site_id, s.location))
        .collect();
    let mut held = (0, 0, 0);
    for claim in &opening.institutions.ownership {
        let Some(location) = abroad.get(&claim.issuer_site_id) else {
            continue;
        };
        let AccountId::Household(holder) = claim.beneficiary else {
            continue;
        };
        if holder
            == national_economy::household_principal(*location, HouseholdBudgetKey::PooledExternal)
        {
            held.0 += claim.shares;
        } else if holder
            == national_economy::household_principal(*location, HouseholdBudgetKey::NoEarnerOwner)
        {
            held.1 += claim.shares;
        } else {
            held.2 += claim.shares;
        }
    }
    let mut money = BTreeMap::new();
    for household in &opening.households {
        if !matches!(household.location, EconomicLocation::County(_)) {
            *money.entry(household.location).or_default() += household.opening_cash.micro_units();
        }
    }
    (held, money)
}

/// `[abroad] owning_class` (PER-378): off, the pooled household of each place abroad holds the private claims on
/// its workplaces; on, a household of owners in the same place holds them, and the pooled household none. Each
/// place's households open with the same money on the rebuilt opening, whose side file names each place's cash.
#[test]
fn abroad_owners_hold_the_claims_abroad_with_the_switch_on() {
    for defines in [SHIPPED, REBUILT] {
        let (off, off_money) = abroad_claims(&capture(defines));
        assert!(off.0 > 0, "off, the pooled households hold claims abroad");
        assert_eq!(off.1, 0, "off, there are no owners abroad");
        let mut on_defines = defines.to_vec();
        on_defines.extend_from_slice(b"\n[abroad]\nowning_class = true\n");
        let (on, on_money) = abroad_claims(&capture(&on_defines));
        assert_eq!(on.0, 0, "on, the pooled households hold no claims abroad");
        assert_eq!(
            on.1, off.0,
            "on, the owners hold what the pooled households held"
        );
        assert_eq!(on.2, off.2, "claims of other holders do not move");
        if defines == REBUILT {
            assert_eq!(
                on_money, off_money,
                "each place abroad opens with the money its row names"
            );
        }
    }
}

/// Each site's recipe, hours of labour a batch and highest wage an hour (millionths), by place and trade (the
/// output's good).
fn installed(
    capture: &CapturedEconomicCatalog,
) -> BTreeMap<(EconomicLocation, GoodId), (u16, u64, i128)> {
    let opening = capture.opening();
    let recipes: BTreeMap<_, _> = opening.recipes.iter().map(|r| (r.id, r)).collect();
    let mut wages: BTreeMap<SiteId, i128> = BTreeMap::new();
    for terms in &opening.employment {
        let wage = wages.entry(terms.site_id).or_default();
        *wage = (*wage).max(terms.compensation.wage_rate().micro_units());
    }
    let mut found = BTreeMap::new();
    for site in &opening.sites {
        for process in &site.processes {
            let recipe = recipes[&process.recipe];
            let hours = recipe.labor.as_ref().map_or(0, |l| l.hours_per_batch);
            found.insert(
                (site.location, recipe.output.good_id),
                (
                    process.recipe.0,
                    hours,
                    wages.get(&site.site_id).copied().unwrap_or(0),
                ),
            );
        }
    }
    found
}

/// `[abroad.periphery_technique]` (PER-378): on, every workplace in a region under the threshold is installed on its
/// trade's periphery recipe of its region; every other workplace, at home, in a dependency or in a region at or over
/// the threshold, keeps its recipe and its wage. In the shipped world a periphery batch takes the table's
/// `ceil(core hours x 10^8 / (output_per_worker_bps x 18,300))` hours. In the rebuilt world the region's one factor
/// is calibrated against the gap the opening already has, so every trade's hours lie between the core's and the
/// table's and are the core's times that one factor, up to rounding. Either way the wage an hour falls by the hours
/// a batch over the core's, so the wage bill a batch stays the core's; in the rebuilt world a trade with no batch
/// hours has its wage lowered by the region's factor.
#[test]
fn periphery_regions_make_by_the_periphery_technique_with_the_switch_on() {
    let periphery = BTreeMap::from([
        (ForeignCounterpart::Mexico, 1_623_u64),
        (ForeignCounterpart::China, 1_543),
        (ForeignCounterpart::Russia, 1_766),
        (ForeignCounterpart::India, 301),
        (ForeignCounterpart::LatinAmericaCaribbean, 1_113),
        (ForeignCounterpart::WestAsiaNorthAfrica, 1_188),
        (ForeignCounterpart::SubSaharanAfrica, 183),
        (ForeignCounterpart::RemainingAsiaPacific, 818),
    ]);
    for defines in [SHIPPED, REBUILT] {
        let off = installed(&capture(defines));
        let mut on_defines = defines.to_vec();
        on_defines.extend_from_slice(PERIPHERY);
        let on = installed(&capture(&on_defines));
        assert_eq!(
            off.keys().collect::<Vec<_>>(),
            on.keys().collect::<Vec<_>>(),
            "the same workplaces"
        );
        let (mut moved, mut calibrated) = (0, 0);
        let mut by_region: BTreeMap<ForeignCounterpart, Vec<(u64, u64)>> = BTreeMap::new();
        for (at, &(recipe, hours, wage)) in &off {
            let (on_recipe, on_hours, on_wage) = on[at];
            let region = match at.0 {
                EconomicLocation::Foreign(c) => periphery.get_key_value(&c),
                _ => None,
            };
            if let (Some((&region, &output)), true) = (region, hours > 0) {
                assert_eq!(
                    on_recipe,
                    recipe + 1_000 * u16::from(region as u8),
                    "the region's periphery recipe at {at:?}"
                );
                let table = (hours * 100_000_000).div_ceil(output * 18_300);
                if defines == SHIPPED {
                    assert_eq!(on_hours, table, "the table's hours at {at:?}");
                } else {
                    assert!(
                        (hours..=table).contains(&on_hours),
                        "calibrated hours at {at:?}: {on_hours} outside {hours}..={table}"
                    );
                    calibrated += usize::from(on_hours < table);
                    by_region.entry(region).or_default().push((hours, on_hours));
                }
                if on_hours > hours {
                    assert_eq!(
                        on_wage,
                        (wage * i128::from(hours) / i128::from(on_hours)).max(1),
                        "the wage an hour falls by the hours a batch at {at:?}"
                    );
                }
                moved += 1;
            } else if let (Some(_), true) = (region, defines == REBUILT) {
                assert_eq!(
                    (on_recipe, on_hours),
                    (recipe, hours),
                    "no batch hours at {at:?}"
                );
                assert!(
                    on_wage < wage,
                    "the region's average factor lowers the wage at {at:?}"
                );
            } else {
                assert_eq!(
                    (on_recipe, on_hours, on_wage),
                    (recipe, hours, wage),
                    "unchanged at {at:?}"
                );
            }
        }
        assert!(moved > 0, "some workplaces make by the periphery technique");
        if defines == REBUILT {
            assert!(calibrated > 0, "the rebuilt opening's own gap is taken out");
            // One factor a region: `on = ceil(hours x f)`, so two trades' cross products differ by less than the
            // larger of their core hours.
            for (region, rows) in &by_region {
                for &(a, on_a) in rows {
                    for &(b, on_b) in rows {
                        assert!(
                            (on_a * b).abs_diff(on_b * a) < a.max(b),
                            "one factor in {region:?}: {a} -> {on_a}, {b} -> {on_b}"
                        );
                    }
                }
            }
        }
    }
}

/// PER-378: with the periphery switch on, a periphery region's ordinary households want of a service no more than
/// its own providers can serve (a designed rule): every want row of a household in a periphery region has a scale at
/// most its scale with the switch off, some are lower, and every other row keeps its scale.
#[test]
fn periphery_households_want_services_no_more_than_their_region_serves() {
    let periphery = [
        ForeignCounterpart::Mexico,
        ForeignCounterpart::China,
        ForeignCounterpart::Russia,
        ForeignCounterpart::India,
        ForeignCounterpart::LatinAmericaCaribbean,
        ForeignCounterpart::WestAsiaNorthAfrica,
        ForeignCounterpart::SubSaharanAfrica,
        ForeignCounterpart::RemainingAsiaPacific,
    ];
    let rows = |capture: &CapturedEconomicCatalog| {
        let opening = capture.opening();
        let places: BTreeMap<_, _> = opening
            .households
            .iter()
            .map(|row| (row.principal_id, row.location))
            .collect();
        opening
            .market_clearing
            .as_ref()
            .expect("the rebuilt world clears by price")
            .household_wants
            .iter()
            .map(|want| (places[&want.principal_id], want.good_id, want.scale_bps))
            .collect::<Vec<_>>()
    };
    let off = rows(&capture(REBUILT));
    let mut on_defines = REBUILT.to_vec();
    on_defines.extend_from_slice(PERIPHERY);
    let on = rows(&capture(&on_defines));
    assert_eq!(off.len(), on.len(), "the same want rows");
    let mut lowered = 0;
    for (&(place, good, off_scale), &(on_place, on_good, on_scale)) in off.iter().zip(&on) {
        assert_eq!((place, good), (on_place, on_good), "the same row");
        if matches!(place, EconomicLocation::Foreign(c) if periphery.contains(&c)) {
            assert!(on_scale <= off_scale, "a periphery want rises at {place:?}");
            lowered += usize::from(on_scale < off_scale);
        } else {
            assert_eq!(on_scale, off_scale, "unchanged at {place:?}");
        }
    }
    assert!(
        lowered > 0,
        "some periphery wants of a service are scaled down"
    );
}

/// A designed ownership table abroad, not data: Wayne's owners hold 40% of Mexico's food workplaces, Japan's owners
/// 5% of every private food workplace in the counties, and the European Union's owners 10% of every private
/// workplace in Canada.
const OWNERSHIP: &[u8] = b"
[[abroad.ownership]]
issuer = \"foreign:mexico\"
trade = \"food\"
owner = \"county:26163\"
share_bps = 4000
[[abroad.ownership]]
issuer = \"counties\"
trade = \"food\"
owner = \"foreign:japan\"
share_bps = 500
[[abroad.ownership]]
issuer = \"foreign:canada\"
owner = \"foreign:european_union\"
share_bps = 1000
";

/// Per workplace, its place and trade and the shares its owners hold by their place.
type Holdings = BTreeMap<
    SiteId,
    (
        EconomicLocation,
        EconomicFunction,
        BTreeMap<EconomicLocation, u64>,
    ),
>;

fn holdings(capture: &CapturedEconomicCatalog) -> Holdings {
    let opening = capture.opening();
    let homes: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|h| (h.principal_id, h.location))
        .collect();
    let mut found: Holdings = opening
        .sites
        .iter()
        .map(|s| (s.site_id, (s.location, s.function, BTreeMap::new())))
        .collect();
    for claim in &opening.institutions.ownership {
        let AccountId::Household(holder) = claim.beneficiary else {
            continue;
        };
        if let Some((_, _, held)) = found.get_mut(&claim.issuer_site_id) {
            *held.entry(homes[&holder]).or_default() += claim.shares;
        }
    }
    found
}

/// The companies holding the counties' food workplaces and those holding the rest, each with whether a household of
/// Japan is among its owners (incorporated workplaces pass their claims to their company's payouts).
fn county_companies(capture: &CapturedEconomicCatalog) -> Vec<(bool, bool)> {
    let opening = capture.opening();
    let japan: BTreeSet<_> = opening
        .households
        .iter()
        .filter(|h| h.location == EconomicLocation::Foreign(ForeignCounterpart::Japan))
        .map(|h| AccountId::Household(h.principal_id))
        .collect();
    let food: BTreeSet<_> = opening
        .sites
        .iter()
        .filter(|s| {
            matches!(s.location, EconomicLocation::County(_))
                && s.function == EconomicFunction::Food
        })
        .map(|s| s.site_id)
        .collect();
    let county: BTreeSet<_> = opening
        .sites
        .iter()
        .filter(|s| matches!(s.location, EconomicLocation::County(_)))
        .map(|s| s.site_id)
        .collect();
    let mut companies = BTreeMap::new();
    for claim in &opening.institutions.ownership {
        if let (AccountId::Company(company), true) =
            (claim.beneficiary, county.contains(&claim.issuer_site_id))
        {
            let is_food = companies.entry(company).or_insert(false);
            *is_food |= food.contains(&claim.issuer_site_id);
        }
    }
    opening
        .policies
        .company_payouts
        .iter()
        .filter_map(|payout| {
            let is_food = *companies.get(&payout.company)?;
            let held = payout
                .claims
                .iter()
                .any(|(holder, weight)| *weight > 0 && japan.contains(holder));
            Some((is_food, held))
        })
        .collect()
}

/// `[[abroad.ownership]]` (PER-378): each row's owners hold its share of every private workplace it names, the
/// workplace's own owners the rest, and the designed pair of Wayne and Japan and Canada and Wayne is gone.
#[test]
fn the_ownership_table_abroad_places_its_claims() {
    let wayne: EconomicLocation = "county:26163".parse().expect("Wayne");
    let union = EconomicLocation::Foreign(ForeignCounterpart::EuropeanUnion);
    for defines in [SHIPPED, REBUILT] {
        let mut on = defines.to_vec();
        on.extend_from_slice(OWNERSHIP);
        let on = capture(&on);
        let (mut mexico, mut canada) = (0, 0);
        for (location, function, held) in holdings(&on).into_values() {
            let total: u64 = held.values().sum();
            if total == 0 || matches!(location, EconomicLocation::County(_)) {
                continue;
            }
            assert_eq!(
                total, 10_000,
                "every private workplace abroad is wholly held"
            );
            let share = |at: EconomicLocation| held.get(&at).copied().unwrap_or(0);
            match location {
                EconomicLocation::Foreign(ForeignCounterpart::Mexico)
                    if function == EconomicFunction::Food =>
                {
                    assert_eq!(share(wayne), 4_000, "Wayne holds 40% of Mexico's food");
                    mexico += 1;
                }
                EconomicLocation::Foreign(ForeignCounterpart::Canada) => {
                    assert_eq!(share(union), 1_000, "the union holds 10% of Canada");
                    assert_eq!(share(wayne), 0, "the designed pair is gone");
                    canada += 1;
                }
                _ => assert_eq!(held.len(), 1, "no other workplace is held across a border"),
            }
        }
        assert!(mexico > 0 && canada > 0, "each row abroad names workplaces");
        let companies = county_companies(&on);
        assert!(
            companies.iter().any(|&(food, japan)| food && japan),
            "Japan holds a share of the counties' food companies"
        );
        assert!(
            companies.iter().all(|&(food, japan)| food || !japan),
            "and of no company without food workplaces"
        );
    }
}
