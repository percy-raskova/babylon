//! The class hypergraph of ADR342: off by default with the shipped bytes, both layers when on.
use super::super::preset;
use super::super::{CapturedEconomicCatalog, EconomicCatalogInput, SourceArtifactKind};
use super::CLASS_RELATIONS;
use crate::checkpoint::{CommittedFullCheckpoint, CommittedResolveTick};
use crate::checkpoint_reference::{Reference, MAX_CHECKPOINT_SECTION_BYTES};
use crate::class_hours_keyframe::ClassHoursKeyframe;
use crate::committed_tick_envelope::{
    CommittedTickRow, MAX_COMMITTED_CHECKPOINT_ROW_BATCH_BYTES,
    MAX_COMMITTED_GRAPH_ROW_BATCH_BYTES, MAX_COMMITTED_TICK_ROWS,
};
use crate::graph_keyframe::{GraphComponentDigests, GraphKeyframe};
use crate::identity::CampaignId;
use crate::material_envelope::{CommittedMaterialTickEnvelope, MAX_COMMITTED_MATERIAL_TICK_BYTES};
use crate::material_runtime::MaterialRuntimeFoundation;
use crate::national_economy::government::{self, GovernmentReader, Known, NotHeld};
use crate::observer_reader::social_graph::{self, SocialNames};
use crate::observer_reader::{SocialTransfer, TieEnd, TieKind};
use crate::organizer_runtime::{self, ClosedFundReceipts, OrganizerSnapshot};
use crate::runtime;
use crate::state_storage::OpeningRegister;
use babylon_bsl::scenario::LoadedScenario;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::{StableElementResolver, StableIdentityError};
use babylon_graph::stable_state::{self, StableGraphState};
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::content_digest;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{
    FinancialInstitutions, PublicBudgetReceipt, PublicTransferTreatment,
};
use babylon_tick::material_replay::{MaterialReplaySession, PreparedMaterialTick};
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::time::Instant;
use uuid::Uuid;

/// The stable graph digest of the shipped national world, computed at 8af0c363 before ADR342.
/// The Minor Outlying Islands opening with nobody (ADR473) then moved it.
/// A business now acts as an organization and carries its cost of money and order (ADR420 and ADR421).
const SHIPPED_GRAPH_DIGEST: &str =
    "a9583c459826221c7c7839a223d1fa73a6e24572409fcd743550a1989188dd57";

const DEFINES: &[u8] = include_bytes!("../../../../../content/scenarios/national/defines.toml");

fn shipped() -> CapturedEconomicCatalog {
    CapturedEconomicCatalog::capture(preset::national_catalog_input(), None)
        .expect("the shipped roster captures")
}

fn with_class() -> CapturedEconomicCatalog {
    let mut defines = DEFINES.to_vec();
    defines.extend_from_slice(b"\n[class_hypergraph]\nenabled = true\n");
    let input = preset::national_catalog_input_for(&defines).expect("the setting parses");
    CapturedEconomicCatalog::capture(input, None).expect("the class world captures")
}

fn load(catalog: &CapturedEconomicCatalog) -> (HypergraphStore, LoadedScenario) {
    let mut graph = HypergraphStore::new();
    let loaded = catalog
        .load_graph(&mut graph)
        .expect("the captured catalog hydrates its graph");
    (graph, loaded)
}

fn digest(graph: &HypergraphStore, loaded: &LoadedScenario) -> String {
    let resolver = StableElementResolver::seal(
        graph,
        &loaded.id,
        &loaded.node_content_ids,
        &loaded.hyperedge_content_ids,
    )
    .expect("the hydrated graph seals");
    let state = stable_state::encode_stable_graph_state(graph, &resolver)
        .expect("the hydrated graph encodes its stable state");
    let mut hex = String::new();
    for byte in state.digest().into_bytes() {
        write!(hex, "{byte:02x}").expect("writing to a string cannot fail");
    }
    hex
}

#[test]
fn the_shipped_world_keeps_its_graph_with_the_setting_off() {
    let catalog = shipped();
    let (graph, loaded) = load(&catalog);
    for kind in ["WORKFORCE", "OWNERS", "CLASS"] {
        assert!(
            !loaded.hyperedge_types.contains_key(kind),
            "the setting is off, so no {kind} hyperedge is seeded"
        );
    }
    assert_eq!(
        digest(&graph, &loaded),
        SHIPPED_GRAPH_DIGEST,
        "the shipped graph moved with the setting off"
    );
}

#[test]
fn declaring_the_class_vocabulary_moves_the_catalog_identity() {
    // Declaring the types unconditionally would change the captured declarations, and the
    // catalog digest covers them. So the declarations are captured only with the setting on.
    let off = shipped();
    let on = with_class();
    assert_ne!(
        off.source(SourceArtifactKind::GraphDeclarations),
        on.source(SourceArtifactKind::GraphDeclarations),
        "the setting on captures the class declarations"
    );
    assert_eq!(
        on.source(SourceArtifactKind::GraphDeclarations),
        Some(preset::CLASS_STRUCTURE),
        "the setting on captures exactly the class declarations"
    );
    assert_ne!(
        off.digest, on.digest,
        "the declarations are part of identity"
    );
}

