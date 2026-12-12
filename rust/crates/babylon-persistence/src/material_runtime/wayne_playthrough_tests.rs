//! The first playable Wayne organizer campaign, played as the client plays it (PER-389 playtest seed).
//!
//! One national game (the shipped `national-world` campaign: the adjusted country with the Wayne organizer)
//! is founded under a named replay session and played through the durable runtime the session protocol
//! drives: each period the organizer's snapshot is read, every choice the client offers is previewed, a
//! scripted player picks one with the meeting's answers, the command is admitted, and the period is
//! advanced and committed to PostgreSQL. The shipped runtime founds every national game under the one
//! session name `national-world`; this run takes the name from `BABYLON_PLAYTHROUGH_SESSION` so the three
//! names of the economy criteria runs (`adjusted/national-tick`, `adjusted/tick-read`,
//! `adjusted/tick-third`) can be played. Nothing is asserted beyond the runtime's own refusals: each
//! period writes one JSON line to `BABYLON_PLAYTHROUGH_OUT`.
//!
//! Run, one database per run (bootstrapped with `babylon-runtime bootstrap`):
//! `BABYLON_RUNTIME_DSN=... BABYLON_PLAYTHROUGH_SESSION=adjusted/national-tick
//! BABYLON_PLAYTHROUGH_LINE=mass-line BABYLON_PLAYTHROUGH_OUT=/tmp/p.jsonl cargo test --release
//! -p babylon-persistence --lib wayne_playthrough -- --ignored --nocapture`.
//! `BABYLON_PLAYTHROUGH_PERIODS` sets the periods (52 by default).

use std::collections::BTreeSet;
use std::io::Write as _;
use std::time::Instant;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{AccountId, CircuitAccounting, OrganizationAccountId};
use babylon_practice_contract::{
    doctrine_tree_catalog, OrganizerAidKind, OrganizerAllocation, OrganizerChoice,
    OrganizerCommand, OrganizerHearingOffer, OrganizerInquiry, OrganizerMeetingOrder,
    OrganizerPreview, TreeKind, ORGANIZER_MAX_ASKED_STEPS,
};
use babylon_tick::material_staffing::EMPLOYED_POPULATION;
use postgres::Config;
use serde_json::{json, Value};
use uuid::Uuid;

use super::DurableMaterialRuntime;
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use crate::organizer_runtime::OrganizerSnapshot;

/// The campaign of every run: each run has its own database.
const CAMPAIGN: u128 = 0x0026_1631_7036;
/// The game's seed, as the runtime founds it.
const SEED: i64 = 319;
/// Wayne County, Michigan.
const WAYNE: &str = "26163";
/// A call standing this many periods without a win is withdrawn.
const STRIKE_PATIENCE: u64 = 6;

/// The three trunks the run can play, root first.
const MASS_LINE: [&str; 3] = [
    "social-investigation",
    "from-the-masses-to-the-masses",
    "serve-the-people",
];
const DEMOCRATIC_CENTRALISM: [&str; 3] = [
    "binding-meetings",
    "criticism-and-self-criticism",
    "closed-cells",
];
const TRADE_UNION_ECONOMISM: [&str; 3] =
    ["workplace-committees", "wage-demands", "thirty-for-forty"];

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn line_nodes(line: &str) -> [&'static str; 3] {
    match line {
        "mass-line" => MASS_LINE,
        "democratic-centralism" => DEMOCRATIC_CENTRALISM,
        "trade-union" => TRADE_UNION_ECONOMISM,
        other => panic!("unknown line {other}: mass-line, democratic-centralism or trade-union"),
    }
}

fn slug_of(identity: [u8; 32]) -> String {
    doctrine_tree_catalog()
        .nodes()
        .find(|node| node.id.identity(TreeKind::Doctrine) == identity)
        .map_or_else(|| "unknown".to_owned(), |node| node.id.to_string())
}

/// One choice the client offers, its card label, and the allocation the client drafts for it.
struct Offer {
    label: String,
    choice: OrganizerChoice,
    allocation: OrganizerAllocation,
}

