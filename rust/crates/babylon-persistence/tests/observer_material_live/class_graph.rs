//! One county's class hypergraph (ADR342) read from committed periods through the observer.
//!
//! The Michigan control seeds no class hypergraph, so its campaign proves the refusals at the
//! price of an ordinary fixture. The stored reading itself needs the country with
//! `[class_hypergraph]` on: one period of it takes several minutes, so that test is ignored
//! with the other national live tests. `BABYLON_POSTGRES_LIVE_FOCUS=class_graph` of
//! `tools/run_rust_postgres.sh` selects the tests of this file, among them three periods of the
//! class game (the twelve-trade country with the organizer and the layer on).
use super::support::DisposableTarget;
use super::{
    CampaignId, DurableMaterialRuntime, MichiganContentPreset, MichiganDeliveryPreset,
    ObserverEconomyError, ObserverEconomyReader, ObserverVisibility, Uuid,
};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::geography::CountyGeoid;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::material_runtime::MaterialRuntimeError;
use babylon_persistence::michigan_material::MichiganMaterialCatalog;
use babylon_persistence::observer_reader::{
    ClassRelation, CountyClassGraph, CountyRentCache, CountyRentHours,
};
use babylon_tick::material_world::ClassHoursReference;
use postgres::Client;
use std::collections::BTreeSet;

const WAYNE_FIPS: u64 = 26163;

fn wayne() -> CountyGeoid {
    CountyGeoid::try_from("26163").expect("Wayne County, Michigan")
}

fn full_observer(target: &mut DisposableTarget) -> ObserverEconomyReader {
    super::provision_observer_role(&target.writer)
        .expect("the test database provisions the observer role");
    let config = target.login("babylon_observer", "classes");
    ObserverEconomyReader::connect(&config, ObserverVisibility::FullObserver)
        .expect("the test database accepts the connection")
}

/// Close and commit one period, returning the hexadecimal tick content hash of its frame.
fn commit_period(runtime: &mut DurableMaterialRuntime) -> String {
    let actions = runtime
        .next_action_batch()
        .expect("an ordinary period has its action batch");
    let identity = runtime
        .advance_and_commit(&mut CollectingSink::default(), &actions)
        .expect("the prepared tick advances and commits");
    super::identity_hex(*identity.tick_content_hash().as_bytes())
}

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime and committed material ticks"]
fn a_campaign_without_the_class_hypergraph_refuses_the_county_reading() {
    let mut target = DisposableTarget::create();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0034_2c1a_5501));
    let catalog = MichiganMaterialCatalog::from_defines_toml(include_str!(
        "../../../../../content/scenarios/michigan/defines.toml"
    ))
    .expect("the authored input admits the derived value");
    let foundation = MichiganContentPreset::new_campaign(MichiganDeliveryPreset::Standard)
        .create_foundation(&catalog)
        .expect("the authored catalog builds the foundation");
    let digest = super::identity_hex(foundation.digest());
    let mut runtime = DurableMaterialRuntime::create(&target.writer, campaign, foundation)
        .expect("the test database creates the fixture campaign");
    let tick_hash = commit_period(&mut runtime);
    let observer = full_observer(&mut target);
    let read = |tick, foundation: &str, hash: &str| {
        observer.county_class_graph_for_frame(campaign, tick, wayne(), foundation, hash)
    };
    assert_eq!(
        read(1, &digest, &tick_hash),
        Err(ObserverEconomyError::ClassHypergraphNotCaptured)
    );
    assert_eq!(
        read(0, &digest, &tick_hash),
        Err(ObserverEconomyError::TickAbsent),
        "the founding boundary stores no graph snapshot"
    );
    assert_eq!(
        read(2, &digest, &tick_hash),
        Err(ObserverEconomyError::TickAbsent)
    );
    assert_eq!(
        read(1, &digest, &"0".repeat(64)),
        Err(ObserverEconomyError::SourceChanged)
    );
    assert_eq!(
        read(1, &"0".repeat(64), &tick_hash),
        Err(ObserverEconomyError::SourceChanged)
    );
    assert_eq!(
        observer.county_rent_for_frame(
            campaign,
            1,
            wayne(),
            &digest,
            &tick_hash,
            &mut CountyRentCache::default()
        ),
        Ok(None),
        "a missing class layer cannot supply measured zero hours"
    );
    // A world without the class layer keeps no ledger keyframe (PER-412).
    let kept: i64 = target
        .writer
        .connect(postgres::NoTls)
        .expect("the test database accepts the connection")
        .query_one(
            "SELECT count(*) FROM babylon_state.class_hours_keyframe_v1 WHERE campaign_id=$1::uuid",
            &[campaign.as_uuid()],
        )
        .expect("the count query returns one row")
        .get(0);
    assert_eq!(kept, 0, "a Michigan period stores no class-hours keyframe");
    super::install_reader_role(&target.writer).expect("reader grants");
    let preview_config = target.login("babylon_reader", "classpreview");
    let preview = ObserverEconomyReader::connect(&preview_config, ObserverVisibility::KnownPreview)
        .expect("the test database accepts the connection");
    assert_eq!(
        preview.county_class_graph_for_frame(campaign, 1, wayne(), &digest, &tick_hash),
        Err(ObserverEconomyError::Authority)
    );
}