#[test]
fn the_class_declarations_are_the_company_declarations_and_the_class_block() {
    let company = std::str::from_utf8(preset::COMPANY_STRUCTURE).expect("text");
    let class = std::str::from_utf8(preset::CLASS_STRUCTURE).expect("text");
    let widened = company
        .replace(
            "PARTICIPANT_BODY))",
            "PARTICIPANT_BODY CLASS_BODY REGION COUNTRY LANDLORD HOUSING_COURT LAND PRISON NATION_BODY SETTLER_PROGRAM OWNERS_COUNCIL STREET HOME_MARKET))",
        )
        .replace(
            "(defvocabulary HyperedgeType (ORGANIZATION_BODY COALITION))",
            concat!(
                "(defvocabulary HyperedgeType (ORGANIZATION_BODY COALITION WORKFORCE OWNERS CLASS",
                " TENANCY HOLDERS MORTGAGE HOLDING STRIKE NATION STREET_TRADE HOME_LOAN))"
            ),
        )
        .replace(
            "(manifest founding",
            "(manifest founding\n    (ceiling HyperedgeType/STRIKE :ceiling 260 :max-members 80)",
        );
    let head = widened
        .strip_suffix("))\n")
        .expect("the company declarations close one scenario");
    assert!(
        class.starts_with(head),
        "the class declarations must not drift from the company declarations"
    );
}

/// The household node of each principal, and the staffing cells summed per (workplace, household).
struct Expected {
    homes: BTreeMap<String, EconomicLocation>,
    cells: BTreeMap<(String, String), u64>,
}

fn expected(catalog: &CapturedEconomicCatalog) -> Expected {
    let scope = catalog.input.scenario_id.as_str();
    let mut by_principal = BTreeMap::new();
    let mut homes = BTreeMap::new();
    for household in &catalog.opening.households {
        let name = super::super::graph::local(scope, &household.subject)
            .expect("a household key is local")
            .to_owned();
        by_principal.insert(household.principal_id, name.clone());
        homes.insert(name, household.location);
    }
    let mut cells = BTreeMap::new();
    for pool in &catalog.opening.staffing {
        let workplace = super::super::graph::local(scope, &pool.workplace)
            .expect("a workplace is local")
            .to_owned();
        for member in &pool.members {
            let home = by_principal[&member.member.household_id()].clone();
            *cells.entry((workplace.clone(), home)).or_default() += member.employed;
        }
    }
    Expected { homes, cells }
}

fn names(loaded: &LoadedScenario) -> BTreeMap<NodeId, String> {
    loaded
        .node_content_ids
        .iter()
        .map(|(id, name)| (*id, name.clone()))
        .collect()
}

/// One opening membership value. Money stands on the exact lane, and the opening writes it as
/// zero, so its micro-units compare as a binary64 without loss.
fn read(graph: &HypergraphStore, edge: HyperedgeId, node: NodeId, field: &str) -> f64 {
    if ["workforce/wages", "owners/distributions", "class/income"].contains(&field) {
        let micro_units = graph
            .membership_attribute_currency(edge, node, field)
            .expect("every membership's money is written whole at the opening")
            .micro_units();
        assert!(
            graph.membership_attribute(edge, node, field).is_err(),
            "money stands in no binary64 slot"
        );
        return if micro_units == 0 { 0.0 } else { f64::NAN };
    }
    graph
        .membership_attribute(edge, node, field)
        .expect("every membership is written whole at the opening")
}

/// LUMPEN is the fourth relation; only it says whether its place was banded, and no place is
/// banded before the first period.
fn assert_opening_banding(graph: &HypergraphStore, edge: HyperedgeId, relation: f64) {
    let banded = graph.hyperedge_attribute(edge, "class/banded").ok();
    if (relation - 3.0).abs() < f64::EPSILON {
        assert_eq!(
            banded,
            Some(0.0),
            "no place is banded before the first period"
        );
    } else {
        assert_eq!(banded, None, "only a LUMPEN hyperedge carries its banding");
    }
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one opening is read once and checked layer by layer"
)]
fn the_setting_on_seeds_workforces_owners_and_six_classes_per_place() {
    let catalog = with_class();
    let expected = expected(&catalog);
    let (graph, loaded) = load(&catalog);
    let names = names(&loaded);
    // Layer 1: one WORKFORCE per staffed workplace, each membership its staffing cells.
    let workplaces: BTreeSet<_> = expected.cells.keys().map(|(w, _)| w.clone()).collect();
    let workforces = graph.hyperedges("WORKFORCE");
    assert_eq!(
        workforces.len(),
        workplaces.len(),
        "one WORKFORCE per staffed workplace"
    );
    let mut seen = 0_usize;
    for edge in workforces {
        let members = graph
            .members_of(edge)
            .expect("a seeded hyperedge lists its members");
        let business: Vec<_> = members
            .iter()
            .filter(|m| graph.node_type_of(**m).expect("a member exists") == "BUSINESS")
            .collect();
        assert_eq!(business.len(), 1, "a WORKFORCE holds exactly its workplace");
        let workplace = names[business[0]].clone();
        for member in members.iter().filter(|m| **m != *business[0]) {
            let home = names[member].clone();
            let employed = expected.cells[&(workplace.clone(), home)];
            #[allow(
                clippy::cast_precision_loss,
                reason = "staffing counts are exact in f64"
            )]
            let employed = employed as f64;
            assert!((read(&graph, edge, *member, "workforce/employed") - employed).abs() < 0.5);
            assert!(read(&graph, edge, *member, "workforce/left-out").abs() < f64::EPSILON);
            assert!(read(&graph, edge, *member, "workforce/hours").abs() < f64::EPSILON);
            assert!(read(&graph, edge, *member, "workforce/wages").abs() < f64::EPSILON);
            seen += 1;
        }
    }
    assert_eq!(
        seen,
        expected.cells.len(),
        "every staffing cell reaches its WORKFORCE"
    );
    // OWNERS: one per company with household claimants, a company and its households.
    for edge in graph.hyperedges("OWNERS") {
        let members = graph.members_of(edge).expect("members");
        let companies = members
            .iter()
            .filter(|m| graph.node_type_of(**m).expect("exists") == "ORGANIZATION")
            .count();
        assert_eq!(companies, 1, "an OWNERS hyperedge holds one company");
        assert!(members.len() > 1, "an OWNERS hyperedge holds its owners");
    }
    assert!(
        !graph.hyperedges("OWNERS").is_empty(),
        "the company world has owners"
    );
    // Layer 2: six CLASS hyperedges per place, every household of the place in each.
    let mut places: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (home, location) in &expected.homes {
        if let EconomicLocation::County(county) = location {
            places
                .entry(county.geoid().to_string())
                .or_default()
                .insert(home.clone());
        }
    }
    let classes = graph.hyperedges("CLASS");
    assert_eq!(classes.len(), places.len() * CLASS_RELATIONS.len());
    let mut relations: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
    for edge in classes {
        let fips = graph
            .hyperedge_attribute(edge, "class/county-fips")
            .expect("a class names its place");
        let relation = graph
            .hyperedge_attribute(edge, "class/relation")
            .expect("a class names its relation");
        let place = format!("{fips:05.0}");
        assert_opening_banding(&graph, edge, relation);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "an enum ordinal is a small whole number"
        )]
        relations
            .entry(place.clone())
            .or_default()
            .insert(relation as u64);
        let members: BTreeSet<_> = graph
            .members_of(edge)
            .expect("members")
            .iter()
            .map(|m| names[m].clone())
            .collect();
        assert_eq!(
            members, places[&place],
            "every household of {place} is in each class"
        );
        for member in graph.members_of(edge).expect("members") {
            for field in [
                "class/persons",
                "class/hours",
                "class/income",
                "class/hours-commanded",
                "class/liberal",
                "class/revolutionary",
                "class/fascist",
                "class/stranded",
            ] {
                assert!(
                    read(&graph, edge, member, field).abs() < f64::EPSILON,
                    "the opening writes every class amount as zero"
                );
            }
        }
    }
    assert!(relations
        .values()
        .all(|set| set.len() == CLASS_RELATIONS.len()));
}

