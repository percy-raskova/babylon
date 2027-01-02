//! A year of play with the jails and prisons (ADR450 to ADR452): each period's count of who is held, how organizing
//! inside goes, and every uprising with what it came to. The course is read, never asserted; the counts are.
//!
//! `PRISON_ORDER` says what the organization does with its members' hours: `none` (unless set), `study`, `families`, or
//! `both`, which is the families until they outweigh the force that half would call out, then study. `PRISON_PLACE` is
//! the number of the place (the one with the most people held for each officer unless set), `PRISON_PERIODS` the
//! periods (52 unless set) and `PRISON_SESSION` another session. `PRISON_WORLD=without` plays the same game without its
//! jails and prisons, to read the people at work beside.
//!
//! To compare two supply policies, keep the prisons and use the same session, orders and place in both
//! campaigns. Set `PRISON_PERIODS` to at least 64. From period 50 the shift lines pair each place's paid
//! hours at the last close with the officers and the number needed to rise this period.
//!
//! `cargo test -p babylon-persistence --test national_prison_play -- --ignored --nocapture`
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{
    self, CapturedEconomicCatalog, EconomicCatalogInput, SourceArtifactKind,
};
use babylon_persistence::identity::CampaignId;
use babylon_practice_contract::{
    OrganizerAllocation, OrganizerChoice, OrganizerCommand, OrganizerCommitment, OrganizerInquiry,
    OrganizerMeetingOrder, OrganizerPrisonHours, OrganizerPrisonWork, OrganizerStrikeTerms,
    TreeNodeId,
};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, PlaceMoves};
use babylon_tick::prisons::PRISON;
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Instant;
use uuid::Uuid;

type Live = MaterialReplaySession<HypergraphStore>;

fn env<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::var(name).ok().and_then(|text| text.parse().ok())
}

/// What the organization does with its members' hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    None,
    Study,
    Families,
    Both,
}

/// The fields a line reads of one place.
const FIELDS: [&str; 20] = [
    "officers-open",
    "public-hours",
    "public-hours-open",
    "held",
    "officers",
    "members",
    "families",
    "rises-from",
    "standing",
    "since",
    "rose-with",
    "outside-hours",
    "force-hours",
    "taken",
    "elsewhere",
    "released",
    "moved",
    "freed",
    "dead",
    "deaths",
];

type Place = BTreeMap<&'static str, u64>;

/// Every place by its number.
fn places(game: &Live) -> BTreeMap<u16, Place> {
    let graph = game.graph_session().graph();
    let read = |node, field: &str| -> u64 {
        let value = graph
            .node_attribute(node, &format!("prison/{field}"))
            .expect("the prison's field");
        format!("{value:.0}").parse().expect("a whole number")
    };
    graph
        .nodes(PRISON)
        .into_iter()
        .map(|node| {
            let code = u16::try_from(read(node, "code")).expect("a prison's number");
            let mut place: Place = FIELDS
                .into_iter()
                .map(|field| (field, read(node, field)))
                .collect();
            place.insert("study-hours", read(node, "study-hours"));
            place.insert("family-hours", read(node, "family-hours"));
            (code, place)
        })
        .collect()
}

fn sum(places: &BTreeMap<u16, Place>, field: &str) -> u64 {
    places.values().map(|place| place[field]).sum()
}

/// The doors rule reads the previous close. In particular, a cut at the end of period 50
/// changes who is on duty in period 51, whatever the public offices can pay in period 51.
fn check_shifts(period: u64, before: &BTreeMap<u16, Place>, now: &BTreeMap<u16, Place>) {
    assert_eq!(before.len(), now.len(), "period {period}: place count");
    for (code, place) in now {
        let opening = &before[code];
        let filled = opening["officers-open"];
        let paid = opening["public-hours"];
        let first = opening["public-hours-open"];
        let expected = (filled * paid).checked_div(first).unwrap_or(filled);
        assert_eq!(place["officers"], expected, "period {period}, place {code}");
        if period >= 50 {
            println!(
                "SHIFT {period} place {code} hours {paid}/{first} officers {expected}/{filled} held {} organized {} rises-from {} standing {} since {}",
                place["held"], place["members"], place["rises-from"], place["standing"], place["since"]
            );
        }
    }
}

fn node(slug: &str) -> [u8; 32] {
    let catalog = babylon_practice_contract::doctrine_tree_catalog();
    TreeNodeId::new(slug)
        .ok()
        .and_then(|id| catalog.get(&id))
        .expect("the doctrine tree holds the node")
        .identity()
}