/// One membership amount as the exact integer the reading wrote; printing a binary64 integer
/// to no decimals gives its exact digits.
fn integer(value: f64) -> u64 {
    assert!(
        value >= 0.0 && value.fract() == 0.0,
        "every class amount is a nonnegative integer, found {value}"
    );
    format!("{value:.0}")
        .parse()
        .expect("an exact integer prints as digits")
}

fn households(graph: &HypergraphStore, hyperedge: HyperedgeId) -> Vec<NodeId> {
    graph
        .members_of(hyperedge)
        .expect("the hyperedge exists")
        .into_iter()
        .filter(|member| graph.node_type_of(*member).expect("the member exists") == "HOUSEHOLD")
        .collect()
}

fn field(graph: &HypergraphStore, hyperedge: HyperedgeId, member: NodeId, name: &str) -> u64 {
    // Money stands on the membership's exact Currency lane.
    if ["workforce/wages", "owners/distributions", "class/income"].contains(&name) {
        let amount = graph
            .membership_attribute_currency(hyperedge, member, name)
            .expect("the membership carries the amount");
        return u64::try_from(amount.micro_units()).expect("a class amount fits its reader");
    }
    integer(
        graph
            .membership_attribute(hyperedge, member, name)
            .expect("the membership carries the field"),
    )
}

/// The sum of one field over the memberships of Wayne's households in every hyperedge of a type.
fn wayne_total(graph: &HypergraphStore, homes: &BTreeSet<NodeId>, kind: &str, name: &str) -> u64 {
    graph
        .hyperedges(kind)
        .into_iter()
        .flat_map(|hyperedge| {
            households(graph, hyperedge)
                .into_iter()
                .filter(|member| homes.contains(member))
                .map(move |member| field(graph, hyperedge, member, name))
        })
        .sum()
}