#[test]
fn every_class_has_its_own_body() {
    let catalog = with_class();
    let (graph, loaded) = load(&catalog);
    let names = names(&loaded);
    let classes = graph.hyperedges("CLASS");
    let bodies = graph.nodes("CLASS_BODY");
    assert_eq!(bodies.len(), classes.len(), "one body for each class");
    let by_name: BTreeMap<&str, NodeId> = bodies
        .iter()
        .map(|body| (names[body].as_str(), *body))
        .collect();
    for edge in classes {
        let fips = graph
            .hyperedge_attribute(edge, "class/county-fips")
            .expect("a class names its place");
        let relation = graph
            .hyperedge_attribute(edge, "class/relation")
            .expect("a class names its relation");
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "an enum ordinal is a small whole number"
        )]
        let (_, tag) = CLASS_RELATIONS[relation as usize];
        let name = format!("class-body-{fips:05.0}-{tag}");
        let body = by_name[name.as_str()];
        assert_eq!(
            graph
                .node_attribute(body, "class-body/county-fips")
                .expect("its place"),
            fips
        );
        assert_eq!(
            graph
                .node_attribute(body, "class-body/relation")
                .expect("its relation"),
            relation
        );
        for field in [
            "class-body/persons",
            "class-body/hours-given",
            "class-body/hours-commanded",
            "class-body/imperial-rent",
        ] {
            assert!(
                graph
                    .node_attribute(body, field)
                    .expect("written whole")
                    .abs()
                    < f64::EPSILON,
                "{name}: the opening writes every body amount as zero"
            );
        }
    }
}

#[test]
fn the_class_seed_is_deterministic() {
    let catalog = with_class();
    let (first, first_loaded) = load(&catalog);
    let (second, second_loaded) = load(&catalog);
    assert_eq!(
        digest(&first, &first_loaded),
        digest(&second, &second_loaded)
    );
    let again = with_class();
    assert_eq!(
        catalog.digest, again.digest,
        "the class world captures to one identity"
    );
}

/// The stable graph state of a national game's opening, encoded as a foundation stores it.
fn game_graph_state(input: EconomicCatalogInput) -> Result<usize, StableIdentityError> {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    let catalog = CapturedEconomicCatalog::capture_national_campaign(input, campaign)
        .expect("the game captures");
    let (graph, loaded) = load(&catalog);
    let resolver = StableElementResolver::seal(
        &graph,
        &loaded.id,
        &loaded.node_content_ids,
        &loaded.hyperedge_content_ids,
    )
    .expect("the hydrated graph seals");
    stable_state::encode_stable_graph_state(&graph, &resolver)
        .map(|state| state.stored_bytes().len())
}

/// The class game founded as a campaign founds it.
fn class_game_foundation() -> (CampaignId, MaterialRuntimeFoundation) {
    use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    let foundation = CapturedEconomicCatalog::capture_national_campaign(
        preset::national_class_game_catalog_input().expect("the class game"),
        campaign,
    )
    .expect("the class game captures")
    .create_foundation(
        ReplaySessionId::try_from("class/game-founds").expect("stable campaign"),
        ReplaySeed::new(319),
    )
    .expect("the class game founds");
    (campaign, foundation)
}

/// The bytes a family's rows take in a committed period: each row's two lengths, key and payload.
fn body_bytes(rows: &[CommittedTickRow]) -> usize {
    rows.iter()
        .map(|row| 8 + row.key().len() + row.payload().len())
        .sum()
}

