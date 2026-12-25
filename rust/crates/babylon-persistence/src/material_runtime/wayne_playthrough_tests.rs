//! The first playable Wayne organizer campaign, played as the client plays it (PER-389 playtest seed).
//!
//! One national game (the shipped `national-world` campaign: the adjusted country with the Wayne organizer)
//! is founded under a named replay session and played through the durable runtime the session protocol
//! drives: each period the organizer's snapshot is read, every choice the client offers is previewed, a
//! scripted player picks one with the meeting's answers, the command is admitted, and the period is
//! advanced and committed to PostgreSQL. The shipped runtime founds every national game under the one
//! session name `national-world`; this run takes the name from `BABYLON_PLAYTHROUGH_SESSION` so the three
//! names of the economy criteria runs (`adjusted/national-tick`, `adjusted/tick-read`,
//! `adjusted/tick-third`) can be played. Each period writes one JSON line to `BABYLON_PLAYTHROUGH_OUT`.
//! With world checks on, `BABYLON_PLAYTHROUGH_PAUSE_BEFORE=N` stops after submitting turn N
//! and recording its detached result. Unset it and set `BABYLON_PLAYTHROUGH_RESUME=1` in a fresh
//! process to resolve that same command. Compare the two checkpoints, commitments, actions and tick identities.
//!
//! Run, one database per run (bootstrapped with `babylon-runtime bootstrap`):
//! `BABYLON_RUNTIME_DSN=... BABYLON_PLAYTHROUGH_SESSION=adjusted/national-tick
//! BABYLON_PLAYTHROUGH_LINE=mass-line BABYLON_PLAYTHROUGH_OUT=/tmp/p.jsonl cargo test --release
//! -p babylon-persistence --lib wayne_playthrough -- --ignored --nocapture`.
//! `BABYLON_PLAYTHROUGH_PERIODS` sets the periods (52 by default), and `BABYLON_PLAYTHROUGH_SEED` the number the dice
//! are rolled from. `BABYLON_PLAYTHROUGH_POLICY=plan` does only what the home screen's plan says.
//! `BABYLON_PLAYTHROUGH_POLICY=hold` plays nobody: the organizer holds every period, the run ADR343's criteria
//! 1, 2, 3 and 6 read. `BABYLON_PLAYTHROUGH_WORLD=on` also reads each close's receipts economy by economy (the
//! hours worked, the wages accrued and the owners' payouts across a border, criterion 6): it prepares each period
//! once more before the runtime does, so a period takes about twice as long, and records whether the receipts it
//! read are the ones the runtime committed. The report compares each
//! committed period's graph with the strikes reconstructed from the receipts.
//! `BABYLON_PLAYTHROUGH_POLICY=county-race` runs for the Wayne County Commission with the programmes and the acts the
//! Campaign and Government screens offer, and no others (`wayne_county_race`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Write as _;
use std::time::Instant;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CircuitAccounting, FinalDemandPrincipalId, GoodId,
    MarketClearingReceipt, MarketMoment, MoneyLocation, MoneyTransferPurpose,
    OrganizationAccountId, SiteId, StockCover, UnitId,
};
use babylon_practice_contract::{
    EngagementCard, EngagementCardKind, EngagementLane, EngagementResult,
    OrderedPracticeActionBatch, OrganizationMemberId, OrganizerAidKind, OrganizerAllocation,
    OrganizerChoice, OrganizerCommand, OrganizerEngagement, OrganizerHearingOffer,
    OrganizerInquiry, OrganizerMeetingOrder, OrganizerPreview, OrganizerStrikeCall,
    OrganizerStrikeForecast, OrganizerStrikeTerms, OrganizerView, PendingDetention,
    PerceivedThreat, PositionKey, TreeKind, ENGAGEMENT_HAND_MAX, ENGAGEMENT_PLAY_MAX,
    ENGAGEMENT_READINESS_UNITS, ENGAGEMENT_UNUSED, ORGANIZER_MAX_ASKED_STEPS,
};
use babylon_tick::material_replay::{IdentifiedMaterialTick, MaterialReplaySession};
use babylon_tick::material_staffing::EMPLOYED_POPULATION;
use babylon_tick::material_world::{self, CityPdRegister, MaterialTickReceipts};
use postgres::Config;
use serde_json::{json, Map, Value};
use uuid::Uuid;

use super::wayne_plan_tests as plan;
use super::{wayne_county_race, DurableMaterialRuntime};
use crate::economic_catalog::{self, CapturedEconomicCatalog, EconomicOpening};
use crate::identity::CampaignId;
use crate::organizer_runtime::strike_ledger::{self, StrikeLedger};
use crate::organizer_runtime::{OrganizerEngagementOffer, OrganizerSnapshot};
use crate::runtime_session::RuntimeSessionErrorCode;

/// The campaign of every run: each run has its own database.
pub(super) const CAMPAIGN: u128 = 0x0026_1631_7036;
/// The seed the tests and the comparisons play, unless `BABYLON_PLAYTHROUGH_SEED` names another.
pub(super) const SEED: i64 = 319;
/// Wayne County, Michigan.
const WAYNE: &str = "26163";
/// A call standing this many periods without a win is withdrawn.
const STRIKE_PATIENCE: u64 = 6;
/// The county workplaces the player investigates before it picks one to organize at (ADR360 R7).
pub(super) const INVESTIGATE: usize = 3;
/// The policy of a newcomer who does what the screens say: it investigates in the order Where to organize lists the
/// county's workplaces, organizes where an ask is sure to win, and calls that ask.
const NEWCOMER: &str = "newcomer";
/// The readiness the workplace hex holds after the next fade at which the player organizes rather than
/// agitates (ADR360 R4): enough to reach four households at once.
const ORGANIZE_READINESS: u32 = 4;

/// The four trunks the run can play, root first.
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
const ANTI_IMPERIALIST: [&str; 3] = [
    "labour-aristocracy-thesis",
    "oppressed-nations",
    "gender-strand",
];

pub(super) fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// The number this run's dice are rolled from.
fn seed() -> i64 {
    env("BABYLON_PLAYTHROUGH_SEED").map_or(SEED, |text| text.parse().expect("a whole number"))
}

fn line_nodes(line: &str) -> [&'static str; 3] {
    match line {
        "mass-line" => MASS_LINE,
        "democratic-centralism" => DEMOCRATIC_CENTRALISM,
        "trade-union" => TRADE_UNION_ECONOMISM,
        "anti-imperialist" => ANTI_IMPERIALIST,
        other => panic!(
            "unknown line {other}: mass-line, democratic-centralism, trade-union or anti-imperialist"
        ),
    }
}

fn slug_of(identity: [u8; 32]) -> String {
    babylon_practice_contract::doctrine_tree_catalog()
        .nodes()
        .find(|node| node.id.identity(TreeKind::Doctrine) == identity)
        .map_or_else(|| "unknown".to_owned(), |node| node.id.to_string())
}

/// The label of a call: `call-strike-{steps}` at the organizer's own workplace, `@{site}` appended elsewhere.
fn call_label(workplace: Option<OrganizerStrikeTerms>, asked_steps: u16) -> String {
    match workplace {
        None => format!("call-strike-{asked_steps}"),
        Some(terms) => format!("call-strike-{asked_steps}@{}", short(&terms.site_id)),
    }
}

/// One choice the client offers, its card label, and the allocation the client drafts for it.
pub(super) struct Offer {
    pub(super) label: String,
    pub(super) choice: OrganizerChoice,
    pub(super) allocation: OrganizerAllocation,
}

/// Every choice the client's board and doctrine reading offer for this snapshot, sited and allocated as the
/// client drafts them.
#[allow(
    clippy::too_many_lines,
    reason = "one list of every choice the client offers, in the client's order"
)]
fn offers(snapshot: &OrganizerSnapshot, review_key: Option<PositionKey>) -> Vec<Offer> {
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
        ("withdraw-strike", OrganizerChoice::WithdrawStrike, none),
    ]
    .into_iter()
    .map(|(label, choice, allocation)| Offer {
        label: label.to_owned(),
        choice,
        allocation,
    })
    .collect::<Vec<_>>();
    // A call at each workplace where the organization may call (ADR349 R1), its own first, at every ask.
    let places =
        std::iter::once(None).chain(view.other_strike_workplaces.iter().copied().map(Some));
    for workplace in places {
        for asked_steps in 1..=ORGANIZER_MAX_ASKED_STEPS {
            out.push(Offer {
                label: call_label(workplace, asked_steps),
                choice: OrganizerChoice::CallStrike {
                    asked_steps,
                    workplace,
                },
                allocation: none,
            });
        }
    }
    let [workplace, neighbourhood] = view.agitation.map_or([0, 1], |notice| {
        [notice.workplace_cell, notice.neighbourhood_cell]
    });
    // An investigation and a contact at each workplace of the county (ADR360 R1, R7).
    for row in &view.county_workplaces {
        let site = short(&row.workplace.site_id);
        out.push(Offer {
            label: format!("investigate@{site}"),
            choice: OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(row.workplace)),
            allocation: none,
        });
        out.push(Offer {
            label: format!("organize-at@{site}"),
            choice: OrganizerChoice::OrganizeAt {
                workplace: row.workplace,
            },
            allocation: none,
        });
    }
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
    let collection = snapshot.collection.as_ref().map_or(1_000_000, |preview| {
        preview
            .initial_cash_micros
            .max(preview.maximum_cash_micros.min(1_000_000))
    });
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
    for node in babylon_practice_contract::doctrine_tree_catalog().nodes() {
        out.push(Offer {
            label: format!("declare:{}", node.id),
            choice: OrganizerChoice::DeclareDoctrine {
                node: node.id.identity(TreeKind::Doctrine),
            },
            allocation: none,
        });
    }
    out.extend(wayne_county_race::offers(snapshot));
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
        .map(Currency::micro_units)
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

/// The economy a place belongs to, as the record names it: `counties`, a region abroad by its own name, or
/// `dependencies` (ADR343 criterion 6 reads the counties against the regions abroad).
fn economy_name(location: EconomicLocation) -> &'static str {
    match location {
        EconomicLocation::County(_) => "counties",
        EconomicLocation::Foreign(counterpart) => counterpart.as_str(),
        EconomicLocation::Dependency(_) => "dependencies",
    }
}