/// Every choice the client's board and doctrine reading offer for this snapshot, sited and allocated as the
/// client drafts them.
fn offers(
    snapshot: &OrganizerSnapshot,
    review_key: Option<babylon_practice_contract::PositionKey>,
) -> Vec<Offer> {
    let view = &snapshot.view;
    let none = OrganizerAllocation::None;
    let mut out = vec![
        (
            "inquiry-work-lost",
            OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
            none,
        ),
        (
            "inquiry-maintenance",
            OrganizerChoice::Inquiry(OrganizerInquiry::MaintenanceReceived),
            none,
        ),
        ("reinforce", OrganizerChoice::Reinforce, none),
        ("hold", OrganizerChoice::Hold, none),
        ("pause-standing", OrganizerChoice::PauseStanding, none),
        ("resume-standing", OrganizerChoice::ResumeStanding, none),
        (
            "call-strike-1",
            OrganizerChoice::CallStrike { asked_steps: 1 },
            none,
        ),
        (
            "call-strike-4",
            OrganizerChoice::CallStrike { asked_steps: 4 },
            none,
        ),
        (
            "call-strike-8",
            OrganizerChoice::CallStrike {
                asked_steps: ORGANIZER_MAX_ASKED_STEPS,
            },
            none,
        ),
        ("withdraw-strike", OrganizerChoice::WithdrawStrike, none),
    ]
    .into_iter()
    .map(|(label, choice, allocation)| Offer {
        label: label.to_owned(),
        choice,
        allocation,
    })
    .collect::<Vec<_>>();
    let [workplace, neighbourhood] = view.agitation.map_or([0, 1], |notice| {
        [notice.workplace_cell, notice.neighbourhood_cell]
    });
    out.push(Offer {
        label: "agitate-workplace".to_owned(),
        choice: OrganizerChoice::Agitate { site: workplace },
        allocation: none,
    });
    out.push(Offer {
        label: "agitate-neighbourhood".to_owned(),
        choice: OrganizerChoice::Agitate {
            site: neighbourhood,
        },
        allocation: none,
    });
    let collection = snapshot
        .collection
        .as_ref()
        .map(|preview| {
            preview
                .initial_cash_micros
                .max(preview.maximum_cash_micros.min(1_000_000))
        })
        .unwrap_or(1_000_000);
    out.push(Offer {
        label: "collect".to_owned(),
        choice: OrganizerChoice::Collect,
        allocation: OrganizerAllocation::Collection {
            target_cash_micros: collection.max(1),
        },
    });
    for (label, choice, kind) in [
        (
            "local-aid",
            OrganizerChoice::LocalAid,
            OrganizerAidKind::Local,
        ),
        (
            "remote-aid",
            OrganizerChoice::RemoteAid,
            OrganizerAidKind::Remote,
        ),
    ] {
        let allocation = snapshot.aid.iter().find(|aid| aid.kind == kind).map_or(
            OrganizerAllocation::Aid {
                food_quantity: 1,
                cash_micros: 0,
            },
            |aid| OrganizerAllocation::Aid {
                food_quantity: aid.initial_food_quantity,
                cash_micros: aid.initial_cash_micros.max(0),
            },
        );
        out.push(Offer {
            label: label.to_owned(),
            choice,
            allocation,
        });
    }
    if view.hearing.is_some() {
        for (label, offer) in [
            ("hearing-claimant-only", OrganizerHearingOffer::ClaimantOnly),
            ("hearing-joint-minutes", OrganizerHearingOffer::JointMinutes),
        ] {
            out.push(Offer {
                label: label.to_owned(),
                choice: OrganizerChoice::InviteToHearing(offer),
                allocation: none,
            });
        }
    }
    if let Some(key) = review_key {
        out.push(Offer {
            label: "review-contact".to_owned(),
            choice: OrganizerChoice::ReviewContact(key),
            allocation: none,
        });
    }
    for node in doctrine_tree_catalog().nodes() {
        out.push(Offer {
            label: format!("declare:{}", node.id),
            choice: OrganizerChoice::DeclareDoctrine {
                node: node.id.identity(TreeKind::Doctrine),
            },
            allocation: none,
        });
    }
    out
}

fn command(
    runtime: &DurableMaterialRuntime,
    choice: OrganizerChoice,
    allocation: OrganizerAllocation,
    meeting: OrganizerMeetingOrder,
    nonce: u64,
) -> OrganizerCommand {
    let register = runtime.session().material();
    let config = register
        .organizer_config()
        .expect("the game has an organizer");
    let state = register.organizer_state().expect("the organizer's state");
    let mut bytes = [0_u8; 16];
    bytes[..8].copy_from_slice(&nonce.to_be_bytes());
    bytes[8..].copy_from_slice(&state.period.to_be_bytes());
    OrganizerCommand {
        campaign_id: config.campaign_id,
        actor_id: config.controlled_actor_id,
        authority_id: config.input_authority_id,
        expected_period: state.period,
        content_digest: config.content_digest,
        resource_digest: babylon_practice_contract::organizer_resource_digest()
            .expect("the resource digest"),
        nonce: bytes,
        choice,
        allocation,
        meeting,
    }
}

