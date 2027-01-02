//! The labour of the regions abroad (ADR392): the game measures what each region sends the country and how its
//! people live, a region breaks away once its movement outweighs what going along leaves them, and a mod shuts a
//! region through the same fields.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{AccountId, CircuitAccounting, PublicAccountId, SiteId};
use babylon_persistence::economic_catalog::{
    self, CapturedEconomicCatalog, EconomicCatalogError, ModRules, SourceArtifactKind,
};
use babylon_persistence::identity::CampaignId;
use babylon_tick::hunger;
use babylon_tick::labour_access;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, MaterialTickReceipts};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

type Live = MaterialReplaySession<HypergraphStore>;

/// The game's own defines with one change, and the mods after its rules.
fn capture(
    change: (&str, &str),
    mods: &ModRules,
) -> Result<CapturedEconomicCatalog, EconomicCatalogError> {
    let game = economic_catalog::national_game_catalog_input();
    let defines = game
        .sources
        .iter()
        .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
        .expect("the game's defines")
        .bytes();
    let defines = std::str::from_utf8(defines).expect("the defines are text");
    assert!(defines.contains(change.0), "{change:?}");
    CapturedEconomicCatalog::capture_national_campaign_with_mods(
        economic_catalog::national_catalog_input_for(
            defines.replacen(change.0, change.1, 1).as_bytes(),
        )?,
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
        mods,
    )
}

fn advance(live: &mut Live) -> MaterialTickReceipts {
    let actions = babylon_practice_contract::organizer_action_batch(
        live.material()
            .organizer_config()
            .expect("the game's organizer"),
        live.material()
            .organizer_state()
            .expect("current organizer"),
        None,
        live.graph_session().session_identity().clone(),
    )
    .expect("an ordinary organizer period");
    let tick = live.prepare_advance(&actions).expect("a closed period");
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .expect("the period's receipts");
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period publishes");
    receipts
}

/// The graph holds a whole number as a binary64; printing it to no decimals gives its exact digits.
fn whole(value: f64) -> u64 {
    format!("{value:.0}").parse().expect("a whole number")
}

/// How unevenly each household that opens with a figure of its own shares its food (ADR393 H2).
fn spreads_of_food(live: &Live) -> BTreeSet<u64> {
    let graph = live.graph_session().graph();
    let homes = graph.nodes("HOUSEHOLD").into_iter();
    homes
        .filter_map(|node| graph.node_attribute(node, hunger::FOOD_SPREAD).ok())
        .map(whole)
        .collect()
}

/// One field of each region's node, by region.
fn read(live: &Live, field: &str) -> BTreeMap<ForeignCounterpart, u64> {
    let graph = live.graph_session().graph();
    let read = |node, field| {
        whole(
            graph
                .node_attribute(node, field)
                .expect("the region's field"),
        )
    };
    let nodes = graph.nodes(labour_access::REGION);
    let by_code: BTreeMap<_, _> = ForeignCounterpart::ALL
        .into_iter()
        .zip(1..)
        .map(|(region, code)| {
            let node = nodes
                .iter()
                .find(|node| read(**node, labour_access::CODE) == code)
                .expect("a node for each region");
            (region, read(*node, field))
        })
        .collect();
    assert_eq!(nodes.len(), by_code.len());
    by_code
}

/// No change to the game's defines.
const AS_SHIPPED: (&str, &str) = ("[abroad.politics]", "[abroad.politics]");

/// A mod that, in period 2, leaves China a quarter of what it sends and shuts Mexico out, and that lets India's
/// movement grow to half its people in period 3.
const MOD: &str = r#"(rule mod-test/shut-two
  :role mechanic
  :evidence designed
  :material-basis "A test mod: from period 2 China sends the country a quarter and Mexico nothing."
  :fuel 128
  (anchor :after metabolism)
  (bindings
    (binding period :tick)
    (binding shipped :field region/shipped-grams)
    (binding code :field region/code))
  (when (and (= period 1) (or (= code 2) (= code 3))))
  (effects
    (update-node self region/limited (set 1))
    (update-node self region/limit-grams (set (if (= code 3) (floor (/ (* shipped 2500) 10000)) 0)))))