/// The class game founds, and its opening has room to grow: the stored graph writes each name once
/// (ADR467), so it takes under a sixth of the bytes its identity covers, which had come within 13%
/// of the 128 MiB bound. A committed period stores nine component digests over the graph's
/// relational rows, which pass 128 MiB here, and a zstd keyframe of the stored form
/// (`committed_material_tick_v4`). The three-period reading of the game is
/// `the_game_reads_its_relations_into_the_class_hypergraph`.
#[test]
fn the_class_game_founds() {
    let limit = stable_state::MAX_STABLE_GRAPH_STATE_BYTES;
    assert_eq!(limit, 134_217_728);
    let game =
        game_graph_state(preset::national_game_catalog_input()).expect("the game's graph encodes");
    let (_, foundation) = class_game_foundation();
    let graph = foundation.graph_foundation();
    let classes = graph.stable_graph_bytes().len();
    let complete = foundation
        .canonical_len()
        .expect("the foundation has a length");
    println!(
        "class game: stable graph state {classes} bytes of {limit}; the game's is {game}; \
         graph foundation {} bytes; complete foundation {complete} bytes",
        graph.canonical_bytes().len()
    );
    // The game carries the class layer (the Director's card of 2026-12-12). Its graph and the whole
    // graph foundation, which adds the resolver's list of names, leave most of their bounds free.
    assert_eq!(game, classes);
    assert!(classes * 6 < limit);
    assert!(graph.canonical_bytes().len() * 4 < 201_326_592);
    let started = Instant::now();
    let state =
        StableGraphState::decode(graph.stable_graph_bytes()).expect("the stored graph decodes");
    let decoded = started.elapsed();
    let identity = state.identity_bytes().expect("the identity is written out");
    println!(
        "class game: the identity covers {} bytes, the stored form takes {classes}, read in {decoded:?}",
        identity.len()
    );
    assert_eq!(
        content_digest::sha256_of(&identity),
        state.digest().into_bytes()
    );
    assert!(classes * 6 < identity.len());
    drop(identity);
    let started = Instant::now();
    let digests = GraphComponentDigests::compose(state.rows()).expect("the graph digests");
    let digested = started.elapsed();
    let relational: u64 = digests
        .components()
        .iter()
        .map(|component| component.body_bytes)
        .sum();
    let (rows, batch) = digests.rows().expect("the digest rows encode");
    let started = Instant::now();
    let keyframe = GraphKeyframe::compose(&state).expect("the graph compresses");
    let compressed = started.elapsed();
    let frame = keyframe.frame.len();
    println!(
        "class game: relational graph rows {relational} bytes; {} digest rows, batch {batch} \
         bytes of {MAX_COMMITTED_GRAPH_ROW_BATCH_BYTES}, digested in {digested:?}; keyframe \
         {frame} bytes of {classes} ({} per thousand), compressed in {compressed:?}",
        rows.len(),
        frame * 1000 / classes
    );
    // The rows a period used to store pass 120 MiB, with one set of books a region; what it stores now is far
    // smaller.
    assert!(relational > 125_829_120);
    assert_eq!(rows.len(), 9);
    assert!(batch <= MAX_COMMITTED_GRAPH_ROW_BATCH_BYTES);
    assert!(frame < classes);
}

/// The bytes one period of the class game takes where a bound is checked before the database.
struct StoredSizes {
    graph_section: usize,
    largest_section: usize,
    graph_rows: usize,
    checkpoint_rows: usize,
    rows: usize,
    complete: usize,
}

/// Prepare one closed period for storage as `advance_and_commit` does, refusing where it would.
fn prepare_for_storage(
    campaign: CampaignId,
    period: u64,
    candidate: &PreparedMaterialTick<HypergraphStore>,
) -> StoredSizes {
    let report = candidate.graph_report();
    let identity = *candidate.identity();
    let stored_form = candidate
        .material()
        .register()
        .stored_form()
        .expect("the register's stored form");
    let register = stored_form.as_ref();
    let receipts = candidate.material().receipt_bytes();
    let tick = CommittedResolveTick::try_from(identity.resolve_tick()).expect("a period");
    let checkpoint = CommittedFullCheckpoint::capture(campaign, tick, report)
        .expect("the period's full checkpoint is captured");
    let mut sections = Vec::new();
    for (section, bytes) in checkpoint
        .sections()
        .iter()
        .zip(checkpoint.exact_section_bytes())
    {
        Reference::capture(section.tag().tag(), bytes)
            .expect("the section fits a stored checkpoint section");
        sections.push(bytes.len());
    }
    let graph = report.result_stable_graph();
    let started = Instant::now();
    let keyframe = GraphKeyframe::compose(graph).expect("the period's graph compresses");
    println!(
        "class game period {period}: keyframe {} bytes of {} in {:?}",
        keyframe.frame.len(),
        graph.stored_bytes().len(),
        started.elapsed()
    );
    let families = runtime::prepare_committed_tick(report)
        .expect("the period's row families are prepared")
        .into_material_families(identity.tick_content_hash())
        .expect("the period's material families");
    let bodies = [
        &families.graph,
        &families.state,
        &families.event,
        &families.choice_receipt,
        &families.checkpoint,
    ]
    .map(|family| (family.len(), body_bytes(family)));
    let envelope = CommittedMaterialTickEnvelope::compose(
        campaign,
        &identity,
        families,
        register,
        receipts,
        Some([0; 32]),
    )
    .expect("the period's complete envelope is composed");
    let sizes = StoredSizes {
        graph_section: graph.stored_bytes().len(),
        largest_section: sections.iter().copied().max().unwrap_or(0),
        graph_rows: bodies[0].1,
        checkpoint_rows: bodies[4].1,
        rows: 1 + bodies.iter().map(|(rows, _)| rows).sum::<usize>(),
        complete: envelope.canonical_bytes().len(),
    };
    println!(
        "class game period {period}: register {} bytes, receipts {} bytes, checkpoint sections \
         {sections:?}, families (rows, bytes) graph, state, event, choice, checkpoint {bodies:?}, \
         {} rows of {MAX_COMMITTED_TICK_ROWS}, complete envelope {} bytes of \
         {MAX_COMMITTED_MATERIAL_TICK_BYTES}",
        register.len(),
        receipts.len(),
        sizes.rows,
        sizes.complete
    );
    sizes
}