/// The organization's own account, in micros, from the material book.
fn organization_cash(runtime: &DurableMaterialRuntime) -> Option<i128> {
    let register = runtime.session().material();
    let account = register
        .organizer_config()?
        .collection
        .as_ref()?
        .organization_account_id;
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        return None;
    };
    economy
        .book
        .cash(AccountId::Organization(OrganizationAccountId::from_bytes(
            account,
        )))
        .ok()
        .map(|cash| cash.micro_units())
}

/// Every account's cash and every reserve of the book, in micros: criterion 1 holds it each turn.
fn total_money(runtime: &DurableMaterialRuntime) -> Option<String> {
    let CircuitAccounting::Monetary(economy) = &runtime.session().material().state().accounting
    else {
        return None;
    };
    economy
        .book
        .total_cash_and_reserves()
        .ok()
        .map(|total| total.micro_units().to_string())
}

/// The members at work after the close, by where they live: the counties, Wayne, abroad, a dependency;
/// and the people at work at the organizer's own workplace.
fn people_at_work(runtime: &DurableMaterialRuntime, workplace_site: [u8; 32]) -> Value {
    let session = runtime.session();
    let graph = session.graph_session().graph();
    let resolver = session.graph_session().stable_resolver();
    let wayne = format!("county:{WAYNE}");
    let (mut counties, mut in_wayne, mut abroad, mut dependency, mut at_workplace) =
        (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    for binding in session.labor().bindings() {
        let here = binding.pool().site_id().as_bytes() == workplace_site;
        for member in binding.members() {
            let StableElementKey::Node { local_name, .. } = member.subject() else {
                continue;
            };
            let Ok(node) = resolver.node_handle_by_local_name(local_name) else {
                continue;
            };
            let employed =
                GraphSubstrate::node_attribute(graph, node, EMPLOYED_POPULATION).unwrap_or(0.0);
            let residence = member.member().residence().to_string();
            if residence.starts_with("county:") {
                counties += employed;
                if residence == wayne {
                    in_wayne += employed;
                }
            } else if residence.starts_with("foreign:") {
                abroad += employed;
            } else {
                dependency += employed;
            }
            if here {
                at_workplace += employed;
            }
        }
    }
    json!({
        "counties": counties.round(),
        "wayne_residents": in_wayne.round(),
        "abroad": abroad.round(),
        "dependency": dependency.round(),
        "organizer_workplace": at_workplace.round(),
    })
}

fn truncated(text: String, limit: usize) -> String {
    if text.len() <= limit {
        return text;
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…[{} bytes]", &text[..end], text.len())
}

/// What the run records of the snapshot: the view without its long lists, which are counted.
fn view_record(snapshot: &OrganizerSnapshot) -> Value {
    let mut view = serde_json::to_value(&snapshot.view).expect("the view serializes");
    if let Value::Object(map) = &mut view {
        for key in ["observations", "receipts", "positions"] {
            if let Some(Value::Array(rows)) = map.get_mut(key) {
                let kept: Vec<Value> = rows.iter().rev().take(6).cloned().collect();
                *rows = kept;
            }
        }
        for key in ["content_digest", "resource_digest", "authority_id"] {
            map.remove(key);
        }
    }
    json!({
        "view": view,
        "city_pd_encounters": serde_json::to_value(&snapshot.city_pd_encounters).unwrap_or(Value::Null),
        "pending": snapshot.pending.is_some(),
        "aid": snapshot.aid.len(),
        "pending_aid": snapshot.pending_aid.len(),
        "aid_resolutions": serde_json::to_value(&snapshot.aid_resolutions).unwrap_or(Value::Null),
        "collection": serde_json::to_value(&snapshot.collection).unwrap_or(Value::Null),
        "collection_resolutions": serde_json::to_value(&snapshot.collection_resolutions).unwrap_or(Value::Null),
        "county_review": snapshot.county_review.as_ref().map(|review| json!({
            "roster_period": review.roster_period,
            "first_session_period": review.first_session_period,
        })),
    })
}

/// The State's side as god mode shows it: City PD's tree, detentions and visits.
fn city_pd_record(runtime: &DurableMaterialRuntime) -> Value {
    let Some(pd) = runtime.session().material().city_pd() else {
        return Value::Null;
    };
    json!({
        "attempts": pd.attempts.len(),
        "state": truncated(format!("{:?}", pd.state), 1500),
        "state_tree": truncated(format!("{:?}", pd.state_tree), 3000),
        "detention": truncated(format!("{:?}", pd.detention), 3000),
    })
}

/// The scripted player: what the run remembers between periods.
#[derive(Default)]
struct Player {
    strike_since: Option<u64>,
    base_turn: u64,
    /// Whether the organization has answered the county's hearing.
    heard: bool,
}

fn open(
    previews: &[(
        String,
        OrganizerChoice,
        OrganizerAllocation,
        Result<OrganizerPreview, String>,
    )],
    label: &str,
) -> Option<(OrganizerChoice, OrganizerAllocation)> {
    previews
        .iter()
        .find_map(|(name, choice, allocation, preview)| {
            (name == label && matches!(preview, Ok(p) if p.refusal.is_none()))
                .then_some((*choice, *allocation))
        })
}

impl Player {
    /// Pick the period's choice: the line's next node when it can be declared, then the strike, then
    /// agitation at the workplace while readiness is low, then the base loop.
    fn choose(
        &mut self,
        line: [&str; 3],
        snapshot: &OrganizerSnapshot,
        previews: &[(
            String,
            OrganizerChoice,
            OrganizerAllocation,
            Result<OrganizerPreview, String>,
        )],
    ) -> (OrganizerChoice, OrganizerAllocation, &'static str) {
        let view = &snapshot.view;
        let period = view.period;
        let held: BTreeSet<String> = view
            .doctrine
            .as_ref()
            .map(|notice| notice.held.iter().map(|row| row.node.to_string()).collect())
            .unwrap_or_default();
        // The county hearing comes first while it is open: a declaration resolved in the hearing's period
        // is admitted and then refused at the close (`hearing.rs` counts the declaration's hours against
        // the body's promised hours), and the campaign cannot advance again.
        if !self.heard {
            if let Some((choice, allocation)) = open(previews, "hearing-joint-minutes") {
                self.heard = true;
                return (choice, allocation, "answer the county hearing once");
            }
        }
        if let Some(next) = line.iter().find(|slug| !held.contains(**slug)) {
            if let Some((choice, allocation)) = open(previews, &format!("declare:{next}")) {
                return (choice, allocation, "declare the line's next node");
            }
        }
        let standing = view.strike.and_then(|notice| notice.call);
        match (standing, self.strike_since) {
            (Some(call), None) => self.strike_since = Some(call.called_period),
            (None, Some(_)) => self.strike_since = None,
            _ => {}
        }
        if let (Some(_), Some(since)) = (standing, self.strike_since) {
            if period.saturating_sub(since) >= STRIKE_PATIENCE {
                if let Some((choice, allocation)) = open(previews, "withdraw-strike") {
                    return (choice, allocation, "withdraw a call that has not won");
                }
            }
        }
        if standing.is_none() {
            for label in ["call-strike-8", "call-strike-4", "call-strike-1"] {
                if let Some((choice, allocation)) = open(previews, label) {
                    return (choice, allocation, "call the largest ask readiness allows");
                }
            }
        }
        let readiness = view
            .agitation
            .map_or(0, |notice| notice.workplace_readiness);
        if readiness < u32::from(ORGANIZER_MAX_ASKED_STEPS) {
            if let Some((choice, allocation)) = open(previews, "agitate-workplace") {
                return (
                    choice,
                    allocation,
                    "agitate at the workplace while readiness is low",
                );
            }
        }
        if !view.standing.authorized {
            if let Some((choice, allocation)) = open(previews, "resume-standing") {
                return (choice, allocation, "resume the standing work");
            }
        }
        let rotation = [
            "reinforce",
            "inquiry-work-lost",
            "collect",
            "local-aid",
            "review-contact",
            "agitate-neighbourhood",
            "inquiry-maintenance",
            "remote-aid",
        ];
        for offset in 0..rotation.len() {
            let label = rotation[(self.base_turn as usize + offset) % rotation.len()];
            if let Some((choice, allocation)) = open(previews, label) {
                self.base_turn += 1;
                return (choice, allocation, "base loop");
            }
        }
        (
            OrganizerChoice::Hold,
            OrganizerAllocation::None,
            "nothing else open: hold",
        )
    }

    /// The meeting's answers: pay support for every detained member the meeting answers while the account
    /// holds the price, and struggle over the first agenda item.
    fn meeting(snapshot: &OrganizerSnapshot, cash: Option<i128>) -> OrganizerMeetingOrder {
        let mut order = OrganizerMeetingOrder::default();
        let Some(meeting) = &snapshot.view.meeting else {
            return order;
        };
        let mut left = cash.unwrap_or(0);
        for detention in &meeting.detentions {
            if detention.answer.is_none() && detention.support_micros <= left {
                left -= detention.support_micros;
                order.support.insert(detention.member);
            }
        }
        if let Some(item) = meeting.items.first() {
            order.struggle.insert(item.id);
        }
        order
    }
}

#[test]
#[ignore = "a 52-period national play-through: needs a bootstrapped BABYLON_RUNTIME_DSN and about an hour"]
fn wayne_playthrough() {
    let dsn = env("BABYLON_RUNTIME_DSN").expect("a bootstrapped local runtime database");
    let config: Config = dsn.parse().expect("the runtime DSN");
    let name = env("BABYLON_PLAYTHROUGH_SESSION").unwrap_or_else(|| "national-world".to_owned());
    let line_name = env("BABYLON_PLAYTHROUGH_LINE").unwrap_or_else(|| "mass-line".to_owned());
    let line = line_nodes(&line_name);
    let periods: u64 =
        env("BABYLON_PLAYTHROUGH_PERIODS").map_or(52, |text| text.parse().expect("periods"));
    let out_path = env("BABYLON_PLAYTHROUGH_OUT").expect("a path for the record");
    let mut out = std::fs::File::create(&out_path).expect("the record file");

    let started = Instant::now();
    crate::install_reader_role(&config).expect("the reader role");
    crate::observer_reader::provision_observer_role(&config).expect("the observer role");
    let campaign = CampaignId::from_uuid(Uuid::from_u128(CAMPAIGN));
    let foundation = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national game captures")
    .create_foundation(
        ReplaySessionId::try_from(name.as_str()).expect("the session name"),
        ReplaySeed::new(SEED),
    )
    .expect("the national game founds");
    let mut runtime =
        DurableMaterialRuntime::create_new(&config, campaign, foundation).expect("a new campaign");
    let founded_s = started.elapsed().as_secs_f64();
    let organizer = runtime
        .session()
        .material()
        .organizer_config()
        .expect("the game has an organizer")
        .clone();
    let workplace_site = organizer.strike.map_or([0; 32], |terms| terms.site_id);
    let opening = json!({
        "kind": "opening",
        "session": name,
        "line": line_name,
        "seed": SEED,
        "founded_s": founded_s,
        "organization": organizer.organization_label,
        "workplace": organizer.workplace_label,
        "participants": organizer.participants.iter().map(|p| json!({"label": p.label, "available_hours": p.available_hours, "commitments": p.commitments.iter().map(|c| json!([c.actor_id, c.hours])).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "dues_bps": organizer.dues.map(|dues| dues.share_bps),
        "organization_terms": truncated(format!("{:?}", organizer.organization), 2000),
        "agitation_terms": truncated(format!("{:?}", organizer.agitation), 1000),
        "doctrine_terms": truncated(format!("{:?}", organizer.doctrine), 1000),
        "organization_cash": organization_cash(&runtime),
        "money": total_money(&runtime),
        "people": people_at_work(&runtime, workplace_site),
        "city_pd": city_pd_record(&runtime),
    });
    writeln!(out, "{opening}").expect("the opening is written");
    println!("PLAY opening session={name} line={line_name} founded {founded_s:.1}s");

    let review_key = runtime
        .session()
        .material()
        .county_review()
        .and_then(|review| review.state().roster.rows.first().map(|row| row.key));
    let mut player = Player::default();
    let mut nonce = 1_u64;
    for _ in 0..periods {
        let turn = Instant::now();
        let snapshot = match runtime.organizer_snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                writeln!(
                    out,
                    "{}",
                    json!({"kind": "snapshot_error", "error": format!("{error:?}")})
                )
                .ok();
                panic!("the snapshot was refused: {error:?}");
            }
        };
        let period = snapshot.view.period;
        let cash_open = organization_cash(&runtime);
        let snapshot_s = turn.elapsed().as_secs_f64();
        let previews: Vec<_> = offers(&snapshot, review_key)
            .into_iter()
            .map(|offer| {
                let cmd = command(
                    &runtime,
                    offer.choice,
                    offer.allocation,
                    OrganizerMeetingOrder::default(),
                    0,
                );
                let preview = runtime
                    .preview_organizer_command(&cmd)
                    .map_err(|error| format!("{error:?}"));
                (offer.label, offer.choice, offer.allocation, preview)
            })
            .collect();
        let preview_s = turn.elapsed().as_secs_f64() - snapshot_s;
        let (choice, allocation, why) = player.choose(line, &snapshot, &previews);
        let meeting = Player::meeting(&snapshot, cash_open);
        let cmd = command(&runtime, choice, allocation, meeting.clone(), nonce);
        nonce += 1;
        let submitted = runtime
            .submit_organizer_command(&cmd)
            .map(|commitment| commitment.resolves_period)
            .map_err(|error| format!("{error:?}"));
        let (submitted, choice, why) = match submitted {
            Ok(resolves) => (Ok(resolves), choice, why),
            Err(error) => {
                // The chosen command was refused at admission: fall back to holding, as a player would.
                let hold = command(
                    &runtime,
                    OrganizerChoice::Hold,
                    OrganizerAllocation::None,
                    meeting.clone(),
                    nonce,
                );
                nonce += 1;
                let again = runtime
                    .submit_organizer_command(&hold)
                    .map(|commitment| commitment.resolves_period)
                    .map_err(|error| format!("{error:?}"));
                (
                    again.map_err(|second| format!("{error}; hold also refused: {second}")),
                    OrganizerChoice::Hold,
                    "the chosen command was refused at admission: hold",
                )
            }
        };
        let advance = Instant::now();
        let actions = runtime.next_action_batch().expect("the period's actions");
        let committed = runtime.advance_and_commit(&mut CollectingSink::default(), &actions);
        let advance_s = advance.elapsed().as_secs_f64();
        let committed = committed
            .map(|tick| tick.resolve_tick())
            .map_err(|error| format!("{error:?}"));
        let failed = committed.is_err();
        let record = json!({
            "kind": "period",
            "period": period,
            "resolves": period + 1,
            "previews": previews.iter().map(|(label, _, _, preview)| match preview {
                Ok(p) => json!({"label": label, "refusal": p.refusal.map(|r| format!("{r:?}")), "required_hours": p.required_hours, "available_hours": p.available_hours, "replaces_standing_work": p.replaces_standing_work}),
                Err(error) => json!({"label": label, "error": error}),
            }).collect::<Vec<_>>(),
            "choice": serde_json::to_value(choice).unwrap_or(Value::Null),
            "choice_slug": match choice { OrganizerChoice::DeclareDoctrine { node } => Some(slug_of(node)), _ => None },
            "why": why,
            "allocation": serde_json::to_value(allocation).unwrap_or(Value::Null),
            "meeting": serde_json::to_value(&meeting).unwrap_or(Value::Null),
            "submitted": match &submitted { Ok(r) => json!({"resolves": r}), Err(e) => json!({"error": e}) },
            "committed": match &committed { Ok(t) => json!({"tick": t}), Err(e) => json!({"error": e}) },
            "snapshot": view_record(&snapshot),
            "organization_cash_open": cash_open,
            "organization_cash_close": organization_cash(&runtime),
            "people_close": people_at_work(&runtime, workplace_site),
            "money_close": total_money(&runtime),
            "city_pd_close": city_pd_record(&runtime),
            "seconds": {"snapshot": snapshot_s, "previews": preview_s, "advance": advance_s, "turn": turn.elapsed().as_secs_f64()},
        });
        writeln!(out, "{record}").expect("the period is written");
        out.flush().expect("the record is flushed");
        println!(
            "PLAY period {period} -> {} choice={} why=\"{why}\" advance {advance_s:.1}s turn {:.1}s",
            period + 1,
            serde_json::to_string(&choice).unwrap_or_default(),
            turn.elapsed().as_secs_f64()
        );
        assert!(!failed, "the period was refused: {committed:?}");
    }
    // The last close's snapshot, so the record holds what the player sees after the final period.
    if let Ok(snapshot) = runtime.organizer_snapshot() {
        let last = json!({
            "kind": "final",
            "snapshot": view_record(&snapshot),
            "organization_cash": organization_cash(&runtime),
            "people": people_at_work(&runtime, workplace_site),
            "city_pd": city_pd_record(&runtime),
            "seconds_total": started.elapsed().as_secs_f64(),
        });
        writeln!(out, "{last}").expect("the final record is written");
    }
}