(rule mod-test/india-organizes
  :role mechanic
  :evidence designed
  :material-basis "A test mod: after period 2 half of India's people are in its movement."
  :fuel 128
  (anchor :after metabolism)
  (bindings
    (binding period :tick)
    (binding persons :field region/persons)
    (binding code :field region/code))
  (when (and (= period 2) (= code 5)))
  (effects
    (update-node self region/members (set (floor (/ persons 2))))))
"#;

fn session(mods: &ModRules) -> Live {
    opened(capture(AS_SHIPPED, mods).expect("the game with a mod captures"))
}

fn opened(game: CapturedEconomicCatalog) -> Live {
    game.create_foundation(
        ReplaySessionId::try_from("labour/access").expect("a stable name"),
        ReplaySeed::new(319),
    )
    .expect("the foundation")
    .into_session()
    .expect("a typed session")
}

/// The first period, before the mod's limits act: every region sends goods, and the home measures are of the size they should be.
fn an_open_world(live: &Live) -> (BTreeMap<ForeignCounterpart, u64>, [u64; 3]) {
    let sent = read(live, labour_access::SHIPPED_GRAMS);
    assert!(
        sent.values().all(|grams| *grams > 0),
        "every region sends the country goods: {sent:?}"
    );
    let since = read(live, labour_access::LIMITED_SINCE);
    assert!(since.values().all(|period| *period == 0), "{since:?}");
    let home = home(live);
    // Of 330 million residents about half are at work, a person pays from some tens to some hundreds of dollars a
    // period for food and clothes, and most go without none of them.
    let [at_work, paid, without] = home;
    assert!((100_000_000..250_000_000).contains(&at_work), "{home:?}");
    assert!((10_000_000..5_000_000_000).contains(&paid), "{home:?}");
    assert!(without < 165_000_000, "{home:?}");
    (sent, home)
}

/// China sends at most the quarter the mod leaves it, Mexico nothing, and no other region is limited.
fn only_the_mods_regions_are_limited(live: &Live, before: &BTreeMap<ForeignCounterpart, u64>) {
    let mut limited = read(live, labour_access::LIMITED);
    let sent = read(live, labour_access::SHIPPED_GRAMS);
    let limits = read(live, labour_access::LIMIT_GRAMS);
    let [china, mexico] = [ForeignCounterpart::China, ForeignCounterpart::Mexico];
    assert_eq!(
        (limited.remove(&china), limited.remove(&mexico)),
        (Some(1), Some(1))
    );
    assert!(limited.values().all(|on| *on == 0), "{limited:?}");
    assert_eq!(limits[&china], before[&china] * 2_500 / 10_000);
    assert!((1..=limits[&china]).contains(&sent[&china]), "{sent:?}");
    assert_eq!(sent[&mexico], 0, "the mod shut Mexico out");
}

/// A limited region keeps what stood in its last open period, and an open one goes on being measured.
fn a_limited_region_keeps_its_last_open_period(
    live: &Live,
    (sent_before, home_before): &(BTreeMap<ForeignCounterpart, u64>, [u64; 3]),
) {
    let [since, open, sent, rent, at_work, paid, without] = [
        labour_access::LIMITED_SINCE,
        labour_access::OPEN_GRAMS,
        labour_access::SHIPPED_GRAMS,
        labour_access::OPEN_RENT,
        labour_access::OPEN_AT_WORK,
        labour_access::OPEN_NEEDS_PAID,
        labour_access::OPEN_WENT_WITHOUT,
    ]
    .map(|field| read(live, field));
    let now = home(live);
    for region in ForeignCounterpart::ALL {
        let shut = [ForeignCounterpart::China, ForeignCounterpart::Mexico].contains(&region);
        let expected = if shut {
            (2, sent_before[&region], *home_before)
        } else {
            (0, sent[&region], now)
        };
        assert_eq!(
            (
                since[&region],
                open[&region],
                [at_work[&region], paid[&region], without[&region]]
            ),
            expected,
            "{region:?}"
        );
        assert!(!shut || rent[&region] > 0, "the rent of period 1");
    }
}