/// A period of the class game stores its ledger by reference (PER-412): the register's package names the
/// ledger's frame by its length and SHA-256 and holds none of its bytes, and only the tail's keyframe holds
/// them. Before, the frame was stored inside section 73, compressed with it, in every period: on this game
/// that was 886,293, 948,250 and 965,886 bytes of the package for periods 1 to 3.
fn stores_its_ledger_by_reference(
    period: u64,
    opening: &OpeningRegister,
    register: &MaterialWorldRegister,
) {
    let frame = crate::state_storage::class_hours_frame(register)
        .expect("the frame walks")
        .expect("the class game keeps its ledger");
    let package =
        crate::state_storage::encode_register_with_opening(opening, register, opening.lookup())
            .expect("the period's register encodes");
    let sections = crate::state_storage::stored_sections(&package.package);
    let named = sections.last().expect("the package's sections");
    assert_eq!(
        (named.0, named.2, named.3, named.4),
        (80, frame.len(), content_digest::sha256_of(frame), 0),
        "the package names the ledger and holds none of it"
    );
    let inline = crate::storage_compression::compress_exact(frame, frame.len())
        .expect("the frame compresses")
        .len();
    let keyframe = ClassHoursKeyframe::compose(register)
        .expect("the frame compresses")
        .expect("the class game has a keyframe");
    println!(
        "class game period {period}: register package {} bytes; ledger frame {} bytes, which section 73 \
         would hold in {inline} compressed bytes, named in a 95-byte section header; tail keyframe {} bytes",
        package.package.len(),
        frame.len(),
        keyframe.frame.len()
    );
}

/// Wayne's social graph of a real period holds the class reading's own groups and figures, and every home, workplace and
/// company it names is one of the campaign's.
fn reads_its_social_graph(period: u64, graph: &StableGraphState, names: &SocialNames) {
    let wayne = CountyGeoid::try_from("26163").expect("a county of Michigan");
    let started = Instant::now();
    let read = social_graph::of_period(graph, period, wayne, names).expect("Wayne's social graph");
    let count = |kind| read.ties.iter().filter(|tie| tie.kind == kind).count();
    println!(
        "class game period {period}: Wayne has {} groups, {} ties side by side, {} bought off, {} of extraction, {} \
         pulls, transfer {:?}, read in {:?}",
        read.groups.len(),
        count(TieKind::SideBySide),
        count(TieKind::BoughtOff),
        count(TieKind::Extraction),
        read.pulls.len(),
        read.transfer
            .iter()
            .map(SocialTransfer::phi_micro_hours)
            .collect::<Vec<_>>(),
        started.elapsed()
    );
    let across: Vec<_> = read
        .ties
        .iter()
        .filter(|tie| tie.kind == TieKind::BoughtOff)
        .collect();
    let homes: BTreeSet<_> = read.groups.iter().map(|group| group.home).collect();
    assert!(homes.len() == read.groups.len() && homes.len() > 1);
    let known = |end: &TieEnd| match end {
        TieEnd::Home(home) => homes.contains(home),
        TieEnd::Crew { .. } => true,
    };
    assert!(read
        .ties
        .iter()
        .all(|tie| tie.ends.iter().all(known) && tie.ends[0] != tie.ends[1]));
    let at_work = across.iter().flat_map(|tie| tie.people).flatten();
    let on_the_books = across.iter().flat_map(|tie| &tie.through);
    let sums: (u64, u64) = (
        at_work.map(|people| people.amount).sum(),
        on_the_books.map(|crew| crew.workers.amount).sum(),
    );
    assert_eq!(sums.0, sums.1, "the two sides are everyone who works there");
    assert!(count(TieKind::BoughtOff) > 0 && count(TieKind::Extraction) > 0);
    assert_eq!(read.transfer.len(), 2, "the two classes that are paid");
    assert!(read.acts.is_empty(), "nobody has struck");
}

/// Close the next period, in which the player orders nothing.
fn close_period(
    live: &mut MaterialReplaySession<HypergraphStore>,
) -> PreparedMaterialTick<HypergraphStore> {
    let actions = babylon_practice_contract::organizer_action_batch(
        live.material()
            .organizer_config()
            .expect("the game's organizer"),
        live.material()
            .organizer_state()
            .expect("the organizer's state"),
        None,
        live.graph_session().session_identity().clone(),
    )
    .expect("an ordinary organizer period");
    live.prepare_advance(&actions).expect("a closed period")
}