/// The commitment, where the contract admits the act; the refusal is printed.
fn admit(game: &Live, choice: OrganizerChoice) -> Option<OrganizerCommitment> {
    let config = game.material().organizer_config()?;
    let state = game.material().organizer_state()?;
    babylon_practice_contract::admit_organizer(
        config,
        state,
        &OrganizerCommand {
            meeting: OrganizerMeetingOrder::default(),
            allocation: OrganizerAllocation::None,
            campaign_id: config.campaign_id,
            actor_id: config.controlled_actor_id,
            authority_id: config.input_authority_id,
            expected_period: state.period,
            content_digest: config.content_digest,
            resource_digest: babylon_practice_contract::organizer_resource_digest()
                .expect("the resources' digest"),
            nonce: [7; 16],
            choice,
        },
    )
    .map_err(|refused| println!("   refused {refused:?}: {}", short(&choice)))
    .ok()
}

/// The act's name.
fn short(choice: &OrganizerChoice) -> String {
    format!("{choice:?}").chars().take(60).collect()
}

/// The first act of the plan that the contract admits: growth at one county workplace, and the order to the prison once
/// there are members to send.
fn choose(
    game: &Live,
    plan: Plan,
    prison: u16,
    place: &Place,
    workplace: OrganizerStrikeTerms,
) -> Option<OrganizerCommitment> {
    let config = game.material().organizer_config()?;
    let state = game.material().organizer_state()?;
    let to = match plan {
        _ if config.prisons.is_none() => None,
        Plan::None => None,
        Plan::Families => Some(OrganizerPrisonHours::Families),
        // Half of those held take a quarter of them in officers, a shift each, to end by force: two hours for each who
        // is organized. A family gives a shift, so an eighth of the people held is as many families as it takes.
        Plan::Both if place["standing"] == 1 || place["families"] * 8 <= place["held"] => {
            Some(OrganizerPrisonHours::Families)
        }
        Plan::Study | Plan::Both => Some(OrganizerPrisonHours::Study),
    };
    let work = to.map(|to| OrganizerPrisonWork { prison, to });
    if plan == Plan::None {
        return None;
    }
    let mut wishes = Vec::new();
    // The three doctrines a first-year workplace organization takes, as the county election's play does: agitation at
    // work and invitations there wait on them.
    let held = state
        .doctrine
        .as_ref()
        .map_or(0, |book| book.adoptions().len());
    if held < 3 {
        for slug in [
            babylon_practice_contract::WORKPLACE_COMMITTEES,
            babylon_practice_contract::WAGE_DEMANDS,
            babylon_practice_contract::THIRTY_FOR_FORTY,
        ] {
            wishes.push(OrganizerChoice::DeclareDoctrine { node: node(slug) });
        }
    }
    if work.is_some() && state.prison_work != work {
        wishes.push(OrganizerChoice::SendToPrison { work });
    }
    let demand = state.organization.as_ref().and_then(|book| {
        book.organizing_demands
            .iter()
            .find(|row| row.workplace == workplace)
            .map(|row| state.period.saturating_sub(row.period))
    });
    let agitation = config.agitation.as_ref()?;
    let readiness: u32 = state.agitation.as_ref().map_or(0, |book| {
        book.rows()
            .iter()
            .filter(|row| row.cell == agitation.workplace_cell)
            .map(|row| row.units)
            .sum()
    });
    let investigated = state.organization.as_ref().is_some_and(|book| {
        book.investigated_workplaces
            .iter()
            .any(|row| row.workplace == workplace)
    });
    if !investigated {
        wishes.push(OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(
            workplace,
        )));
    }
    if (investigated && demand.is_none()) || readiness >= 8 || demand.is_some_and(|age| age >= 10) {
        wishes.push(OrganizerChoice::OrganizeAt { workplace });
    }
    wishes.push(OrganizerChoice::Agitate {
        site: agitation.workplace_cell,
    });
    wishes.into_iter().find_map(|choice| admit(game, choice))
}

/// Closes one period, and gives the people at work who live in the counties at its close.
fn advance(game: &mut Live, accepted: Option<&OrganizerCommitment>) -> u64 {
    let actions = babylon_practice_contract::organizer_action_batch(
        game.material().organizer_config().expect("the organizer"),
        game.material().organizer_state().expect("the organizer"),
        accepted,
        game.graph_session().session_identity().clone(),
    )
    .expect("the organizer's actions");
    let tick = game
        .prepare_advance_with_organizer(&actions, accepted)
        .expect("a closed period");
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .expect("the period's receipts");
    let moves = PlaceMoves::new(&receipts.adjustments).expect("the period's moves");
    let at_work = receipts
        .staffing_members
        .iter()
        .filter(|row| row.member.residence().to_string().starts_with("county:"))
        .map(|row| moves.closing(row).expect("a member's close").0)
        .sum();
    game.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period publishes");
    at_work
}