/// Mexico's workplaces and the counties', by the game's opening.
fn mexican_and_home_sites() -> [BTreeSet<SiteId>; 2] {
    let captured = capture(AS_SHIPPED, &ModRules::default()).expect("the game captures");
    let sites = |held: fn(&EconomicLocation) -> bool| {
        captured
            .opening()
            .sites
            .iter()
            .filter(|site| held(&site.location))
            .map(|site| site.site_id)
            .collect()
    };
    [
        sites(|at| *at == EconomicLocation::Foreign(ForeignCounterpart::Mexico)),
        sites(|at| matches!(at, EconomicLocation::County(_))),
    ]
}

/// What the counties' workplaces asked of Mexico's makers in a period, and what they were sold: the rows, those
/// that asked for anything, and those sold anything.
fn asked_of_mexico(
    receipts: &MaterialTickReceipts,
    [mexico, home]: &[BTreeSet<SiteId>; 2],
) -> [usize; 3] {
    let rows: Vec<_> = receipts
        .procurement
        .iter()
        .filter(|row| mexico.contains(&row.supplier_site_id) && home.contains(&row.buyer_site_id))
        .collect();
    [
        rows.len(),
        rows.iter().filter(|row| row.desired_quantity > 0).count(),
        rows.iter().filter(|row| row.admitted_quantity > 0).count(),
    ]
}

/// What India's workplaces paid their owners in a period, in micro-units: to those in India, and to those elsewhere.
fn paid_to_owners_of_india(receipts: &MaterialTickReceipts) -> [i128; 2] {
    let captured = capture(AS_SHIPPED, &ModRules::default()).expect("the game captures");
    let india = EconomicLocation::Foreign(ForeignCounterpart::India);
    let opening = captured.opening();
    let sites: BTreeSet<_> = opening
        .sites
        .iter()
        .filter(|site| site.location == india)
        .map(|site| site.site_id)
        .collect();
    // India's households, and its government, which owns the public workplaces.
    let there: BTreeSet<_> = opening
        .institutions
        .locations
        .iter()
        .filter(|row| row.location == india)
        .map(|row| row.account)
        .chain(
            opening
                .households
                .iter()
                .filter(|row| row.location == india)
                .map(|row| AccountId::Household(row.principal_id)),
        )
        .collect();
    let mut paid = [0; 2];
    for row in &receipts.distributions {
        if sites.contains(&row.issuer_site_id) {
            paid[usize::from(!there.contains(&row.beneficiary))] += row.paid.micro_units();
        }
    }
    paid
}

/// What buyers were sold by makers that no restocking row of theirs names: the orders and the units. Every such order
/// is one of a buyer in a county from a maker in another or the same one, with what it asked within its room.
fn sold_beside_the_rows(live: &Live, receipts: &MaterialTickReceipts) -> [u64; 2] {
    let CircuitAccounting::Monetary(economy) = &live.material().state().accounting else {
        panic!("the country is monetary");
    };
    let rows: BTreeSet<_> = economy
        .recurring
        .as_ref()
        .expect("a recurring economy")
        .replenishment
        .iter()
        .map(|row| {
            (
                row.buyer_site_id,
                row.supplier_site_id,
                row.good_id,
                row.unit_id,
            )
        })
        .collect();
    let [_, home] = mexican_and_home_sites();
    let mut sold = [0; 2];
    for row in &receipts.procurement {
        let key = (
            row.buyer_site_id,
            row.supplier_site_id,
            row.good_id,
            row.unit_id,
        );
        if rows.contains(&key) {
            continue;
        }
        assert!(home.contains(&row.buyer_site_id) && home.contains(&row.supplier_site_id));
        assert!(
            row.desired_quantity > 0,
            "it stands only where it was asked"
        );
        assert!(row.on_hand + row.outstanding_inbound + row.desired_quantity <= row.target_stock);
        sold[0] += u64::from(row.admitted_quantity > 0);
        sold[1] += row.admitted_quantity;
    }
    sold
}