/// Read a municipal payment from the two books and the actual tick receipts.
fn check_office(
    opening: &MaterialWorldRegister,
    closed: &MaterialWorldRegister,
    receipts: &[PublicBudgetReceipt],
) {
    use babylon_material_circuit::{
        AccountId, CircuitAccounting, PublicAccountId, PublicTransferTreatment,
    };
    use babylon_practice_contract::{LedgerLine, LedgerLineKind};
    let pd = closed.city_pd().expect("the city's force");
    let county = PublicAccountId::from_bytes(pd.config.public_account_id);
    let CircuitAccounting::Monetary(before) = &opening.state().accounting else {
        panic!("money")
    };
    let CircuitAccounting::Monetary(after) = &closed.state().accounting else {
        panic!("money")
    };
    let office = before
        .financial
        .city_office(county)
        .expect("the municipal budget");
    let id = AccountId::Public(office);
    let cash = before.book.cash(id).expect("opening balance").micro_units();
    let remaining = after.book.cash(id).expect("closing balance").micro_units();
    let mut spent = 0;
    let mut paid = 0;
    let mut asked = 0;
    for row in receipts {
        if row.public_account == office {
            assert_eq!(
                row.treatment,
                PublicTransferTreatment::ProviderOperatingGrant
            );
            assert!(
                matches!(row.recipient, AccountId::Site(site) if site.as_bytes() == pd.config.payroll_site_account_id)
            );
            spent += row.paid.micro_units();
        }
        if row.recipient == id {
            assert_eq!(row.public_account, county);
            assert_eq!(row.treatment, PublicTransferTreatment::CityOfficeGrant);
            paid += row.paid.micro_units();
            asked += row.requested.micro_units();
        }
    }
    assert!(spent <= cash);
    assert_eq!(remaining, cash - spent + paid);
    let review = closed.county_review().expect("the county");
    let ledger = crate::organizer_runtime::county_review::ledger_input(closed, review)
        .expect("county ledger");
    let (line, available, limit) = ledger
        .lines
        .iter()
        .find_map(|r| match r.kind {
            LedgerLineKind::CityOffice {
                available_micros,
                limit_micros,
            } => Some((r, available_micros, limit_micros)),
            _ => None,
        })
        .expect("the office is visible");
    let json = serde_json::to_vec(line).expect("the player ledger writes");
    assert_eq!(
        &serde_json::from_slice::<LedgerLine>(&json).expect("the player ledger reads"),
        line
    );
    assert!(line.first_class);
    assert_eq!(available, remaining);
    assert_eq!(asked, line.amount_micros - (cash - spent));
    assert_eq!(available.min(limit), remaining);
    assert!(ledger
        .lines
        .iter()
        .any(|r| r.kind == LedgerLineKind::CityPdPayroll
            && r.amount_micros == pd.config.payroll_micros));
    println!("Municipal office opened with {cash}, spent {spent}, received {paid} of {asked} and closed with {remaining} micros");
}

/// Read one close both as an organizer with no seats and as a full observer.
fn check_requests(
    live: &MaterialReplaySession<HypergraphStore>,
    closed: &MaterialWorldRegister,
    receipts: &MaterialTickReceipts,
    snapshot: &mut OrganizerSnapshot,
) {
    let terms = live.county_government().expect("the commission");
    organizer_runtime::disclose_government(snapshot, live.catalog(), closed, Some(terms))
        .expect("organizer's government");
    organizer_runtime::disclose_closed_fund(snapshot, closed, receipts).expect("payments");
    let known = snapshot.government.as_ref().expect("public record");
    assert_eq!(known.ledger.get(), Err(NotHeld::CountyLedger));

    snapshot.government =
        government::read_page(live.catalog(), closed, terms, &GovernmentReader::Full)
            .expect("observer's government");
    organizer_runtime::disclose_closed_fund(snapshot, closed, receipts).expect("payments");
    assert!(organizer_runtime::closed_fund_answers(closed, receipts, snapshot).expect("receipts"));
    let page = snapshot.government.as_mut().expect("the county");
    let Known::Held(ledger) = &mut page.ledger else {
        panic!("the full observer holds the ledger");
    };
    let spending = ledger.spending.as_mut().expect("closed payments");
    let county = closed.county_review().expect("county").config();
    let expected = receipts.public_budgets.iter().filter(|row| {
        row.public_account.as_bytes() == county.public_account_id
            && !matches!(
                row.treatment,
                PublicTransferTreatment::FederalGrantReturn
                    | PublicTransferTreatment::StateGrantReturn
            )
    });
    assert_eq!(spending.period, closed.completed_tick());
    if spending.period == 1 {
        for label in [
            "Wayne County: Public provisioning (state)",
            "Wayne County: Public provisioning (federal)",
        ] {
            assert!(
                spending
                    .rows
                    .iter()
                    .any(|row| row.label == label && row.paid_micros > 0),
                "{label}"
            );
        }
    }
    // The municipal office asks only for what its money doesn't cover, so it has a row in the periods it asks, and
    // always in the first.
    let office_asked = receipts
        .public_budgets
        .iter()
        .any(|row| row.treatment == PublicTransferTreatment::CityOfficeGrant);
    assert!(office_asked || spending.period > 1);
    assert_eq!(
        spending
            .rows
            .iter()
            .any(|row| row.label == "Municipal offices"),
        office_asked
    );
    assert!(spending
        .rows
        .iter()
        .any(|row| row.label == "City PD payroll"));
    assert!(spending
        .rows
        .iter()
        .map(|row| (row.asked_micros, row.paid_micros, row.cut_micros))
        .eq(expected.map(|row| (
            row.requested.micro_units(),
            row.paid.micro_units(),
            row.unfunded.micro_units()
        ))));
    spending.rows[0].paid_micros += 1;
    assert!(!organizer_runtime::closed_fund_answers(closed, receipts, snapshot).expect("receipts"));
}