/// The stored reading must equal the committed session's own graph, summed without the reader.
fn assert_matches_session(read: &CountyClassGraph, graph: &HypergraphStore) {
    let mut homes = BTreeSet::new();
    let mut classes = 0;
    for hyperedge in graph.hyperedges("CLASS") {
        let attribute = |name| {
            integer(
                graph
                    .hyperedge_attribute(hyperedge, name)
                    .expect("a class hyperedge carries its relation and place"),
            )
        };
        if attribute("class/county-fips") != WAYNE_FIPS {
            continue;
        }
        classes += 1;
        let relation = usize::try_from(attribute("class/relation")).expect("a relation ordinal");
        let node = read.classes[relation];
        assert_eq!(node.relation, ClassRelation::ALL[relation]);
        let members = households(graph, hyperedge);
        let sum = |name| -> u64 {
            members
                .iter()
                .map(|member| field(graph, hyperedge, *member, name))
                .sum()
        };
        assert_eq!(node.persons, sum("class/persons"));
        assert_eq!(node.hours, sum("class/hours"));
        assert_eq!(node.income_micros, sum("class/income"));
        assert_eq!(
            node.hours_commanded_micros,
            sum("class/hours-commanded") * 1_000_000
        );
        assert_eq!(
            node.banded.is_some(),
            node.relation == ClassRelation::Lumpen
        );
        homes.extend(members);
    }
    assert_eq!(classes, 6, "Wayne has its six class hyperedges");
    assert_eq!(
        read.households,
        u64::try_from(homes.len()).expect("a count")
    );
    let group_sum = |amount: fn(&_) -> u64| -> u64 { read.workforces.iter().map(amount).sum() };
    // The old country has a single wage per workplace. The game splits pay by trade.
    // In both openings the class totals must agree with the workforce rows (ADR425).
    let [workers, aristocracy, _, _, owners, _] = &read.classes;
    let waged = workers.persons + aristocracy.persons;
    assert!(waged > 0, "Wayne has wage earners");
    assert_eq!(workers.persons, group_sum(|group| group.left_out));
    assert_eq!(waged + owners.persons, group_sum(|group| group.employed));
    assert_eq!(
        workers.income_micros + aristocracy.income_micros,
        group_sum(|group| group.wages_micros)
    );
    for (name, read_total) in [
        ("workforce/employed", group_sum(|group| group.employed)),
        ("workforce/left-out", group_sum(|group| group.left_out)),
        ("workforce/hours", group_sum(|group| group.hours)),
        ("workforce/wages", group_sum(|group| group.wages_micros)),
    ] {
        assert_eq!(
            read_total,
            wayne_total(graph, &homes, "WORKFORCE", name),
            "{name} over Wayne's households"
        );
    }
    assert!(
        read.workforces
            .iter()
            .any(|group| group.key.function.is_some()),
        "a workplace of the opening is found by its graph name"
    );
    let distributions = read
        .owners
        .iter()
        .map(|owner| owner.distributions_micros)
        .chain(read.other_owners.map(|rest| rest.distributions_micros))
        .sum::<u64>();
    assert_eq!(
        distributions,
        wayne_total(graph, &homes, "OWNERS", "owners/distributions")
    );
    assert!(read.links.iter().all(|link| link.households > 0));
}

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime; one national period, several minutes"]
fn the_country_with_classes_reads_wayne_as_its_committed_graph_holds_it() {
    let mut target = DisposableTarget::create();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0034_2c1a_5502));
    let mut defines =
        include_bytes!("../../../../../content/scenarios/national/defines.toml").to_vec();
    defines.extend_from_slice(b"\n[class_hypergraph]\nenabled = true\n");
    let input = economic_catalog::national_catalog_input_for(&defines).expect("the setting parses");
    let foundation = CapturedEconomicCatalog::capture(input, None)
        .expect("the national world captures")
        .create_foundation(
            ReplaySessionId::try_from("class/national-database").expect("session identity"),
            ReplaySeed::new(37),
        )
        .expect("the country with classes builds the foundation");
    let digest = super::identity_hex(foundation.digest());
    let mut runtime = DurableMaterialRuntime::create(&target.writer, campaign, foundation)
        .expect("the country is created in the owned database");
    let tick_hash = commit_period(&mut runtime);
    let observer = full_observer(&mut target);
    let read = observer
        .county_class_graph_for_frame(campaign, 1, wayne(), &digest, &tick_hash)
        .expect("the committed period stores Wayne's class hypergraph");
    assert_eq!(read.county, wayne());
    assert_matches_session(&read, runtime.session().graph_session().graph());
    assert_eq!(
        read.classes[0].persons, 0,
        "the ten-trade opening pays the workplace average and the transfer reaches every Wayne wage earner"
    );
    assert_eq!(
        observer.county_class_graph_for_frame(campaign, 1, wayne(), &digest, &"0".repeat(64)),
        Err(ObserverEconomyError::SourceChanged)
    );
}