/// Who holds a region, and the hours its people give, over the whole people.
fn each_region_is_held_and_works(live: &Live) {
    let holders = read(live, labour_access::HOLDER);
    assert_eq!(holders[&ForeignCounterpart::India], 2, "rulers on a cut");
    assert_eq!(holders[&ForeignCounterpart::China], 1, "its own owners");
    let given = read(live, labour_access::HOURS_GIVEN);
    let persons = read(live, labour_access::PERSONS);
    for (region, hours) in &given {
        // A person gives from some hours a week to a full week's work, over the whole people.
        let each = hours / persons[region].max(1);
        assert!((20..160).contains(&each), "{region:?}: {each} hours");
    }
}

/// ADR471 G5: a government abroad that owes nothing holds no more than one period of its budget, beside what the
/// period that closed brought in.
fn no_government_hoards(live: &Live, abroad: &BTreeSet<PublicAccountId>) {
    let CircuitAccounting::Monetary(economy) = &live.material().state().accounting else {
        panic!("the game has money");
    };
    let mut free_of_debt = 0;
    for book in &economy.financial.debt_books {
        let account = book.public_account();
        let owed = book.owed().expect("a sum of debts").micro_units();
        if owed > 0 || !abroad.contains(&account) {
            continue;
        }
        free_of_debt += 1;
        let cash = economy.book.cash(AccountId::Public(account));
        let held = cash.expect("its cash").micro_units() - book.receipts().micro_units();
        let rows = economy.financial.public_allocations.iter();
        let budget: i128 = rows
            .filter(|row| row.public_account == account)
            .map(|row| row.amount_per_period.micro_units())
            .sum();
        assert!(held <= budget, "{account:?} holds {held} beyond {budget}");
    }
    assert!(free_of_debt > 6, "{free_of_debt} owe nothing");
}

/// The governments that pass on what they don't need: the regions' twelve, and no county.
fn governments_abroad(game: &CapturedEconomicCatalog) -> BTreeSet<PublicAccountId> {
    let market = game.opening().market_clearing.as_ref();
    let debt = market.and_then(|market| market.public_debt.as_ref());
    let borrowers = &debt.expect("the game has public debt").borrowers;
    assert_eq!(borrowers.len(), 13, "the regions and Wayne County");
    let passing = borrowers.iter().filter(|row| row.passes_on);
    let abroad: BTreeSet<_> = passing.map(|row| row.account).collect();
    assert_eq!(abroad.len(), 12);
    abroad
}