/// Check the county totals from both the founded and the decoded campaign.
/// An altered payment can pass a register check alone, never the receipt check.
fn check_county_payments(
    live: &MaterialReplaySession<HypergraphStore>,
    closed: &MaterialWorldRegister,
    receipts: &MaterialTickReceipts,
) {
    let mut snapshot = organizer_runtime::captured_organizer_snapshot(
        live.catalog(),
        closed,
        None,
        live.horizon(),
    )
    .expect("county view");
    organizer_runtime::disclose_closed_fund(&mut snapshot, closed, receipts)
        .expect("closed payments");
    let shown = snapshot
        .county_review
        .as_ref()
        .and_then(|view| view.debt.as_ref())
        .and_then(|debt| debt.payments)
        .expect("the closed ledger");
    assert!(ClosedFundReceipts::kept_by(closed));
    assert_eq!(shown.period, closed.completed_tick());
    let hours = shown.force_hours.expect("the force's time");
    assert!(hours.full > 0 && hours.paid <= hours.full);
    let pd = closed.city_pd().expect("the force");
    let payroll = receipts
        .public_budgets
        .iter()
        .find(|r| {
            r.public_account.as_bytes() == pd.config.public_account_id
                && r.treatment == PublicTransferTreatment::AgencyPayroll
        })
        .expect("the county paid the force");
    assert_eq!(
        (shown.force_asked_micros, shown.force_paid_micros),
        (payroll.requested.micro_units(), payroll.paid.micro_units())
    );
    assert!(
        organizer_runtime::aid_snapshot_matches(live.catalog(), closed, &snapshot)
            .expect("register")
    );
    assert!(organizer_runtime::closed_fund_answers(closed, receipts, &snapshot).expect("receipts"));
    check_requests(live, closed, receipts, &mut snapshot.clone());
    let debt = snapshot
        .county_review
        .as_mut()
        .and_then(|view| view.debt.as_mut())
        .expect("the book");
    debt.payments
        .as_mut()
        .expect("the county's close")
        .relief_paid_micros += 1;
    assert!(
        !organizer_runtime::closed_fund_answers(closed, receipts, &snapshot).expect("receipts")
    );
}

/// Receipt admission already reconciles each payer and recipient with cash.
/// Check the jurisdiction of the payments a real game actually makes.
fn check_grant_returns(financial: &FinancialInstitutions, receipts: &MaterialTickReceipts) {
    use babylon_material_circuit::AccountId;
    let fund = crate::national_economy::fund_account();
    let states: BTreeMap<_, _> = financial
        .locations
        .iter()
        .filter_map(|row| match (row.account, row.location) {
            (AccountId::Public(id), EconomicLocation::County(place)) if id != fund => {
                Some((id, place.geoid().state_fips()))
            }
            _ => None,
        })
        .collect();
    let mut federal = 0;
    let mut state = 0;
    for row in &receipts.public_budgets {
        let AccountId::Public(to) = row.recipient else {
            continue;
        };
        match row.treatment {
            PublicTransferTreatment::FederalGrantReturn => {
                assert!(states.contains_key(&row.public_account));
                assert_eq!(to, fund);
                federal += row.paid.micro_units();
            }
            PublicTransferTreatment::StateGrantReturn => {
                assert_ne!(row.public_account, to);
                assert_eq!(states[&row.public_account], states[&to]);
                state += row.paid.micro_units();
            }
            PublicTransferTreatment::PlaceGrant | PublicTransferTreatment::CityOfficeGrant => {}
            other => panic!("unexpected payment to a public body: {other:?}"),
        }
    }
    let period = receipts.resolve_tick;
    let relief: i128 = receipts
        .public_budgets
        .iter()
        .filter(|r| r.treatment == PublicTransferTreatment::HouseholdIncomeSupport)
        .map(|r| r.paid.micro_units())
        .sum();
    let programs: i128 = receipts
        .public_programs
        .iter()
        .map(|r| r.paid.micro_units())
        .sum();
    let income: i128 = receipts
        .income
        .iter()
        .filter(|r| matches!(r.account, AccountId::Household(_)))
        .map(|r| r.statement.public_transfer_income.micro_units())
        .sum();
    assert_eq!(
        income,
        relief + programs,
        "only household payments reach households"
    );
    println!(
        "Period {period} · federal {federal} · state {state} · relief {relief} · programs {programs} micros"
    );
    if period == 1 {
        assert_eq!(
            (federal, state),
            (0, 0),
            "the opening spends the original caps"
        );
    } else {
        assert!(federal > 0, "unused federal grants must reach the fund");
        assert!(state > 0, "unused state grants must reach other places");
    }
}

/// Read the saved receipts independently of the catalog. Each standing grant
/// must explain exactly one ranked payment, including any unfunded part.
fn grant_payments(
    live: &MaterialReplaySession<HypergraphStore>,
    candidate: &PreparedMaterialTick<HypergraphStore>,
) -> Vec<PublicBudgetReceipt> {
    use babylon_material_circuit::{AccountId, CircuitAccounting};
    let CircuitAccounting::Monetary(economy) = &candidate.material().register().state().accounting
    else {
        panic!("the class game keeps money");
    };
    let fund = crate::national_economy::fund_account();
    let mut expected: BTreeMap<_, _> = economy
        .financial
        .public_allocations
        .iter()
        .filter(|r| r.public_account == fund)
        .map(|r| (r.recipient, (r.priority, r.amount_per_period)))
        .collect();
    assert!(!expected.is_empty());
    let receipts = babylon_tick::material_world::decode_material_receipts(
        candidate.material().receipt_bytes(),
    )
    .expect("the period's financial receipts read");
    check_county_payments(live, candidate.material().register(), &receipts);
    let CircuitAccounting::Monetary(before) = &live.material().state().accounting else {
        panic!("the class game keeps money");
    };
    assert_eq!(
        before
            .book
            .total_cash_and_reserves()
            .expect("opening money"),
        economy
            .book
            .total_cash_and_reserves()
            .expect("closing money")
    );
    check_grant_returns(&economy.financial, &receipts);
    let budgets = receipts.public_budgets;
    check_office(live.material(), candidate.material().register(), &budgets);
    let rows: Vec<_> = budgets
        .iter()
        .filter(|r| r.treatment == PublicTransferTreatment::PlaceGrant)
        .collect();
    for row in &rows {
        assert_eq!(row.public_account, fund);
        assert!(matches!(row.recipient, AccountId::Public(place) if place != fund));
        assert_eq!(
            expected.remove(&row.recipient),
            Some((row.priority, row.requested))
        );
        assert_eq!(
            row.paid.micro_units() + row.unfunded.micro_units(),
            row.requested.micro_units()
        );
    }
    assert!(expected.is_empty());
    let paid: i128 = rows.iter().map(|r| r.paid.micro_units()).sum();
    let short: i128 = rows.iter().map(|r| r.unfunded.micro_units()).sum();
    println!(
        "{} place grants paid {paid} micros with {short} unfunded",
        rows.len()
    );
    budgets
}