/// The game's captured input, or the same game's without its jails and prisons.
fn world() -> EconomicCatalogInput {
    let game = economic_catalog::national_game_catalog_input();
    if std::env::var("PRISON_WORLD").as_deref() != Ok("without") {
        return game;
    }
    let policy = game
        .sources
        .iter()
        .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
        .and_then(|source| std::str::from_utf8(source.bytes()).ok())
        .expect("the game's defines");
    let prisons = include_str!("../../../../content/scenarios/national-rebuilt/prisons.toml");
    assert!(policy.contains(prisons), "the defines hold the prisons");
    let mut input =
        economic_catalog::national_catalog_input_for(policy.replace(prisons, "").as_bytes())
            .expect("the game without its prisons");
    input.duration = game.duration;
    input
}

/// The place with the most people held for each officer at the opening; none in a world without prisons.
fn most_crowded(places: &BTreeMap<u16, Place>) -> Option<u16> {
    places
        .iter()
        .max_by_key(|(_, place)| place["held"] * 1_000 / place["officers"].max(1))
        .map(|(code, _)| *code)
}

#[test]
#[ignore = "a year of play with the jails and prisons, about a minute a period"]
fn a_year_of_play_with_the_jails_and_prisons() {
    let plan = match std::env::var("PRISON_ORDER").as_deref() {
        Ok("study") => Plan::Study,
        Ok("families") => Plan::Families,
        Ok("both") => Plan::Both,
        _ => Plan::None,
    };
    let session =
        std::env::var("PRISON_SESSION").unwrap_or_else(|_| "adjusted/tick-third".to_owned());
    let mut game = CapturedEconomicCatalog::capture_national_campaign(
        world(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from(session.as_str()).expect("session identity"),
        ReplaySeed::new(319),
    )
    .expect("the foundation")
    .into_session()
    .expect("a typed replay session");
    let mut before = places(&game);
    let prison = env("PRISON_PLACE").unwrap_or_else(|| most_crowded(&before).unwrap_or(0));
    println!("PRISON PLAN session {session} order {plan:?} place {prison}");
    let nowhere: Place = FIELDS.into_iter().map(|field| (field, 0)).collect();
    let workplace = game
        .material()
        .organizer_config()
        .expect("the organizer")
        .county_workplaces
        .first()
        .expect("a county workplace")
        .workplace;
    for period in 1..=env("PRISON_PERIODS").unwrap_or(52_u64) {
        let at = Instant::now();
        let accepted = choose(
            &game,
            plan,
            prison,
            before.get(&prison).unwrap_or(&nowhere),
            workplace,
        );
        let at_work = advance(&mut game, accepted.as_ref());
        let now = places(&game);
        check_shifts(period, &before, &now);
        // Those a settlement freed or the State killed stand on the node until the next: count this period's alone.
        let fresh = |field, standing| -> u64 {
            now.values()
                .filter(|place| place["since"] == period && place["standing"] == standing)
                .map(|place| place[field])
                .sum()
        };
        assert_eq!(
            sum(&now, "held")
                + sum(&now, "moved")
                + sum(&now, "released")
                + fresh("freed", 2)
                + fresh("dead", 3),
            sum(&before, "held")
                + sum(&before, "moved")
                + sum(&now, "taken")
                + sum(&now, "elsewhere"),
            "period {period}: everyone is counted once"
        );
        let mut line = format!(
            "PRISONS {period}: held {} officers {} organized {} families {} taken {} | place {prison}: {:?} | choice {:?}",
            sum(&now, "held"),
            sum(&now, "officers"),
            sum(&now, "members"),
            sum(&now, "families"),
            sum(&now, "taken"),
            now.get(&prison).unwrap_or(&nowhere),
            accepted
                .as_ref()
                .map(|act| short(&act.command.choice)),
        );
        for (code, place) in now.iter().filter(|(_, place)| {
            place["standing"] == 1 || (place["standing"] > 1 && place["since"] == period)
        }) {
            let _ = write!(line, "\n   UPRISING at {code}: {place:?}");
        }
        println!(
            "{line}\n   AT WORK {at_work}\n   world {:02x?} in {:?}",
            &game.current_world_hash().expect("the world's hash")[..6],
            at.elapsed()
        );
        before = now;
    }
}