/// The members at work after the close, by the economy they live in.
fn people_by_economy(runtime: &DurableMaterialRuntime) -> Value {
    let session = runtime.session();
    let graph = session.graph_session().graph();
    let resolver = session.graph_session().stable_resolver();
    let mut by: BTreeMap<&'static str, f64> = BTreeMap::new();
    for binding in session.labor().bindings() {
        for member in binding.members() {
            let StableElementKey::Node { local_name, .. } = member.subject() else {
                continue;
            };
            let Ok(node) = resolver.node_handle_by_local_name(local_name) else {
                continue;
            };
            let employed =
                GraphSubstrate::node_attribute(graph, node, EMPLOYED_POPULATION).unwrap_or(0.0);
            *by.entry(economy_name(member.member().residence()))
                .or_default() += employed;
        }
    }
    Value::Object(
        by.into_iter()
            .map(|(economy, employed)| (economy.to_owned(), json!(employed.round())))
            .collect(),
    )
}

/// Where the persons who sell labour power stand after the close, by how they lean (ADR366, ADR425): the country's,
/// and Wayne's own.
fn persons_by_leaning(runtime: &DurableMaterialRuntime) -> Value {
    use babylon_tick::class_orientation::LEANINGS;
    let graph = runtime.session().graph_session().graph();
    let wayne: f64 = WAYNE.parse().expect("the county's number");
    let mut places = [[0.0; LEANINGS.len()]; 2];
    for class in GraphSubstrate::hyperedges(graph, "CLASS") {
        let of_class =
            |field| GraphSubstrate::hyperedge_attribute(graph, class, field).unwrap_or(f64::NAN);
        // The proletariat and the labour aristocracy: the later relations sell no labour power.
        if of_class("class/relation") > 1.0 {
            continue;
        }
        let in_wayne = of_class("class/county-fips").total_cmp(&wayne).is_eq();
        for member in GraphSubstrate::members_of(graph, class).unwrap_or_default() {
            for (at, field) in LEANINGS.into_iter().enumerate() {
                let count = GraphSubstrate::membership_attribute(graph, class, member, field)
                    .unwrap_or(0.0);
                places[0][at] += count;
                if in_wayne {
                    places[1][at] += count;
                }
            }
        }
    }
    let named = |persons: [f64; LEANINGS.len()]| -> Value {
        LEANINGS
            .iter()
            .zip(persons)
            .map(|(field, persons)| {
                (
                    field.trim_start_matches("class/").to_owned(),
                    json!(persons.round()),
                )
            })
            .collect::<Map<_, _>>()
            .into()
    };
    json!({"country": named(places[0]), "wayne": named(places[1])})
}

/// Persons in each class relation after the close, in the relations' own order (ADR342): the country's, and Wayne's.
fn persons_by_class(runtime: &DurableMaterialRuntime) -> Value {
    const RELATIONS: [&str; 6] = [
        "proletariat",
        "labour_aristocracy",
        "labour_reserve",
        "lumpen",
        "ownership",
        "public_revenue",
    ];
    let graph = runtime.session().graph_session().graph();
    let wayne: f64 = WAYNE.parse().expect("the county's number");
    let mut places = [[0.0; RELATIONS.len()]; 2];
    for class in GraphSubstrate::hyperedges(graph, "CLASS") {
        let of_class =
            |field| GraphSubstrate::hyperedge_attribute(graph, class, field).unwrap_or(f64::NAN);
        let Some(relation) = (0_u32..)
            .zip(0..RELATIONS.len())
            .find(|(ordinal, _)| {
                of_class("class/relation")
                    .total_cmp(&f64::from(*ordinal))
                    .is_eq()
            })
            .map(|(_, at)| at)
        else {
            continue;
        };
        let persons: f64 = GraphSubstrate::members_of(graph, class)
            .unwrap_or_default()
            .into_iter()
            .map(|member| {
                GraphSubstrate::membership_attribute(graph, class, member, "class/persons")
                    .unwrap_or(0.0)
            })
            .sum();
        places[0][relation] += persons;
        if of_class("class/county-fips").total_cmp(&wayne).is_eq() {
            places[1][relation] += persons;
        }
    }
    let named = |persons: [f64; RELATIONS.len()]| -> Value {
        RELATIONS
            .iter()
            .zip(persons)
            .map(|(relation, persons)| ((*relation).to_owned(), json!(persons.round())))
            .collect::<Map<_, _>>()
            .into()
    };
    json!({"country": named(places[0]), "wayne": named(places[1])})
}

/// Where each account of the opening operates, by economy; an account the opening does not place is the
/// counties', as the world reading (`tests/support/world_reading.rs`) reads it.
struct Economies {
    sites: BTreeMap<SiteId, &'static str>,
    households: BTreeMap<FinalDemandPrincipalId, &'static str>,
    others: BTreeMap<AccountId, &'static str>,
}

impl Economies {
    fn read(opening: &crate::economic_catalog::EconomicOpening) -> Self {
        Self {
            sites: opening
                .sites
                .iter()
                .map(|site| (site.site_id, economy_name(site.location)))
                .collect(),
            households: opening
                .households
                .iter()
                .map(|household| (household.principal_id, economy_name(household.location)))
                .collect(),
            others: opening
                .institutions
                .locations
                .iter()
                .map(|row| (row.account, economy_name(row.location)))
                .collect(),
        }
    }

    fn of(&self, account: AccountId) -> &'static str {
        if let Some(economy) = self.others.get(&account) {
            return economy;
        }
        match account {
            AccountId::Site(site) => self.sites.get(&site).copied().unwrap_or("counties"),
            AccountId::Household(principal) => self
                .households
                .get(&principal)
                .copied()
                .unwrap_or("counties"),
            _ => "counties",
        }
    }
}

/// Keep the individual amounts so the next player view can be checked against the committed receipts.
fn county_grants(runtime: &DurableMaterialRuntime, receipts: &MaterialTickReceipts) -> Value {
    use babylon_material_circuit::{PublicAccountId, PublicTransferTreatment};

    let Some(review) = runtime.session().material().county_review() else {
        return Value::Null;
    };
    let county = PublicAccountId::from_bytes(review.config().public_account_id);
    let mut federal = Vec::new();
    let mut sent = Vec::new();
    let mut received = Vec::new();
    for row in &receipts.public_budgets {
        match row.treatment {
            PublicTransferTreatment::FederalGrantReturn if row.public_account == county => {
                federal.push(row.paid.micro_units().to_string());
            }
            PublicTransferTreatment::StateGrantReturn if row.public_account == county => {
                sent.push(row.paid.micro_units().to_string());
            }
            PublicTransferTreatment::StateGrantReturn
                if row.recipient == AccountId::Public(county) =>
            {
                received.push(row.paid.micro_units().to_string());
            }
            _ => {}
        }
    }
    json!({"federal": federal, "sent": sent, "received": received})
}

/// What every office in the country was set and what its plan costs above its fees, at a close: the sums, and how
/// many offices cost more than they were set (ADR331 G8).
fn office_budgets(economies: &Economies, runtime: &DurableMaterialRuntime) -> Value {
    let session = runtime.session();
    let rows =
        babylon_material_circuit::office_costs(session.catalog(), session.material().state())
            .expect("the offices' plans read");
    let mut offices = Vec::new();
    for row in rows {
        if economies.of(AccountId::Public(row.place)) != "counties" {
            continue;
        }
        offices.push([row.set, row.costs, row.fees].map(Currency::micro_units));
    }
    let sum = |at: usize| offices.iter().map(|row| row[at]).sum::<i128>().to_string();
    let over = |bps: i128| {
        offices
            .iter()
            .filter(|[set, costs, fees]| (costs - fees) * 10_000 > set * bps)
            .count()
    };
    json!({
        "offices": offices.len(),
        "set": sum(0),
        "costs": sum(1),
        "fees": sum(2),
        "cost_over_90_percent": over(9_000),
        "cost_more_than_set": over(10_000),
        "cost_over_110_percent": over(11_000),
        "cost_under_half": offices.len() - over(5_000),
    })
}

/// How the places in the country shared their money out in one close: by
/// treatment what the rows asked, were paid and went without; how many offices went short, and by how much; and
/// what the places with a short office paid out in household support in the same turn (ADR331 G8, G10).
fn public_money(economies: &Economies, receipts: &MaterialTickReceipts) -> Value {
    use babylon_material_circuit::{PublicAccountId, PublicTransferTreatment as Kind};

    let mut kinds: BTreeMap<String, [i128; 3]> = BTreeMap::new();
    let mut short: BTreeMap<PublicAccountId, i128> = BTreeMap::new();
    let mut support: BTreeMap<PublicAccountId, i128> = BTreeMap::new();
    let mut offices = 0_u64;
    let home = |account| economies.of(AccountId::Public(account)) == "counties";
    for row in receipts
        .public_budgets
        .iter()
        .filter(|row| home(row.public_account))
    {
        let sums = kinds.entry(format!("{:?}", row.treatment)).or_default();
        let amounts = [row.requested, row.paid, row.unfunded].map(Currency::micro_units);
        for (sum, amount) in sums.iter_mut().zip(amounts) {
            *sum += amount;
        }
        match row.treatment {
            Kind::ProviderOperatingGrant if amounts[2] > 0 => {
                offices += 1;
                *short.entry(row.public_account).or_default() += amounts[2];
            }
            Kind::HouseholdIncomeSupport => {
                *support.entry(row.public_account).or_default() += amounts[1];
            }
            _ => {}
        }
    }
    let beside: i128 = short.keys().filter_map(|place| support.get(place)).sum();
    let could_cover: i128 = short
        .iter()
        .map(|(place, lack)| support.get(place).copied().unwrap_or(0).min(*lack))
        .sum();
    json!({
        "kinds": kinds.into_iter().map(|(kind, sums)| (kind, sums.map(|sum| sum.to_string())))
            .collect::<BTreeMap<_, _>>(),
        "offices_short": offices,
        "places_short": short.len(),
        "support_beside_a_short_office": beside.to_string(),
        "shortfall_that_support_could_cover": could_cover.to_string(),
    })
}