/// A game opened from its stored bytes plays the turns the founded game plays: the same graph and
/// the same register, so the same people at work and out of work, and the same identities.
#[test]
fn the_class_game_plays_the_same_periods_from_its_stored_bytes() {
    let (_, foundation) = class_game_foundation();
    let digest = foundation.digest();
    let bytes = foundation
        .export_canonical_bytes()
        .expect("the foundation exports its canonical bytes");
    let mut played = Vec::new();
    let mut founded = foundation.into_session().expect("a typed replay session");
    for _ in 1..=2 {
        let candidate = close_period(&mut founded);
        let graph = candidate.graph_report().result_stable_graph();
        assert_eq!(
            &StableGraphState::decode(graph.stored_bytes()).expect("the period's graph reads"),
            graph
        );
        played.push((
            *candidate.identity(),
            graph.stored_bytes().to_vec(),
            candidate.material().register().digest(),
            grant_payments(&founded, &candidate),
        ));
        founded
            .commit_prepared_and_publish(&mut CollectingSink::default(), candidate, |_, _| {
                Ok::<_, &str>(ReplayCommitDisposition::Committed)
            })
            .expect("the period publishes");
    }
    drop(founded);
    let mut stored = MaterialRuntimeFoundation::decode(&bytes, digest)
        .expect("the stored bytes are admitted")
        .into_session()
        .expect("a typed replay session");
    drop(bytes);
    for (identity, graph, register, grants) in played {
        let candidate = close_period(&mut stored);
        assert_eq!(*candidate.identity(), identity);
        assert_eq!(
            candidate
                .graph_report()
                .result_stable_graph()
                .stored_bytes(),
            graph
        );
        assert_eq!(candidate.material().register().digest(), register);
        assert_eq!(grant_payments(&stored, &candidate), grants);
        stored
            .commit_prepared_and_publish(&mut CollectingSink::default(), candidate, |_, _| {
                Ok::<_, &str>(ReplayCommitDisposition::Committed)
            })
            .expect("the period publishes");
    }
}

/// The class game's first three periods are ready to be stored: each one's nine checkpoint
/// sections, six row families and complete envelope pass every bound that is checked before the
/// database. The graph
/// family and the checkpoint family now name the graph by digest, within 64 MiB each. Each stored register also gives the
/// organizer evidence a reopening reads, with the State's tree and the detention act in its City PD.
#[test]
fn the_class_game_prepares_its_first_periods_for_storage() {
    let (campaign, foundation) = class_game_foundation();
    let names = SocialNames::of(
        foundation.graph.stable_resolver().scenario_scope(),
        foundation
            .graph_foundation()
            .content_bundle()
            .economic_catalog()
            .expect("the class game's catalog"),
    );
    let mut live = foundation.into_session().expect("a typed replay session");
    let opening =
        OpeningRegister::from_opening(live.material()).expect("the game's opening is admitted");
    for period in 1..=3 {
        let candidate = close_period(&mut live);
        let sizes = prepare_for_storage(campaign, period, &candidate);
        stores_its_ledger_by_reference(period, &opening, candidate.material().register());
        reads_its_social_graph(
            period,
            candidate.graph_report().result_stable_graph(),
            &names,
        );
        assert!(sizes.largest_section <= MAX_CHECKPOINT_SECTION_BYTES);
        // The graph's section, stored with each name once, is far inside the bound.
        assert!(sizes.graph_section * 6 < MAX_CHECKPOINT_SECTION_BYTES);
        assert!(sizes.graph_rows <= MAX_COMMITTED_GRAPH_ROW_BATCH_BYTES);
        assert!(sizes.checkpoint_rows <= MAX_COMMITTED_CHECKPOINT_ROW_BATCH_BYTES);
        assert!(sizes.rows <= MAX_COMMITTED_TICK_ROWS);
        assert!(sizes.complete <= MAX_COMMITTED_MATERIAL_TICK_BYTES);
        live.commit_prepared_and_publish(&mut CollectingSink::default(), candidate, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("the period publishes");
    }
}

/// The class game's stored foundation is admitted as an observer's reader admits it: its canonical
/// bytes decode to the same foundation, whose catalog holds the organizer's strike terms, and the
/// admission answers to the stored header and graph identities.
#[test]
fn the_class_game_s_foundation_is_admitted_from_its_stored_bytes() {
    let (_, foundation) = class_game_foundation();
    let digest = foundation.digest();
    let spec = foundation.spec().clone();
    let graph = content_digest::sha256_of(foundation.graph_foundation().canonical_bytes());
    let source = content_digest::sha256_of(
        foundation
            .graph_foundation()
            .content_bundle()
            .canonical_bytes(),
    );
    let bytes = foundation
        .export_canonical_bytes()
        .expect("the foundation exports its canonical bytes");
    drop(foundation);
    let admitted = crate::economic_content::admit_economic_content(
        &spec.preset_id,
        spec.duration,
        &spec.content_digest,
        &digest,
        1,
        &bytes,
    )
    .expect("the stored class game is admitted");
    assert_eq!(admitted.digest(), digest);
    assert_eq!(admitted.preset_id(), "national-world");
    assert!(admitted
        .economic_catalog()
        .organizer_config()
        .is_some_and(|organizer| organizer.strike.is_some()));
    assert_eq!(admitted.validate_graph(&graph, &source), Ok(()));
}