/// A mod shuts China and Mexico: each sends only what is left from the period it acts in, and keeps its last open
/// period's measures. India's movement, which the mod grew, then outweighs its police: the region changes hands, sends
/// nothing, and gives its hours to the movements that still fight.
#[test]
fn a_region_sends_only_what_a_rule_leaves_from_the_period_it_acts() {
    let mods = ModRules::from_files(vec![("abroad.bsl".into(), MOD.into())])
        .expect("the mod file reads as rules");
    let sites = mexican_and_home_sites();
    let mut live = session(&mods);
    assert_eq!(
        spreads_of_food(&live),
        BTreeSet::from([1_110, 1_150, 1_580, 1_655, 2_650]),
        "the households of the five regions whose undernourished are published"
    );
    let [rows, asked, sold] = asked_of_mexico(&advance(&mut live), &sites);
    assert!(
        asked > 0 && sold > 0,
        "{rows} rows, {asked} asked, {sold} sold"
    );
    let before = an_open_world(&live);
    let second = advance(&mut live);
    assert_eq!(
        asked_of_mexico(&second, &sites),
        [rows, 0, 0],
        "nobody orders what the shut lane cannot carry"
    );
    let open = paid_to_owners_of_india(&second);
    println!("owners in India and elsewhere were paid {open:?} micro-units before the break");
    assert!(open.iter().all(|paid| *paid > 0), "{open:?}");
    only_the_mods_regions_are_limited(&live, &before.0);
    a_limited_region_keeps_its_last_open_period(&live, &before);
    each_region_is_held_and_works(&live);

    let broken = paid_to_owners_of_india(&advance(&mut live));
    println!("and {broken:?} in the period of the break");
    assert!(
        broken[0] > 0 && broken[1] == 0,
        "no owner elsewhere is paid from the period it breaks away: {broken:?}"
    );
    let [holder, cause, since, sent, members] = [
        labour_access::HOLDER,
        labour_access::CAUSE,
        labour_access::LIMITED_SINCE,
        labour_access::SHIPPED_GRAMS,
        labour_access::MEMBERS,
    ]
    .map(|field| read(&live, field)[&ForeignCounterpart::India]);
    assert_eq!(
        [holder, cause, since, sent],
        [3, 1, 3, 0],
        "its working people hold it, through its own movement"
    );
    let mexico = |live: &_, field| read(live, field)[&ForeignCounterpart::Mexico];
    assert_eq!(
        mexico(&live, labour_access::MEMBERS),
        0,
        "no movement opens in Mexico"
    );

    let receipts = advance(&mut live);
    let [orders, units] = sold_beside_the_rows(&live, &receipts);
    assert!(
        orders > 100 && units > orders,
        "with two regions gone, buyers at home turn to other makers: {orders} orders of {units} units"
    );
    println!("BESIDE-THE-ROWS {orders} orders of {units} units");
    let hours = members * 2;
    let sent = read(&live, labour_access::SENT_HOURS);
    assert_eq!(sent[&ForeignCounterpart::India], hours);
    assert_eq!(sent.values().sum::<u64>(), hours, "one region has won");
    assert_eq!(
        mexico(&live, labour_access::AID_HOURS),
        hours / 5,
        "five movements still fight and share it"
    );
}

/// Left to themselves the regions keep sending: at the opening no movement is near its police, and nothing in the
/// first periods reads the calendar. Their governments pass on what they don't need.
#[test]
fn no_region_breaks_away_at_the_opening() {
    let game = capture(AS_SHIPPED, &ModRules::default()).expect("the game captures");
    let abroad = governments_abroad(&game);
    let mut live = opened(game);
    advance(&mut live);
    for _ in 0..2 {
        advance(&mut live);
        no_government_hoards(&live, &abroad);
    }
    let limited = read(&live, labour_access::LIMITED);
    assert!(limited.values().all(|on| *on == 0), "{limited:?}");
    let [members, fielded, police] = [
        labour_access::MEMBERS,
        labour_access::MOVEMENT_HOURS,
        labour_access::POLICE_HOURS,
    ]
    .map(|field| read(&live, field)[&ForeignCounterpart::India]);
    assert!(members > 0 && fielded == members * 2, "{members} {fielded}");
    assert!(police > fielded, "{police} hours of police to {fielded}");
}

/// The counties' people at work, what a person paid for needed goods and the people who went without one, as the
/// country's node keeps them.
fn home(live: &Live) -> [u64; 3] {
    let graph = live.graph_session().graph();
    let countries = graph.nodes(labour_access::COUNTRY);
    let [country] = countries[..] else {
        panic!("one country: {countries:?}");
    };
    let read = |field| whole(graph.node_attribute(country, field).expect("the measure"));
    [
        read(labour_access::AT_WORK),
        read(labour_access::NEEDS_PAID),
        read(labour_access::WENT_WITHOUT),
    ]
}

/// A table that the rules could not play is refused when the game is captured.
#[test]
fn a_politics_that_cannot_be_played_is_refused() {
    for change in [
        ("recruit_hours = 4", "recruit_hours = 0"),
        ("police_bps = 230", "police_bps = 10001"),
        ("    \"mexico\",\n", "    \"atlantis\",\n"),
        ("    \"mexico\",\n", "    \"india\",\n"),
        (
            "movements_open = [\n",
            "movements_open = [\n    \"china\",\n",
        ),
    ] {
        assert!(capture(change, &ModRules::default()).is_err(), "{change:?}");
    }
}