/// One close's receipts economy by economy (ADR343 criterion 6): the hours worked at each economy's workplaces,
/// the wages its employers accrued, and the owners' payouts that crossed a border, from economy to economy.
/// Whole numbers, written as strings.
///
/// `shortage_prices` holds what [`shortage_prices`] reads.
fn world_record(economies: &Economies, receipts: &MaterialTickReceipts) -> Value {
    let mut hours: BTreeMap<&str, u128> = BTreeMap::new();
    for row in &receipts.labor_use {
        *hours
            .entry(economies.of(AccountId::Site(row.site_id)))
            .or_default() += u128::from(row.used_hours);
    }
    let mut wages: BTreeMap<&str, i128> = BTreeMap::new();
    for row in &receipts.wage_accruals {
        *wages.entry(economies.of(row.employer)).or_default() += row.amount.micro_units();
    }
    let mut payouts: BTreeMap<(&str, &str), i128> = BTreeMap::new();
    for row in &receipts.money_transfers {
        let MoneyTransferPurpose::Cash(CashTransferPurpose::OwnershipDistribution) = row.purpose
        else {
            continue;
        };
        let (MoneyLocation::Cash(from), MoneyLocation::Cash(to)) =
            (row.debit.location, row.credit.location)
        else {
            continue;
        };
        let (from, to) = (economies.of(from), economies.of(to));
        if from != to {
            *payouts.entry((from, to)).or_default() += row.credit.delta.micro_units();
        }
    }
    json!({
        "hours": hours.iter().map(|(economy, hours)| ((*economy).to_owned(), json!(hours.to_string()))).collect::<Map<_, _>>(),
        "wages_micros": wages.iter().map(|(economy, wages)| ((*economy).to_owned(), json!(wages.to_string()))).collect::<Map<_, _>>(),
        "owner_payouts_across": payouts.iter().map(|((from, to), paid)| json!([from, to, paid.to_string()])).collect::<Vec<_>>(),
        // Orders describe intentions. These are hours withheld at the close,
        // including whole groups. Keep the full workplace identity for the join.
        "strike_hours": receipts.withheld.iter()
            .map(|row| json!({
                "site": row.site_id.as_bytes(),
                "hours": row.withheld_hours,
                "rolls": row.rolls_hours,
            }))
            .collect::<Vec<_>>(),
        "shortage_prices": shortage_prices(receipts),
    })
}

/// How far the period's short markets cleared over their posted prices: for 2, 10 and 100 times the quote, the
/// markets that cleared at least that far over it and the money they took at that price, against all the short
/// markets; and the twenty that took the most at 10 times or more, each with what its buyers' kinds paid.
/// A service's money is what its orders at the clearing price paid: a workplace served at the posted price
/// before anyone bids is in the market's `sold` and not in its money.
fn shortage_prices(receipts: &MaterialTickReceipts) -> Value {
    let mut paid: BTreeMap<(SiteId, GoodId, UnitId, i128), BTreeMap<&str, i128>> = BTreeMap::new();
    for sale in &receipts.service_performance {
        let kind = match sale.buyer {
            AccountId::Site(_) => "workplace",
            AccountId::Household(_) => "household",
            _ => "other",
        };
        let price = sale.unit_price.micro_units();
        let key = (sale.provider_site_id, sale.good_id, sale.unit_id, price);
        *paid.entry(key).or_default().entry(kind).or_default() +=
            price * i128::from(sale.performed_quantity);
    }
    let markets: Vec<(&MarketClearingReceipt, BTreeMap<&str, i128>)> = receipts
        .market_clearings
        .iter()
        .map(|row| {
            let price = row.clearing_price.micro_units();
            let kinds = match row.moment {
                MarketMoment::HouseholdGoods => {
                    BTreeMap::from([("household", price * i128::from(row.sold_quantity))])
                }
                MarketMoment::Restocking => {
                    BTreeMap::from([("workplace", price * i128::from(row.sold_quantity))])
                }
                MarketMoment::Utility | MarketMoment::LocalService => paid
                    .get(&(row.site_id, row.good_id, row.unit_id, price))
                    .cloned()
                    .unwrap_or_default(),
            };
            (row, kinds)
        })
        .collect();
    let took = |kinds: &BTreeMap<&str, i128>| kinds.values().sum::<i128>();
    let is_over = |row: &MarketClearingReceipt, times: i128| {
        row.clearing_price.micro_units() >= row.quote_price.micro_units() * times
    };
    let over = |times: i128| {
        let reached = markets.iter().filter(|(row, _)| is_over(row, times));
        let (count, money) = reached.fold((0_u64, 0_i128), |(count, money), (_, kinds)| {
            (count + 1, money + took(kinds))
        });
        json!([count, money.to_string()])
    };
    let mut highest: Vec<_> = markets.iter().filter(|(row, _)| is_over(row, 10)).collect();
    highest.sort_by_key(|(_, kinds)| std::cmp::Reverse(took(kinds)));
    let rows: Vec<Value> = highest
        .into_iter()
        .take(20)
        .map(|(row, kinds)| {
            json!({
                "moment": format!("{:?}", row.moment),
                "site": hex8(&row.site_id.as_bytes()),
                "good": hex8(&row.good_id.as_bytes()),
                "quote_micros": row.quote_price.micro_units().to_string(),
                "cleared_micros": row.clearing_price.micro_units().to_string(),
                "supply": row.supply,
                "demand_at_quote": row.demand_at_quote,
                "sold": row.sold_quantity,
                "bidders": row.bidders,
                "served": row.served_bidders,
                "took_micros": took(kinds).to_string(),
                "paid_micros": kinds.iter().map(|(kind, paid)| ((*kind).to_owned(), json!(paid.to_string()))).collect::<Map<_, _>>(),
            })
        })
        .collect();
    json!({
        "short_markets": over(1),
        "at_2_times": over(2),
        "at_10_times": over(10),
        "at_100_times": over(100),
        "highest": rows,
    })
}

/// These fields must survive a process exit, including a command submitted after the last close.
fn checkpoint(runtime: &DurableMaterialRuntime, snapshot: &OrganizerSnapshot) -> Value {
    let session = runtime.session();
    let world = session
        .current_world_hash()
        .expect("the saved world has an identity");
    if let Some(tick) = runtime.tail() {
        assert_eq!(tick.resolve_tick(), session.completed_tick());
        assert_eq!(tick.result_world_hash(), world);
    } else {
        assert_eq!(session.completed_tick(), 0);
    }
    json!({
        "world": world,
        "register": session.material().digest(),
        "tail": runtime.tail().map(IdentifiedMaterialTick::canonical_bytes),
        "envelope": runtime.tail_envelope_digest(),
        "snapshot": content_digest::sha256_of(&serde_json::to_vec(snapshot).expect("the snapshot encodes")),
        "pending": snapshot.pending,
        "walkouts": snapshot.walkouts,
    })
}

/// Prepare the same actions and command without publishing. Check every workplace's books
/// and keep the full tick identity for comparison with the durable close.
fn prepared_receipts(
    runtime: &DurableMaterialRuntime,
    actions: &OrderedPracticeActionBatch,
) -> Result<(MaterialTickReceipts, IdentifiedMaterialTick), String> {
    let next = runtime.session().completed_tick() + 1;
    let mut client = runtime
        .organizer_connection()
        .map_err(|error| format!("{error:?}"))?;
    let pending = crate::organizer_runtime::pending(&mut client, runtime.campaign_id(), next)
        .map_err(|error| format!("{error:?}"))?;
    let candidate = runtime
        .session()
        .prepare_advance_with_organizer(actions, pending.as_ref())
        .map_err(|error| format!("{error:?}"))?;
    let receipts = material_world::decode_material_receipts(candidate.material().receipt_bytes())
        .map_err(|error| format!("{error:?}"))?;
    // The money pages draw every workplace's statements from these books: a close whose receipts do not carry
    // them from the opening to the closing would stop those pages at the period before.
    crate::site_financial_statements::project_period(
        runtime.session().material().state(),
        candidate.material().register().state(),
        &receipts,
    )
    .map_err(|error| format!("the workplaces' statements: {error:?}"))?;
    // The full view closes every workplace's hours from the same pair, a strike's withheld hours included.
    crate::production_projection::validate_completed_labor(
        runtime.session().catalog(),
        runtime.session().material().state(),
        candidate.material().register().state(),
        &receipts,
    )
    .map_err(|error| format!("the workplaces' hours: {error:?}"))?;
    Ok((receipts, *candidate.identity()))
}

/// A resumed or incomplete run lacks the full receipt history. Keep the graph reading
/// and leave the comparison unknown until a complete playthrough verifies it.
fn strikes_record(
    ledger: Option<&StrikeLedger>,
    session: &MaterialReplaySession<HypergraphStore>,
) -> Value {
    let told = strike_ledger::on_the_graph(session);
    let matches = ledger.map(|book| told == book.strikes());
    assert_ne!(
        matches,
        Some(false),
        "the graph must match every withheld receipt"
    );
    json!({
        "as_the_books_tell": matches,
        "strikes": strike_ledger::rows(&told),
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
        "walkouts": snapshot.walkouts,
        "fights": serde_json::to_value(&snapshot.fights).unwrap_or(Value::Null),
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
            "payments": review.debt.as_ref().and_then(|debt| debt.payments),
        })),
    })
}

/// The first bytes of a household's principal, in hex, to tell groups apart in the record.
pub(super) fn short(household: &[u8; 32]) -> String {
    hex8(household)
}