/// The class game in a database: the twelve-trade country with the organizer's campaign and the
/// class hypergraph on is founded, three periods are committed, Wayne's class hypergraph is read
/// from each through the observer, and the campaign is reopened at its third period.
///
/// The class layer's ledger is kept for the last two periods alone (PER-412): the first period
/// is read from its stored form, the tail's keyframe cannot be deleted, the reopen rebuilds the
/// tail register exactly, and a tail without its keyframe refuses the reopen.
///
/// The game's committed graph rows (188 MB) and its graph checkpoint section (112 MB) fit their
/// stored bounds since the ceremony of 2026-12-11 raised them to 256 MiB and 128 MiB.
#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime; three periods of the class game, about a quarter of an hour"]
fn the_class_game_keeps_three_periods_and_reads_wayne_from_the_last_two() {
    let mut target = DisposableTarget::create();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    let input = economic_catalog::national_class_game_catalog_input()
        .expect("the class game's input parses");
    let foundation = CapturedEconomicCatalog::capture_national_campaign(input, campaign)
        .expect("the class game captures")
        .create_foundation(
            ReplaySessionId::try_from("class/game-database").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the class game builds the foundation");
    let foundation_digest = foundation.digest();
    let digest = super::identity_hex(foundation_digest);
    let mut runtime = DurableMaterialRuntime::create(&target.writer, campaign, foundation)
        .expect("the class game is created in the owned database");
    let observer = full_observer(&mut target);
    let mut recorded = Vec::new();
    let mut hashes = Vec::new();
    for tick in 1..=3 {
        let tick_hash = commit_period(&mut runtime);
        let read = observer
            .county_class_graph_for_frame(campaign, tick, wayne(), &digest, &tick_hash)
            .unwrap_or_else(|error| panic!("period {tick} does not read Wayne: {error:?}"));
        recorded.push(recorded_hours(&read));
        assert_eq!(read.county, wayne());
        assert_matches_session(&read, runtime.session().graph_session().graph());
        assert!(read.classes[0].persons > 0, "Wayne has a proletariat");
        assert!(
            read.classes[1].persons > 0,
            "Wayne has a labour aristocracy"
        );
        println!(
            "CLASS GAME DB {tick}: committed, Wayne read with {} households",
            read.households
        );
        hashes.push(tick_hash);
    }
    check_retained_graphs(&observer, campaign, &digest, &hashes);
    let tail = runtime.session().material();
    let tail_digest = tail.digest();
    let tail_bytes = tail.canonical_bytes().to_vec();
    let tail_ledger = tail
        .class_hours_framed()
        .expect("the tail register walks")
        .expect("the class game's register carries the ledger");
    drop(runtime);
    let mut writer = target
        .writer
        .connect(postgres::NoTls)
        .expect("the test database accepts the connection");
    assert_ledger_kept_for_the_last_two(&mut writer, campaign, tail_ledger);
    // The first period's ledger is gone; the observer reads every period from its stored form.
    observer
        .committed_material_receipts(campaign, 1)
        .expect("the first period is read from its stored form");
    let refused = writer
        .execute(
            "DELETE FROM babylon_state.class_hours_keyframe_v1 WHERE campaign_id=$1::uuid AND resolve_tick=3",
            &[campaign.as_uuid()],
        )
        .expect_err("the delete guard refuses the tail's ledger keyframe");
    assert_eq!(
        refused.as_db_error().map(postgres::error::DbError::message),
        Some("class_hours_keyframe_tail_delete"),
        "unexpected refusal {refused:?}"
    );
    let reopened = DurableMaterialRuntime::open(&target.writer, campaign, foundation_digest)
        .expect("the class game is reopened at its third period");
    assert_eq!(reopened.session().completed_tick(), 3);
    let rebuilt = reopened.session().material();
    assert!(
        rebuilt.class_hours_kept(),
        "the reopen rebuilds the tail's ledger"
    );
    assert_eq!(rebuilt.digest(), tail_digest);
    assert!(
        rebuilt.canonical_bytes() == tail_bytes.as_slice(),
        "the reopen rebuilds the tail register exactly"
    );
    check_rent_after_reopen(&observer, campaign, &digest, &hashes, &recorded);
    drop(reopened);
    // Past the guard, a tail without its ledger keyframe cannot be followed.
    writer
        .batch_execute(&format!(
            "ALTER TABLE babylon_state.class_hours_keyframe_v1 DISABLE TRIGGER class_hours_keyframe_delete_guard_v1; \
             DELETE FROM babylon_state.class_hours_keyframe_v1 WHERE campaign_id='{campaign}'::uuid AND resolve_tick=3; \
             ALTER TABLE babylon_state.class_hours_keyframe_v1 ENABLE TRIGGER class_hours_keyframe_delete_guard_v1",
            campaign = campaign.as_uuid(),
        ))
        .expect("the test database applies the setup statement");
    let result = DurableMaterialRuntime::open(&target.writer, campaign, foundation_digest);
    assert!(
        matches!(&result, Err(MaterialRuntimeError::InvalidCheckpoint)),
        "a tail without its ledger keyframe must refuse the reopen, got {:?}",
        result.as_ref().err()
    );
}

fn check_retained_graphs(
    observer: &ObserverEconomyReader,
    campaign: CampaignId,
    digest: &str,
    hashes: &[String],
) {
    // Committing the third period dropped the first period's keyframe: the class
    // reading is kept for the last two periods alone.
    assert_eq!(
        observer.county_class_graph_for_frame(campaign, 1, wayne(), digest, &hashes[0]),
        Err(ObserverEconomyError::ClassHypergraphPeriodNotKept)
    );
    for (tick, hash) in [(2, &hashes[1]), (3, &hashes[2])] {
        let read = observer
            .county_class_graph_for_frame(campaign, tick, wayne(), digest, hash)
            .unwrap_or_else(|error| panic!("period {tick} no longer reads Wayne: {error:?}"));
        assert_eq!(read.county, wayne());
    }
}

/// The full class graph when the committed period still holds a keyframe.
fn recorded_hours(reading: &CountyClassGraph) -> CountyRentHours {
    let mut total = CountyRentHours::default();
    for class in &reading.classes {
        total.given += class.hours_given_micros.expect("recorded hours") / 1_000_000;
        total.commanded += class.hours_commanded_micros / 1_000_000;
        total.transfer += class.imperial_rent_micros.expect("recorded transfer") / 1_000_000;
    }
    total
}

/// The first close now survives only as authenticated node rows.
fn check_rent_after_reopen(
    reader: &ObserverEconomyReader,
    campaign: CampaignId,
    foundation: &str,
    hashes: &[String],
    recorded: &[CountyRentHours],
) {
    let mut cache = CountyRentCache::default();
    let mut read = |tick_hash: &str| {
        reader.county_rent_for_frame(campaign, 3, wayne(), foundation, tick_hash, &mut cache)
    };
    let cold = read(&hashes[2])
        .expect("authenticated closes")
        .expect("Wayne rent");
    assert_eq!(cold.opening, recorded[0].transfer);
    assert_eq!(cold.current, recorded[2]);
    assert_eq!(
        cold.loss, None,
        "three closes cannot measure an annual fall"
    );
    assert_eq!(read(&hashes[1]), Err(ObserverEconomyError::SourceChanged));
    assert_eq!(read(&hashes[2]), Ok(Some(cold)));
}

/// The ledger keyframes left after three periods: periods 2 and 3, and the tail's names the
/// ledger frame its register ends with. Prints the stored sizes for the ceremony's record.
fn assert_ledger_kept_for_the_last_two(
    writer: &mut Client,
    campaign: CampaignId,
    tail: ClassHoursReference,
) {
    let rows = writer
        .query(
            "SELECT k.resolve_tick, k.codec, k.decoded_length, k.decoded_sha256, octet_length(k.frame), \
             octet_length(m.register_storage_bytes) \
             FROM babylon_state.class_hours_keyframe_v1 k JOIN babylon_state.material_tick_v3 m \
             USING (campaign_id, resolve_tick) WHERE k.campaign_id=$1::uuid ORDER BY k.resolve_tick",
            &[campaign.as_uuid()],
        )
        .expect("the keyframe query reads");
    let ticks: Vec<i64> = rows.iter().map(|row| row.get(0)).collect();
    assert_eq!(
        ticks,
        [2, 3],
        "committing period 3 deleted the first period's keyframe"
    );
    for row in &rows {
        assert_eq!(row.get::<_, i16>(1), 1, "zstd");
        println!(
            "CLASS GAME DB {}: ledger keyframe {} bytes of {}; register package {} bytes",
            row.get::<_, i64>(0),
            row.get::<_, i32>(4),
            row.get::<_, i64>(2),
            row.get::<_, i32>(5),
        );
    }
    let last = &rows[1];
    assert_eq!(
        u64::try_from(last.get::<_, i64>(2)).expect("a positive length"),
        tail.framed_length
    );
    assert_eq!(last.get::<_, &[u8]>(3), tail.sha256.as_slice());
}