/// The organization's recruitment at the close (ADR348): the last meeting's invitations and decisions, the
/// roster's whole members and slices, and the orders on the fund for the next period.
fn recruit_record(runtime: &DurableMaterialRuntime) -> Value {
    let material = runtime.session().material();
    let (Some(state), Some(journal)) = (material.organizer_state(), material.organizer_journal())
    else {
        return Value::Null;
    };
    let meeting = journal
        .periods
        .last()
        .and_then(|entries| entries.meeting.as_ref());
    let invitations: Vec<Value> = meeting
        .map(|meeting| {
            meeting
                .invitations
                .iter()
                .map(|invitation| {
                    json!({
                        "household": short(&invitation.household),
                        "slice_households": invitation.slice.map(|slice| slice.households),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let decisions: Vec<Value> = meeting
        .map(|meeting| {
            meeting
                .membership
                .iter()
                .map(|row| {
                    json!({
                        "household": short(&row.household),
                        "slice_households": row.slice.map(|slice| slice.households),
                        "decision": format!("{:?}", row.decision),
                        "pay": row.pay_per_period_micros.to_string(),
                        "brought": row.brought_micros.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let roster = state.organization.as_ref().map(|book| &book.roster);
    let orders = material.pay_fight().and_then(|section| section.orders());
    json!({
        "meeting_period": meeting.map(|meeting| meeting.period),
        "invitations": invitations,
        "decisions": decisions,
        "members": roster.map(babylon_practice_contract::OrganizationRoster::len),
        "slices": roster.map(|roster| roster.members().filter(|member| member.slice.is_some()).count()),
        "slice_households": roster.map(|roster| roster.members().filter_map(|member| member.slice.map(|slice| slice.households)).sum::<u64>()),
        "roster": roster.map(|roster| roster.members().map(|member| json!({
            "household": short(&member.household),
            "role": format!("{:?}", member.role),
            "joined": member.joined_period,
            "site": member.slice.map(|slice| short(&slice.site_id)),
            "households": member.slice.map_or(1, |slice| slice.households),
            "invited": member.slice.map(|slice| slice.invited_period),
        })).collect::<Vec<_>>()),
        "brought_rows": state.organization.as_ref().map(|book| book.brought.len()),
        "brought": state.organization.as_ref().map(|book| book.brought.iter().map(|row| serde_json::to_value(row).unwrap_or(Value::Null)).collect::<Vec<_>>()),
        "contracts": state.organization.as_ref().map(|book| book.contracts.len()),
        "strike_call": state.strike_call.map(|call| json!({"asked_steps": call.asked_steps, "called_period": call.called_period, "workplace": call.workplace.map(|terms| short(&terms.site_id))})),
        "asks_in_book": material.pay_fight().map(|section| section.book().asks().len()),
        "orders_next": orders.map(|orders| json!({
            "wage_shares": orders.wage_shares.len(),
            "share_dues": orders.share_dues.len(),
            "share_dues_hours": orders.share_dues.iter().map(|row| row.hours).sum::<u64>(),
            "withheld": orders.withheld.len(),
            "withheld_hours": orders.withheld_hours.iter().map(|row| row.hours).sum::<u64>(),
            "fund_payments": orders.fund_payments.len(),
            "fund_payments_micros": orders.fund_payments.iter().map(|row| row.amount.micro_units()).sum::<i128>().to_string(),
        })),
    })
}

/// A Wayne County workplace and unit where people are paid a wage, as the opening captures it.
struct WayneSite {
    site_id: SiteId,
    unit_id: UnitId,
    label: String,
    function: String,
}

/// Every Wayne County workplace and unit the opening pays a wage at.
fn wayne_sites(opening: &EconomicOpening) -> Vec<WayneSite> {
    let wayne = format!("county:{WAYNE}");
    let waged: BTreeSet<_> = opening
        .employment
        .iter()
        .filter(|term| {
            matches!(
                term.compensation,
                babylon_material_circuit::LaborCompensation::Wage(_)
            )
        })
        .map(|term| (term.site_id, term.unit_id))
        .collect();
    let mut out = Vec::new();
    for site in opening
        .sites
        .iter()
        .filter(|site| site.location.to_string() == wayne)
    {
        for (site_id, unit_id) in waged.iter().filter(|(id, _)| *id == site.site_id) {
            out.push(WayneSite {
                site_id: *site_id,
                unit_id: *unit_id,
                label: site.label.clone(),
                function: format!("{:?}", site.function),
            });
        }
    }
    out
}

/// God mode's reading of a call at every Wayne workplace, by the weighings' own forecast with no fund and no member
/// shares (ADR349 R5): L, W, L over W and each ask, best L over W first.
fn wayne_ranking(
    runtime: &DurableMaterialRuntime,
    sites: &[WayneSite],
    workplace: [u8; 32],
) -> Value {
    let material = runtime.session().material();
    let Some(section) = material.pay_fight() else {
        return Value::Null;
    };
    let mut rows: Vec<(f64, bool, Value)> = Vec::new();
    for site in sites {
        let reading = babylon_material_circuit::ForecastReading {
            book: section.book(),
            state: material.state(),
            site_id: site.site_id,
            unit_id: site.unit_id,
            // The ranking reads the state alone, which holds no receipt of a period's wear.
            wear: Currency::from_micro_units(0),
            stock: StockCover::default(),
            fund: None,
            shares: &[],
            off_the_job: &[],
        };
        let forecast = match babylon_material_circuit::forecast_strike(
            &reading,
            1..=ORGANIZER_MAX_ASKED_STEPS,
        ) {
            Ok(Some(forecast)) => forecast,
            Ok(None) => continue,
            Err(error) => {
                rows.push((
                    -1.0,
                    false,
                    json!({"label": site.label, "error": format!("{error:?}")}),
                ));
                continue;
            }
        };
        let (l, w) = (
            forecast.lost_profit.micro_units(),
            forecast.strikers_pay.micro_units(),
        );
        #[allow(
            clippy::cast_precision_loss,
            reason = "a ratio for the record's ordering and reading, not a mechanic"
        )]
        let ratio = if w > 0 { l as f64 / w as f64 } else { f64::MAX };
        let wins = forecast.asks.iter().any(|ask| ask.wins_after.is_some());
        let own = site.site_id.as_bytes() == workplace;
        rows.push((
            ratio,
            wins,
            json!({
                "site": short(&site.site_id.as_bytes()),
                "label": site.label,
                "function": site.function,
                "own": own,
                "rate": forecast.rate.micro_units().to_string(),
                "hours": forecast.hours,
                "L": l.to_string(),
                "W": w.to_string(),
                "ratio": ratio,
                "unstruck": forecast.unstruck_periods,
                "employer_count": forecast.employer_count.micro_units().to_string(),
                "asks": forecast.asks.iter().map(|ask| json!([ask.asked_steps, ask.year_of_ask.micro_units().to_string(), ask.periods_needed, ask.struck_without_fund, ask.wins_after])).collect::<Vec<_>>(),
            }),
        ));
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let winners = rows.iter().filter(|row| row.1).count();
    let own: Vec<Value> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.2.get("own") == Some(&Value::Bool(true)))
        .map(|(rank, row)| json!({"rank": rank + 1, "row": row.2}))
        .collect();
    json!({
        "period": material.completed_tick(),
        "sites": rows.len(),
        "sites_where_an_ask_wins": winners,
        "all": rows.iter().map(|row| row.2.clone()).collect::<Vec<_>>(),
        "organizer_workplace": own,
    })
}

/// The State's side as god mode shows it: City PD's tree, detentions and visits.
fn hex8(bytes: &[u8; 32]) -> String {
    bytes[..4]
        .iter()
        .fold(String::with_capacity(8), |mut text, byte| {
            use std::fmt::Write as _;
            let _ = write!(text, "{byte:02x}");
            text
        })
}

/// What City PD decided and did at the last close, the State's threat and tree, and detentions.
fn city_pd_summary(pd: &CityPdRegister) -> Value {
    use babylon_practice_contract::{CityPdCaseSource, CityPdCaseStatus, CityPdDecision};
    let decision = pd.state.last_decision.as_ref();
    let period = decision.map_or(0, |receipt| receipt.period);
    let decided = decision.map(|receipt| match &receipt.decision {
        CityPdDecision::NoCases => json!({"kind": "no_cases"}),
        CityPdDecision::NoFunds { available_micros, required_micros } => json!({"kind": "no_funds", "available": available_micros.to_string(), "required": required_micros.to_string()}),
        CityPdDecision::Selected(intent) => json!({"kind": "visit", "case": hex8(&intent.case_id), "subject": intent.subject_id, "resolves": intent.resolve_period}),
        CityPdDecision::Detain(intent) => json!({"kind": "detain", "intent": truncated(format!("{intent:?}"), 300)}),
        CityPdDecision::Waited => json!({"kind": "waited"}),
    });
    let visits: Vec<Value> = pd
        .attempts
        .iter()
        .filter(|attempt| attempt.receipt.resolve_period + 1 >= period)
        .map(|attempt| json!({"case": hex8(&attempt.receipt.case_id), "resolve": attempt.receipt.resolve_period, "outcome": format!("{:?}", attempt.receipt.outcome), "acquired": attempt.receipt.acquired_public_fact_ids.len()}))
        .collect();
    let cases: Vec<Value> = pd
        .state
        .cases
        .iter()
        .map(|case| json!({"case": hex8(&case.case_id), "subject": case.subject_id, "source": match case.source_kind { CityPdCaseSource::ObservedOrganizerReceipt => "act", CityPdCaseSource::ObservedStoppage => "stoppage", CityPdCaseSource::CapturedPublicRecord => "notice" }, "observed": case.observed_period, "acquired": case.acquired_period, "open": case.status == CityPdCaseStatus::Open}))
        .collect();
    let last_visit: Vec<Value> = pd
        .last_visits()
        .iter()
        .map(|(case, at)| json!([hex8(case), at]))
        .collect();
    let known = pd.known_members();
    let threat = PerceivedThreat::from_city_pd(&pd.state.cases, known, period);
    let tree = pd.state_tree.as_ref().map(|record| json!({
        "held": record.holding.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "remembered": [record.memory.threat_at_last_adoption.open_cases, record.memory.threat_at_last_adoption.known_members, record.memory.threat_at_last_adoption.public_acts_last_13],
        "last_adoption": record.memory.last_adoption_period,
    }));
    let detention = pd.detention.as_ref().map(|record| json!({
        "held": record.held,
        "pending_target": record.pending.as_ref().and_then(PendingDetention::target),
        "pending": record.pending.as_ref().map(|pending| truncated(format!("{pending:?}"), 200)),
        "watch": record.watch.as_ref().map(|watch| truncated(format!("{watch:?}"), 200)),
        "file_leads": record.file.len(),
    }));
    json!({
        "decision_period": period,
        "decision": decided,
        "recent_visits": visits,
        "last_visit_by_case": last_visit,
        "cases": cases,
        "known_members": known,
        "threat": [threat.open_cases, threat.known_members, threat.public_acts_last_13],
        "public_acts_last_13": threat.public_acts_last_13,
        "tree": tree,
        "detention": detention,
    })
}

fn city_pd_record(runtime: &DurableMaterialRuntime) -> Value {
    let Some(pd) = runtime.session().material().city_pd() else {
        return Value::Null;
    };
    json!({
        "summary": city_pd_summary(pd),
        "attempts": pd.attempts.len(),
        "state": truncated(format!("{:?}", pd.state), 1500),
        "state_tree": truncated(format!("{:?}", pd.state_tree), 3000),
        "detention": truncated(format!("{:?}", pd.detention), 3000),
    })
}

/// Rebuild the player's memory from committed choices, even after a process exit.
struct Player<'a> {
    policy: &'a str,
    last_fight: Option<u64>,
    /// What the player knew when choosing a hand this turn.
    fight: Option<Value>,
}

/// The turn of the first fight, and the turns a player leaves between two.
const FIRST_FIGHT: u64 = 8;
const FIGHT_EVERY: u64 = 6;

/// The last of the turns a decent player fights in whatever is on file. After it, only with a clean file, or for
/// somebody whose year is nearly worked and had no strike or fight in it.
const DECENT_LIES_LOW_AFTER: u64 = 14;

/// How often `hand` comes through this offer, in a hundred, over dice of the player's own: the State's real dice are not
/// in it.
fn hand_odds(offer: &OrganizerEngagementOffer, hand: [u8; ENGAGEMENT_HAND_MAX]) -> u32 {
    const FIGHTS: u32 = 400;
    let engagement = sealed(offer, hand);
    let through = (0..FIGHTS)
        .filter(|fight| {
            let mut key = [0x5a; 32];
            key[..4].copy_from_slice(&fight.to_be_bytes());
            let setup = babylon_practice_contract::engagement_setup(
                &engagement,
                &offer.deck,
                &offer.state,
                key,
            )
            .expect("the sealed hand is legal");
            babylon_practice_contract::replay_engagement(&setup, &[], true)
                .expect("a fight the engine plays finishes")
                .result()
                .is_some_and(EngagementResult::came_through)
        })
        .count();
    u32::try_from(through).unwrap_or(FIGHTS) * 100 / FIGHTS
}

fn sealed(
    offer: &OrganizerEngagementOffer,
    hand: [u8; ENGAGEMENT_HAND_MAX],
) -> OrganizerEngagement {
    OrganizerEngagement {
        site: offer.site,
        deck: offer.deck_digest,
        hand,
        plays: [ENGAGEMENT_UNUSED; ENGAGEMENT_PLAY_MAX],
        auto: true,
        seeks_faction: false,
    }
}

/// The hands worth weighing: the organizer, every cadre and learner up to `most`, then cards that see and cards that
/// speak in every split, the strongest first, and what room is left for the street.
fn hands_to_weigh(
    offer: &OrganizerEngagementOffer,
    learners: &BTreeSet<OrganizationMemberId>,
) -> BTreeSet<[u8; ENGAGEMENT_HAND_MAX]> {
    let ranked = |wanted: &dyn Fn(&EngagementCard) -> bool| {
        let mut rows: Vec<usize> = (0..offer.deck.len())
            .filter(|&at| wanted(&offer.deck[at]))
            .collect();
        rows.sort_by_key(|&at| std::cmp::Reverse(offer.deck[at].strength.weight()));
        rows
    };
    let learns = |card: &EngagementCard| card.member.is_some_and(|id| learners.contains(&id));
    let organizer = ranked(&|card| card.kind == EngagementCardKind::Organizer);
    let learning = ranked(&learns);
    let cadre = ranked(&|card| card.kind == EngagementCardKind::Cadre);
    let others = |lane| {
        ranked(&|card| {
            card.lane() == lane
                && !learns(card)
                && !matches!(
                    card.kind,
                    EngagementCardKind::Organizer | EngagementCardKind::Cadre
                )
        })
    };
    let [street, word, eyes] = [
        others(EngagementLane::Street),
        others(EngagementLane::Word),
        others(EngagementLane::Eyes),
    ];
    let mut hands = BTreeSet::new();
    for most in 0..=cadre.len().min(4) {
        let core: Vec<usize> = organizer
            .iter()
            .chain(&learning)
            .chain(cadre.iter().take(most))
            .copied()
            .take(ENGAGEMENT_HAND_MAX)
            .collect();
        let room = ENGAGEMENT_HAND_MAX - core.len();
        for see in 0..=room {
            for speak in 0..=room - see {
                let picked: Vec<usize> = core
                    .iter()
                    .chain(eyes.iter().take(see))
                    .chain(word.iter().take(speak))
                    .chain(street.iter().take(room - see - speak))
                    .copied()
                    .collect();
                let mut hand = [ENGAGEMENT_UNUSED; ENGAGEMENT_HAND_MAX];
                for (slot, at) in hand.iter_mut().zip(picked) {
                    *slot = u8::try_from(at).expect("a deck position");
                }
                hands.insert(hand);
            }
        }
    }
    hands
}

pub(super) fn open(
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

/// The largest ask the previews leave open at `workplace` (none: the organizer's own).
fn largest_open_call(
    previews: &[(
        String,
        OrganizerChoice,
        OrganizerAllocation,
        Result<OrganizerPreview, String>,
    )],
    workplace: Option<OrganizerStrikeTerms>,
) -> Option<OrganizerChoice> {
    previews
        .iter()
        .filter_map(|(_, choice, _, preview)| match (choice, preview) {
            (
                OrganizerChoice::CallStrike {
                    asked_steps,
                    workplace: at,
                },
                Ok(p),
            ) if p.refusal.is_none() && *at == workplace => Some(*asked_steps),
            _ => None,
        })
        .max()
        .map(|asked_steps| OrganizerChoice::CallStrike {
            asked_steps,
            workplace,
        })
}

/// The call the forecast rates best among the calls the previews leave open (ADR349 R5): the largest ask that wins
/// at any workplace, the sooner win first and the organizer's own workplace first among equals; where no ask wins
/// anywhere, the largest open ask at the workplace whose stoppage costs its employer most against its strikers' pay
/// (L over W); with no forecast, the largest open ask at the organizer's own workplace.
fn best_call(
    snapshot: &OrganizerSnapshot,
    previews: &[(
        String,
        OrganizerChoice,
        OrganizerAllocation,
        Result<OrganizerPreview, String>,
    )],
) -> Option<(OrganizerChoice, &'static str)> {
    let view = &snapshot.view;
    let open: Vec<(u16, Option<OrganizerStrikeTerms>)> = previews
        .iter()
        .filter_map(|(_, choice, _, preview)| match (choice, preview) {
            (
                OrganizerChoice::CallStrike {
                    asked_steps,
                    workplace,
                },
                Ok(p),
            ) if p.refusal.is_none() => Some((*asked_steps, *workplace)),
            _ => None,
        })
        .collect();
    let forecast_of = |workplace: Option<OrganizerStrikeTerms>| {
        view.strike_forecast.iter().find(|row| match workplace {
            Some(terms) => row.workplace == terms,
            None => !view.other_strike_workplaces.contains(&row.workplace),
        })
    };
    let call = |(asked_steps, workplace): (u16, Option<OrganizerStrikeTerms>)| {
        OrganizerChoice::CallStrike {
            asked_steps,
            workplace,
        }
    };
    // Winners: (steps, the sooner win, own first) largest.
    let winner = open
        .iter()
        .filter_map(|&(steps, workplace)| {
            let wins = forecast_of(workplace)?
                .asks
                .iter()
                .find(|ask| ask.asked_steps == steps)
                .and_then(|ask| ask.wins_after)?;
            Some((
                (steps, std::cmp::Reverse(wins), workplace.is_none()),
                (steps, workplace),
            ))
        })
        .max_by_key(|(key, _)| *key);
    if let Some((_, best)) = winner {
        return Some((
            call(best),
            "call where the forecast wins: the largest winning ask",
        ));
    }
    if view.strike_forecast.is_empty() {
        return open
            .iter()
            .filter(|(_, workplace)| workplace.is_none())
            .max_by_key(|(steps, _)| *steps)
            .map(|&best| {
                (
                    call(best),
                    "no forecast yet: the largest ask readiness allows",
                )
            });
    }
    // No ask wins anywhere: the site of the highest L over W, compared exactly, then the largest ask there.
    let ratio_better = |a: &OrganizerStrikeForecast, b: &OrganizerStrikeForecast| {
        a.lost_profit_micros
            .saturating_mul(b.strikers_pay_micros.max(1))
            .cmp(
                &b.lost_profit_micros
                    .saturating_mul(a.strikers_pay_micros.max(1)),
            )
    };
    open.iter()
        .filter_map(|&(steps, workplace)| forecast_of(workplace).map(|row| (row, steps, workplace)))
        .max_by(|a, b| ratio_better(a.0, b.0).then(a.1.cmp(&b.1)))
        .map(|(_, steps, workplace)| {
            (
                call((steps, workplace)),
                "no ask wins anywhere: the largest ask at the best L/W site",
            )
        })
}

/// The forecast the view carries at a workplace: as a place to call, or as another workplace of the county. The
/// view carries every county workplace's; the client's known view shows one only once investigated (R7).
pub(super) fn forecast_row(
    view: &OrganizerView,
    workplace: OrganizerStrikeTerms,
) -> Option<&OrganizerStrikeForecast> {
    view.strike_forecast
        .iter()
        .chain(&view.county_forecast)
        .find(|row| row.workplace == workplace)
}

/// How good a forecast is: its largest ask that wins and the sooner win, then L over W, compared exactly.
fn forecast_order(a: &OrganizerStrikeForecast, b: &OrganizerStrikeForecast) -> Ordering {
    let winning = |row: &OrganizerStrikeForecast| {
        row.asks
            .iter()
            .filter_map(|ask| {
                ask.wins_after
                    .map(|wins| (ask.asked_steps, std::cmp::Reverse(wins)))
            })
            .max()
    };
    winning(a).cmp(&winning(b)).then_with(|| {
        a.lost_profit_micros
            .saturating_mul(b.strikers_pay_micros.max(1))
            .cmp(
                &b.lost_profit_micros
                    .saturating_mul(a.strikers_pay_micros.max(1)),
            )
    })
}

/// The next county workplace to investigate: the one not yet investigated whose forecast god mode rates best (the
/// run's stand-in for a player's guess), or the first listed where the view carries no forecast.
fn next_to_investigate(view: &OrganizerView) -> Option<OrganizerStrikeTerms> {
    let investigated: BTreeSet<_> = view
        .investigated_workplaces
        .iter()
        .map(|row| (row.workplace.site_id, row.workplace.unit_id))
        .collect();
    let open: Vec<OrganizerStrikeTerms> = view
        .county_workplaces
        .iter()
        .map(|row| row.workplace)
        .filter(|workplace| !investigated.contains(&(workplace.site_id, workplace.unit_id)))
        .collect();
    open.iter()
        .filter_map(|workplace| forecast_row(view, *workplace).map(|row| (*workplace, row)))
        .max_by(|a, b| forecast_order(a.1, b.1))
        .map(|(workplace, _)| workplace)
        .or_else(|| open.first().copied())
}

/// Whether the contract we won at `workplace` holds in the next period, so that no call goes there.
pub(super) fn already_won(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> bool {
    view.won_contracts
        .iter()
        .any(|contract| contract.workplace() == workplace && contract.covers(view.period + 1))
}

/// The county workplace a newcomer investigates next: the first Where to organize lists of those not yet known, by
/// what its employer takes for each dollar of wages (ADR406 R5), until one is known where an ask is sure to win.
fn first_on_the_list(view: &OrganizerView) -> Option<OrganizerStrikeTerms> {
    let investigated = |workplace: OrganizerStrikeTerms| {
        view.investigated_workplaces
            .iter()
            .any(|row| row.workplace == workplace)
    };
    let (known, unknown): (Vec<_>, Vec<_>) = view
        .county_forecast
        .iter()
        .partition(|row| investigated(row.workplace));
    if known.iter().any(|row| {
        !already_won(view, row.workplace) && row.asks.iter().any(|ask| ask.wins_after.is_some())
    }) {
        return None;
    }
    unknown
        .into_iter()
        .filter(|row| row.strikers_pay_micros > 0)
        .max_by(|a, b| {
            a.lost_usual_profit_micros
                .saturating_mul(b.strikers_pay_micros)
                .cmp(
                    &b.lost_usual_profit_micros
                        .saturating_mul(a.strikers_pay_micros),
                )
        })
        .map(|row| row.workplace)
}

/// Where the player organizes: the investigated workplace whose known forecast is best (R7).
fn organize_target(view: &OrganizerView) -> Option<OrganizerStrikeTerms> {
    view.investigated_workplaces
        .iter()
        .filter_map(|row| {
            forecast_row(view, row.workplace).map(|forecast| (row.workplace, forecast))
        })
        .max_by(|a, b| forecast_order(a.1, b.1))
        .map(|(workplace, _)| workplace)
}

/// Each workplace's forecast in the view, our own among them: L over W, and each ask that wins one way or the other,
/// with the period it wins after where a part stoppage makes no profit and where it makes the usual profit.
fn forecasts(view: &OrganizerView) -> Vec<Value> {
    view.strike_forecast
        .iter()
        .chain(&view.county_forecast)
        .map(|row| {
            let label = view
                .county_workplaces
                .iter()
                .find(|place| place.workplace == row.workplace)
                .map_or("ours", |place| place.label.as_str());
            json!({
                "site": short(&row.workplace.site_id),
                "label": label,
                "hours": row.hours,
                "lost": row.lost_profit_micros.to_string(),
                "finished_goods_bps": row.finished_goods_bps,
                "strikers_pay": row.strikers_pay_micros.to_string(),
                "wins": row.asks.iter().filter(|ask| ask.wins_after.is_some())
                    .map(|ask| json!([ask.asked_steps, ask.wins_after])).collect::<Vec<_>>(),
            })
        })
        .collect()
}

/// What the run records of the county each period: the workplaces investigated, the target, its forecast, every
/// workplace's forecast, and the roster's member shares by workplace.
fn county_record(runtime: &DurableMaterialRuntime, snapshot: &OrganizerSnapshot) -> Value {
    let view = &snapshot.view;
    let target = organize_target(view);
    #[allow(
        clippy::cast_precision_loss,
        reason = "a ratio for the record's reading, not a mechanic"
    )]
    let target_forecast = target.and_then(|workplace| forecast_row(view, workplace)).map(|row| {
        json!({
            "l_over_w": if row.strikers_pay_micros > 0 { row.lost_profit_micros as f64 / row.strikers_pay_micros as f64 } else { 0.0 },
            "lost": row.lost_profit_micros.to_string(),
            "strikers_pay": row.strikers_pay_micros.to_string(),
            "hours": row.hours,
            "asks": row.asks.iter().map(|ask| json!([ask.asked_steps, ask.wins_after])).collect::<Vec<_>>(),
        })
    });
    let material = runtime.session().material();
    let mut by_site: std::collections::BTreeMap<String, (u64, u64)> = BTreeMap::new();
    if let Some(book) = material
        .organizer_state()
        .and_then(|state| state.organization.as_ref())
    {
        for member in book.roster.members() {
            if let Some(slice) = member.slice {
                let entry = by_site.entry(short(&slice.site_id)).or_insert((0, 0));
                entry.0 += 1;
                entry.1 += slice.households;
            }
        }
    }
    json!({
        "county_workplaces": view.county_workplaces.len(),
        "investigated": view.investigated_workplaces.iter().map(|row| json!([short(&row.workplace.site_id), row.period])).collect::<Vec<_>>(),
        "target": target.map(|workplace| short(&workplace.site_id)),
        "target_label": target.and_then(|workplace| view.county_workplaces.iter().find(|row| row.workplace == workplace)).map(|row| row.label.clone()),
        "target_forecast": target_forecast,
        "forecasts": forecasts(view),
        "other_strike_workplaces": view.other_strike_workplaces.iter().map(|terms| short(&terms.site_id)).collect::<Vec<_>>(),
        "slices_by_site": by_site.iter().map(|(site, (slices, households))| json!({"site": site, "slices": slices, "households": households})).collect::<Vec<_>>(),
        "readiness_after_fade": view.agitation.map(|notice| notice.workplace_readiness_after_fade),
    })
}

/// The own-call policy's pick: while its call stands, contact or agitate at the workplace; with no call,
/// call at the own workplace with the largest ask readiness allows.
fn own_call_choice(
    previews: &[(
        String,
        OrganizerChoice,
        OrganizerAllocation,
        Result<OrganizerPreview, String>,
    )],
    standing: Option<OrganizerStrikeCall>,
    after_fade: u32,
) -> Option<(OrganizerChoice, OrganizerAllocation, &'static str)> {
    if let Some(call) = standing {
        // While the call stands at the organizer's own workplace, the workplace contact reaches slices
        // there, which weigh the rise it asks (ADR348 R10).
        if call.workplace.is_none() && after_fade >= ORGANIZE_READINESS {
            if let Some((choice, allocation)) = open(previews, "reinforce") {
                return Some((
                    choice,
                    allocation,
                    "contact at the own workplace while the call stands",
                ));
            }
        }
        if let Some((choice, allocation)) = open(previews, "agitate-workplace") {
            return Some((choice, allocation, "agitate while the call stands"));
        }
    } else if let Some(choice) = largest_open_call(previews, None) {
        return Some((
            choice,
            OrganizerAllocation::None,
            "own-call: call at the own workplace, the largest ask readiness allows",
        ));
    }
    None
}

/// A newcomer who reads Where to strike sees an ask that is sure to win where members work, and makes people ready
/// for it rather than ask for less.
fn readied_for_a_sure_win(
    view: &OrganizerView,
    previews: &[(
        String,
        OrganizerChoice,
        OrganizerAllocation,
        Result<OrganizerPreview, String>,
    )],
) -> Option<(OrganizerChoice, OrganizerAllocation, &'static str)> {
    view.strike_forecast
        .iter()
        .filter(|row| !already_won(view, row.workplace))
        .any(|row| row.asks.iter().any(|ask| ask.wins_after.is_some()))
        .then(|| open(previews, "agitate-workplace"))
        .flatten()
        .map(|(choice, allocation)| {
            (
                choice,
                allocation,
                "newcomer: agitate until readiness allows the ask that is sure to win",
            )
        })
}

impl<'a> Player<'a> {
    fn at_turn(policy: &'a str, runtime: &DurableMaterialRuntime, actor: u64) -> Self {
        let journal = runtime
            .session()
            .material()
            .organizer_journal()
            .expect("organizer journal");
        let last_fight = journal
            .periods
            .iter()
            .rev()
            .find(|entry| {
                entry
                    .receipts
                    .iter()
                    .any(|r| r.actor_id == actor && matches!(r.choice, OrganizerChoice::Engage(_)))
            })
            .map(|entry| entry.period);
        Self {
            policy,
            last_fight,
            fight: None,
        }
    }

    /// The county workplace the policy investigates next, if any.
    fn investigates_next(&self, view: &OrganizerView) -> Option<OrganizerStrikeTerms> {
        if self.policy == NEWCOMER {
            first_on_the_list(view)
        } else if view.investigated_workplaces.len() < INVESTIGATE {
            next_to_investigate(view)
        } else {
            None
        }
    }

    /// Pick the period's choice: the line's next node when it can be declared, then the strike, then
    /// agitation at the workplace while readiness is low, then the base loop.
    #[allow(
        clippy::too_many_lines,
        reason = "one policy reads in its order of priority"
    )]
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
        if self.policy == "hold" {
            return (
                OrganizerChoice::Hold,
                OrganizerAllocation::None,
                "hold: nobody acts",
            );
        }
        if self.policy == wayne_county_race::POLICY {
            return wayne_county_race::choose(line, snapshot, previews);
        }
        let view = &snapshot.view;
        let period = view.period;
        let held: BTreeSet<String> = view
            .doctrine
            .as_ref()
            .map(|notice| notice.held.iter().map(|row| row.node.to_string()).collect())
            .unwrap_or_default();
        // The county hearing comes first while it is open: it meets once.
        if let Some((choice, allocation)) = open(previews, "hearing-joint-minutes") {
            return (choice, allocation, "answer the county hearing once");
        }
        if let Some(next) = line.iter().find(|slug| !held.contains(**slug)) {
            if let Some((choice, allocation)) = open(previews, &format!("declare:{next}")) {
                return (choice, allocation, "declare the line's next node");
            }
        }
        if let Some(picked) = self.fights(snapshot, previews) {
            return picked;
        }
        let standing = view.strike.and_then(|notice| notice.call);
        if let Some(call) = standing {
            if period.saturating_sub(call.called_period) >= STRIKE_PATIENCE {
                if let Some((choice, allocation)) = open(previews, "withdraw-strike") {
                    return (choice, allocation, "withdraw a call that has not won");
                }
            }
        }
        let after_fade = view
            .agitation
            .map_or(0, |notice| notice.workplace_readiness_after_fade);
        if self.policy == "own-call" {
            if let Some(picked) = own_call_choice(previews, standing, after_fade) {
                return picked;
            }
        }
        if standing.is_none() {
            // ADR360: call only where the forecast wins; otherwise investigate, then organize at the best known
            // forecast, agitating while the workplace hex holds too little readiness for a contact.
            if let Some((choice, why)) = best_call(snapshot, previews) {
                if why.starts_with("call where the forecast wins") {
                    return (choice, OrganizerAllocation::None, why);
                }
            }
            if self.policy == NEWCOMER {
                if let Some(picked) = readied_for_a_sure_win(view, previews) {
                    return picked;
                }
            }
            // ADR360 R6: call where a slice the organization invited elsewhere has joined, the largest ask open.
            for workplace in &view.other_strike_workplaces {
                if let Some(choice) = largest_open_call(previews, Some(*workplace)) {
                    return (
                        choice,
                        OrganizerAllocation::None,
                        "call where members exist at an organized workplace",
                    );
                }
            }
            let next = self.investigates_next(view);
            if let Some(next) = next {
                if let Some((choice, allocation)) =
                    open(previews, &format!("investigate@{}", short(&next.site_id)))
                {
                    return (choice, allocation, "investigate a county workplace");
                }
            }
            if let Some(target) = organize_target(view) {
                if after_fade >= ORGANIZE_READINESS {
                    if let Some((choice, allocation)) =
                        open(previews, &format!("organize-at@{}", short(&target.site_id)))
                    {
                        return (choice, allocation, "organize at the best known forecast");
                    }
                }
                if let Some((choice, allocation)) = open(previews, "agitate-workplace") {
                    return (
                        choice,
                        allocation,
                        "agitate to build readiness for a contact or a call",
                    );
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
        let turn = usize::try_from(period).expect("the period fits") % rotation.len();
        for offset in 0..rotation.len() {
            let label = rotation[(turn + offset) % rotation.len()];
            if let Some((choice, allocation)) = open(previews, label) {
                return (choice, allocation, "base loop");
            }
        }
        (
            OrganizerChoice::Hold,
            OrganizerAllocation::None,
            "nothing else open: hold",
        )
    }

    /// Whether this turn is one the player fights, and with which hand. A newcomer goes every few turns whatever is on
    /// file; a decent player fights twice early and then lies low until the file is clean.
    fn fights(
        &mut self,
        snapshot: &OrganizerSnapshot,
        previews: &[(
            String,
            OrganizerChoice,
            OrganizerAllocation,
            Result<OrganizerPreview, String>,
        )],
    ) -> Option<(OrganizerChoice, OrganizerAllocation, &'static str)> {
        let offer = snapshot.engagement.as_ref()?;
        let period = snapshot.view.period;
        let newcomer = self.policy == NEWCOMER;
        if period < FIRST_FIGHT
            || self
                .last_fight
                .is_some_and(|last| offer.period.saturating_sub(last) < FIGHT_EVERY)
        {
            return None;
        }
        let meeting = snapshot.view.meeting.as_ref()?;
        let learners: BTreeSet<OrganizationMemberId> = meeting
            .learners
            .iter()
            .filter(|row| row.struggle.is_none())
            .map(|row| row.member)
            .collect();
        let acts = offer
            .state
            .cases
            .iter()
            .filter(|case| case.observed_receipt)
            .count();
        let fights = offer
            .state
            .cases
            .iter()
            .filter(|case| case.brings_officers)
            .count();
        let needed = meeting
            .learners
            .iter()
            .any(|row| row.struggle.is_none() && row.turns_left() <= 2);
        if !newcomer && period > DECENT_LIES_LOW_AFTER && fights > 0 && !needed {
            return None;
        }
        // Without a crowd readied at the place no card speaks for us, and the county hears the police.
        let ready = snapshot
            .view
            .agitation
            .map_or(0, |notice| notice.workplace_readiness_after_fade);
        if !newcomer && period > DECENT_LIES_LOW_AFTER && ready < 2 * ENGAGEMENT_READINESS_UNITS {
            return open(previews, "agitate-workplace")
                .map(|(choice, allocation)| (choice, allocation, "ready a crowd for the fight"));
        }
        let (odds, hand) = hands_to_weigh(offer, &learners)
            .into_iter()
            .map(|hand| (hand_odds(offer, hand), hand))
            .max()?;
        let cards = |kind| {
            hand.iter()
                .filter_map(|at| offer.deck.get(usize::from(*at)))
                .filter(|card| card.kind == kind)
                .count()
        };
        let note = json!({
            "period": period + 1,
            "odds": odds,
            "cadre": cards(EngagementCardKind::Cadre),
            "learners": learners.len(),
            "acts_on_file": acts,
            "fights_and_strikes_on_file": fights,
            "informants": offer.state.informants.len(),
            "paid_bps": offer.state.paid_bps,
            "hand": hand.iter().filter_map(|at| offer.deck.get(usize::from(*at)))
                .map(|card| format!("{:?} {:?}", card.kind, card.strength)).collect::<Vec<_>>(),
        });
        println!("PLAY fight {note}");
        self.fight = Some(note);
        Some((
            OrganizerChoice::Engage(sealed(offer, hand)),
            OrganizerAllocation::None,
            "fight the State at the workplace",
        ))
    }

    /// The member the player brings up as cadre: one from a crew where we have one, since a strike there counts.
    fn learner(view: &OrganizerView) -> Option<OrganizationMemberId> {
        let meeting = view.meeting.as_ref()?;
        let called = view
            .strike
            .and_then(|notice| notice.call)
            .map(|call| call.workplace);
        let mut open = meeting.can_learn.clone();
        open.sort_by_key(|id| {
            let row = meeting.slices.iter().find(|row| row.member == *id);
            let at_the_strike = row.is_some_and(|row| {
                called
                    .flatten()
                    .is_some_and(|called| called.site_id == row.site_id)
            });
            (!at_the_strike, row.is_none(), *id)
        });
        open.first().copied()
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
        order.train = Self::learner(&snapshot.view);
        // Take a cadre off the job once the account holds three turns of what the job pays.
        if let Some(job) = meeting.can_go_full_time.iter().find_map(|member| {
            snapshot
                .view
                .cadre_jobs
                .iter()
                .find(|job| job.member == *member && job.earns_micros * 3 <= left)
        }) {
            order.full_time.insert(job.member);
        }
        order
    }
}

#[test]
#[ignore = "a 52-period national play-through: needs a bootstrapped BABYLON_RUNTIME_DSN and about an hour"]
#[allow(
    clippy::too_many_lines,
    reason = "one play-through walks the founding, every period and the record in causal order"
)]
fn wayne_playthrough() {
    let dsn = env("BABYLON_RUNTIME_DSN").expect("a bootstrapped local runtime database");
    let config: Config = dsn.parse().expect("the runtime DSN");
    let name = env("BABYLON_PLAYTHROUGH_SESSION").unwrap_or_else(|| "national-world".to_owned());
    let line_name = env("BABYLON_PLAYTHROUGH_LINE").unwrap_or_else(|| "mass-line".to_owned());
    let line = line_nodes(&line_name);
    let periods: u64 =
        env("BABYLON_PLAYTHROUGH_PERIODS").map_or(52, |text| text.parse().expect("periods"));
    let out_path = env("BABYLON_PLAYTHROUGH_OUT").expect("a path for the record");
    // Scratch: a run killed mid-way resumes from its database at the last committed period, appending.
    let resume = env("BABYLON_PLAYTHROUGH_RESUME").is_some();
    let policy = env("BABYLON_PLAYTHROUGH_POLICY").unwrap_or_else(|| "organize-at".to_owned());
    let read_world = env("BABYLON_PLAYTHROUGH_WORLD").is_some_and(|value| value == "on");
    let pause_before: Option<u64> = env("BABYLON_PLAYTHROUGH_PAUSE_BEFORE")
        .map(|text| text.parse().expect("turn at which to pause"));
    if let Some(turn) = pause_before {
        assert!(
            read_world && (1..=periods).contains(&turn),
            "pause requires a turn with a world check"
        );
    }
    let mut out = OpenOptions::new()
        .create(true)
        .append(resume)
        .write(true)
        .truncate(!resume)
        .open(&out_path)
        .expect("the record file");

    let started = Instant::now();
    crate::install_reader_role(&config).expect("the reader role");
    crate::observer_reader::provision_observer_role(&config).expect("the observer role");
    let campaign = CampaignId::from_uuid(Uuid::from_u128(CAMPAIGN));
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national game captures");
    let sites = wayne_sites(captured.opening());
    let economies = Economies::read(captured.opening());
    let foundation = captured
        .create_foundation(
            ReplaySessionId::try_from(name.as_str()).expect("the session name"),
            ReplaySeed::new(seed()),
        )
        .expect("the national game founds");
    let mut runtime = if resume {
        let digest = foundation.digest();
        drop(foundation);
        DurableMaterialRuntime::open(&config, campaign, digest).expect("the campaign reopens")
    } else {
        DurableMaterialRuntime::create_new(&config, campaign, foundation).expect("a new campaign")
    };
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
        "seed": seed(),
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
        "people_by_economy": people_by_economy(&runtime),
        "policy": policy,
        "city_pd": city_pd_record(&runtime),
        "wayne_sites": sites.iter().map(|site| json!([short(&site.site_id.as_bytes()), site.label, site.function])).collect::<Vec<_>>(),
    });
    if resume {
        let completed = runtime.session().completed_tick();
        let snapshot = runtime
            .organizer_snapshot()
            .expect("the saved player view reopens");
        writeln!(out, "{}", json!({"kind": "resume", "completed": completed, "policy": policy, "founded_s": founded_s, "checkpoint": checkpoint(&runtime, &snapshot)}))
            .expect("the resume is written");
        println!("PLAY resume session={name} line={line_name} policy={policy} completed {completed} opened {founded_s:.1}s");
    } else {
        writeln!(out, "{opening}").expect("the opening is written");
        println!(
            "PLAY opening session={name} line={line_name} policy={policy} founded {founded_s:.1}s"
        );
    }

    let mut ledger =
        (read_world && runtime.session().completed_tick() == 0).then(StrikeLedger::default);
    loop {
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
        if period >= periods {
            break;
        }
        let mut player = Player::at_turn(&policy, &runtime, snapshot.view.actor_id);
        let review_key = runtime
            .session()
            .material()
            .county_review()
            .and_then(|review| review.state().roster.rows.first().map(|row| row.key));
        let cash_open = organization_cash(&runtime);
        let snapshot_s = turn.elapsed().as_secs_f64();
        let planned = plan::plays(&policy);
        let previews: Vec<_> = offers(&snapshot, review_key)
            .into_iter()
            .filter(|_| !planned)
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
        let offers_s = turn.elapsed().as_secs_f64() - snapshot_s;
        let (commitment, why) = if let Some(saved) = &snapshot.pending {
            (saved.clone(), "resume the submitted command")
        } else {
            let (choice, allocation, why) = if planned {
                plan::pick(&policy, line, &snapshot.view).map_or(
                    (
                        OrganizerChoice::Hold,
                        OrganizerAllocation::None,
                        "plan: it names no act",
                    ),
                    |(choice, why)| (choice, OrganizerAllocation::None, why),
                )
            } else {
                player.choose(line, &snapshot, &previews)
            };
            let meeting = if policy == "hold" || planned {
                OrganizerMeetingOrder::default()
            } else {
                Player::meeting(&snapshot, cash_open)
            };
            // The second half of the nonce already identifies the period. Reserve zero for previews.
            let next = period.checked_add(1).expect("the next period");
            let cmd = command(&runtime, choice, allocation, meeting, next);
            match runtime.submit_organizer_command(&cmd) {
                Ok(accepted) => (accepted, why),
                Err(RuntimeSessionErrorCode::OrganizerRefused) => {
                    let hold = command(
                        &runtime,
                        OrganizerChoice::Hold,
                        OrganizerAllocation::None,
                        cmd.meeting,
                        u64::MAX,
                    );
                    let accepted =
                        runtime
                            .submit_organizer_command(&hold)
                            .unwrap_or_else(|second| {
                                panic!("hold after refusal also failed: {second:?}")
                            });
                    player.fight = None;
                    (
                        accepted,
                        "the chosen command was refused at admission: hold",
                    )
                }
                Err(error) => panic!("command submission failed: {error:?}"),
            }
        };
        assert_eq!(commitment.resolves_period, period + 1);
        let choice = commitment.command.choice;
        let advance = Instant::now();
        let actions = runtime.next_action_batch().expect("the period's actions");
        let world = read_world.then(|| prepared_receipts(&runtime, &actions));
        if pause_before == Some(commitment.resolves_period) {
            let (_, expected) = world
                .as_ref()
                .expect("world check")
                .as_ref()
                .expect("a valid detached close");
            let saved = runtime
                .organizer_snapshot()
                .expect("the accepted command is visible");
            assert_eq!(saved.pending.as_ref(), Some(&commitment));
            let pending = json!({
                "kind": "pending", "commitment": commitment, "actions": actions.canonical_bytes(),
                "expected_tick": expected.canonical_bytes(), "checkpoint": checkpoint(&runtime, &saved),
            });
            writeln!(out, "{pending}").expect("record the uninterrupted result before quitting");
            return;
        }
        if let Some(Ok((receipts, _))) = &world {
            if let Some(book) = &mut ledger {
                book.period(runtime.session().material(), &receipts.withheld);
            }
        } else {
            ledger = None;
        }
        let advance = if read_world { Instant::now() } else { advance };
        let committed = runtime.advance_and_commit(&mut CollectingSink::default(), &actions);
        let advance_s = advance.elapsed().as_secs_f64();
        let world = world.map(|prepared| match (prepared, &committed) {
            (Ok((receipts, expected)), Ok(tick)) => {
                assert_eq!(
                    &expected, tick,
                    "the committed close differs from the detached one"
                );
                assert_eq!(runtime.tail(), Some(tick));
                assert_eq!(
                    runtime
                        .session()
                        .current_world_hash()
                        .expect("the closed world"),
                    tick.result_world_hash()
                );
                let mut record = world_record(&economies, &receipts);
                record["receipts_match"] =
                    json!(expected.receipt_digest() == tick.receipt_digest());
                record["identity"] = json!(tick.canonical_bytes());
                record["county_grants"] = county_grants(&runtime, &receipts);
                record["public_money"] = public_money(&economies, &receipts);
                record["office_budgets"] = office_budgets(&economies, &runtime);
                record["strikes"] = strikes_record(ledger.as_ref(), runtime.session());
                record
            }
            (Ok(_), Err(_)) => json!({"receipts_match": false, "error": "the period was refused"}),
            (Err(error), _) => json!({"receipts_match": false, "error": error}),
        });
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
            "allocation": commitment.command.allocation,
            "meeting": commitment.command.meeting,
            "fight": player.fight,
            "submitted": {"resolves": commitment.resolves_period},
            "commitment": commitment,
            "actions": actions.canonical_bytes(),
            "committed": match &committed { Ok(t) => json!({"tick": t}), Err(e) => json!({"error": e}) },
            "snapshot": view_record(&snapshot),
            "organization_cash_open": cash_open,
            "organization_cash_close": organization_cash(&runtime),
            "people_close": people_at_work(&runtime, workplace_site),
            "people_by_economy_close": people_by_economy(&runtime),
            "leanings_close": persons_by_leaning(&runtime),
            "classes_close": persons_by_class(&runtime),
            "abroad": serde_json::to_value(&snapshot.abroad).unwrap_or(Value::Null),
            "land": serde_json::to_value(&snapshot.land).unwrap_or(Value::Null),
            "contradictions": serde_json::to_value(&snapshot.contradictions).unwrap_or(Value::Null),
            "locals": serde_json::to_value(&snapshot.locals).unwrap_or(Value::Null),
            "allies": serde_json::to_value(&snapshot.allies).unwrap_or(Value::Null),
            "world_close": world,
            "money_close": total_money(&runtime),
            "recruit_close": recruit_record(&runtime),
            "county_close": county_record(&runtime, &snapshot),
            "city_pd_close": city_pd_record(&runtime),
            "race_close": wayne_county_race::record(&runtime),
            "wayne_ranking": wayne_ranking(&runtime, &sites, workplace_site),
            "seconds": {"snapshot": snapshot_s, "previews": offers_s, "advance": advance_s, "turn": turn.elapsed().as_secs_f64()},
        });
        writeln!(out, "{record}").expect("the period is written");
        out.flush().expect("the record is flushed");
        assert!(!failed, "period {period} could not advance: {committed:?}");
        if read_world {
            assert_eq!(
                record["world_close"]["receipts_match"], true,
                "period {period}: {}",
                record["world_close"]["error"]
            );
        }
        let (workplaces, landlords) = plan::wins(&snapshot.view);
        if planned {
            for margin in plan::margins(&snapshot.view) {
                println!("PLAY margin at period {period}: {margin}");
            }
        }
        println!("PLAY wins so far at period {period}: {workplaces} workplaces, {landlords} landlords gave way now");
        println!(
            "PLAY period {period} -> {} choice={} why=\"{why}\" advance {advance_s:.1}s turn {:.1}s",
            period + 1,
            serde_json::to_string(&choice).unwrap_or_default(),
            turn.elapsed().as_secs_f64()
        );
    }
    // The last close's snapshot, so the record holds what the player sees after the final period.
    let snapshot = runtime.organizer_snapshot().expect("the final player view");
    let last = json!({
        "kind": "final",
        "checkpoint": checkpoint(&runtime, &snapshot),
        "abroad": serde_json::to_value(&snapshot.abroad).unwrap_or(Value::Null),
        "land": serde_json::to_value(&snapshot.land).unwrap_or(Value::Null),
        "snapshot": view_record(&snapshot),
        "organization_cash": organization_cash(&runtime),
        "people": people_at_work(&runtime, workplace_site),
        "city_pd": city_pd_record(&runtime),
        "seconds_total": started.elapsed().as_secs_f64(),
    });
    writeln!(out, "{last}").expect("the final record is written");
}

/// Scratch diagnosis: reopen a play-through's campaign at its last committed period, prepare the next period
/// as the runtime would, and compare each decision the period's events would store with the stored row of the
/// same digest.
#[test]
#[ignore = "a diagnosis of a stored play-through: needs BABYLON_RUNTIME_DSN and BABYLON_PLAYTHROUGH_SESSION"]
fn wayne_decision_conflict_diagnosis() {
    let dsn = env("BABYLON_RUNTIME_DSN").expect("a runtime database");
    let config: Config = dsn.parse().expect("the runtime DSN");
    let name = env("BABYLON_PLAYTHROUGH_SESSION").unwrap_or_else(|| "national-world".to_owned());
    let campaign = CampaignId::from_uuid(Uuid::from_u128(CAMPAIGN));
    let foundation = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national game captures")
    .create_foundation(
        ReplaySessionId::try_from(name.as_str()).expect("the session name"),
        ReplaySeed::new(seed()),
    )
    .expect("the national game founds");
    let digest = foundation.digest();
    drop(foundation);
    let runtime =
        DurableMaterialRuntime::open(&config, campaign, digest).expect("the campaign reopens");
    let next = runtime.session().completed_tick() + 1;
    let mut client = runtime.organizer_connection().expect("a connection");
    let pending = crate::organizer_runtime::pending(&mut client, campaign, next)
        .expect("the pending command");
    println!(
        "DIAG completed {} pending {:?}",
        next - 1,
        pending.as_ref().map(|p| p.command.choice)
    );
    let actions = runtime.next_action_batch().expect("the period's actions");
    let candidate = runtime
        .session()
        .prepare_advance_with_organizer(&actions, pending.as_ref())
        .expect("the period prepares");
    for decision in candidate.events().decisions() {
        let rows = client
            .query(
                "SELECT resolve_tick, decision_kind, body_json FROM babylon_state.event_decision_v1 WHERE campaign_id=$1::uuid AND decision_digest=$2",
                &[campaign.as_uuid(), &&decision.digest[..]],
            )
            .expect("the stored decisions");
        let body = String::from_utf8_lossy(&decision.body_json).to_string();
        println!(
            "DIAG decision {:?} digest {} stored {}",
            decision.kind,
            hex8(&decision.digest),
            rows.len()
        );
        for row in rows {
            let tick: i64 = row.get(0);
            let kind: &str = row.get(1);
            let stored: &[u8] = row.get(2);
            let equal = stored == decision.body_json.as_slice();
            println!("DIAG   stored at tick {tick} kind {kind} equal {equal}");
            if !equal {
                println!(
                    "DIAG   stored {}",
                    truncated(String::from_utf8_lossy(stored).to_string(), 4000)
                );
                println!("DIAG   new    {}", truncated(body.clone(), 4000));
            }
        }
    }
}

/// Each line the run can play is one trunk of the doctrine tree, root first, and the anti-imperialist line is
/// among them: with economism it is one of the two lines that open the strike (PER-386).
#[test]
fn each_line_the_run_plays_is_a_trunk_of_the_doctrine_tree_root_first() {
    let catalog = babylon_practice_contract::doctrine_tree_catalog();
    for line in [
        "mass-line",
        "democratic-centralism",
        "trade-union",
        "anti-imperialist",
    ] {
        let nodes = line_nodes(line);
        let parents: Vec<Option<String>> = nodes
            .iter()
            .map(|slug| {
                catalog
                    .nodes()
                    .find(|node| node.id.to_string() == *slug)
                    .unwrap_or_else(|| panic!("{line}: {slug} is a node of the tree"))
                    .parent
                    .as_ref()
                    .map(ToString::to_string)
            })
            .collect();
        assert_eq!(
            parents,
            vec![None, Some(nodes[0].to_owned()), Some(nodes[1].to_owned())],
            "{line} runs its root, then each node on the one before"
        );
    }
}
