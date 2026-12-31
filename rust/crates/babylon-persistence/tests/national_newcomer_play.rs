//! A newcomer who plays decently, on the real tick and in memory: it does what the screens say. It investigates in the
//! order Where to organize lists the county's workplaces, organizes where an ask is sure to win, calls that ask, and
//! fights City PD when its own guess of the odds is good enough. One line a period: the order, the organization, the
//! movement's proof, and how people lean in the country and in Wayne County.
//!
//! `cargo test -p babylon-persistence --test national_newcomer_play -- --ignored --nocapture`, with
//! `BABYLON_TICK_PERIODS` periods, `PLAY_ODDS` the least chance in a hundred it fights at, `PLAY_FIGHT_FROM`, and `PLAY_SITE` the start of the
//! identity of the one workplace it organizes at. `PLAY_AID` has it give local aid every that many periods, counted
//! from `PLAY_AID_FROM`, and `PLAY_LEAVE` has it leave the militia alone when it comes. When the
//! militia comes (ADR481) it does what the warning offers: it meets them where its guess of the odds is good enough, and
//! keeps to its routine where it is not. Once one more win breaks the militia up, it goes and finishes it (ADR507).
//! `PLAY_TRAIN` has it bring up cadre from that period on, one at a time. `PLAY_LOOK` has it look over that many
//! workplaces first, since what it learned there is a card in a fight.
//! `PLAY_SPREAD` has it organize at two workplaces, call a strike at one of them in that period or as soon as it can, sure
//! or not, and take the same strike to the other (ADR506).
//! `PLAY_BRAWL` has it fight every period from that one on, the militia where there is somebody of it to find and the
//! State where there isn't. `PLAY_VIEWS` is a folder for the organizer's view of each period. `PLAY_SEED` starts another
//! game.
//!
//! `PLAY_HIRE` plays it without part of what employers go by (ADR482): `alike`, `nation` or `record`, or `level` with
//! everyone in the county turned away equally. `PLAY_CALLED` changes how often employers call Black people back, in
//! ten-thousandths, and nothing else: by one, it shows how far two games drift apart by luck.
//!
//! `PLAY_GIVE` has it ask its member households for more hours, up to that many, as far as every crew stays: two while it
//! grows, and all of them from period `PLAY_GIVE_ALL` on. `PLAY_CARE` has it send them to the care program from that
//! period to the one before `PLAY_CARE_UNTIL`, and with `PLAY_CARE_EVERY` and `PLAY_CARE_FOR` only for so many periods of
//! every so many. `PLAY_LEFT_OUT` has it go, from that period on, to one workplace after another where the most people work
//! whom the transfer from abroad misses.
//!
//! `PLAY_ARREST=alike` has the police arrest people of every nation alike (ADR486).
//!
//! `PLAY_RACE` has it run for the home district's seat as well. `PLAY_ORDERS` is a file it writes its orders to, and
//! with `PLAY_FOLLOW` a game plays the orders of that file instead of its own, so that two games differ by what
//! employers do and not by what the player does; `PLAY_NO_STRIKES` leaves out its calls. Each period prints a
//! `NATION` line a nation (`support/by_nation.rs`) and a `COUNTY` line.
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write as _;
use std::time::Instant;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{FinalDemandPrincipalId, GoodId, SiteId};
use babylon_persistence::economic_catalog::{
    self, CapturedEconomicCatalog, EconomicCatalogInput, EconomicOpening, SourceArtifact,
    SourceArtifactKind,
};
use babylon_persistence::identity::CampaignId;
use babylon_practice_contract::{
    EngagementBook, EngagementLane, EngagementOutcome, EngagementResult, EngagementStateSide,
    FactionChance, FactionTarget, OrganizationMemberId, OrganizerAllocation, OrganizerChoice,
    OrganizerCommand, OrganizerCommitment, OrganizerEngagement, OrganizerHearingOffer,
    OrganizerInquiry, OrganizerMeetingOrder, OrganizerMemberHours, OrganizerStrikeForecast,
    OrganizerStrikeTerms, OrganizerView, TreeNodeId, ENGAGEMENT_HAND_MAX, ENGAGEMENT_PLAY_MAX,
    ENGAGEMENT_UNUSED,
};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{
    self, EngagementOffer, MaterialTickReceipts, PlaceMoves, StrikeForecastReceipts,
};
use babylon_tick::nations;
use babylon_tick::prisons;
use babylon_tick::replay_session::ReplayCommitDisposition;
use uuid::Uuid;

#[path = "support/by_nation.rs"]
mod by_nation;
use by_nation::Reading;
#[path = "support/county_page.rs"]
mod county_page;
#[path = "support/hours.rs"]
mod hours;
#[path = "support/left_out.rs"]
mod left_out;
#[path = "support/race.rs"]
mod race;
#[path = "support/region_politics.rs"]
mod region_politics;

type Live = MaterialReplaySession<HypergraphStore>;

const LINE: [&str; 4] = [
    "social-investigation",
    "from-the-masses-to-the-masses",
    "serve-the-people",
    // Without a line on strikes nobody can call one.
    "labour-aristocracy-thesis",
];
const WAYNE: &str = "county:26163";
/// The workplaces the player looks at before it settles for the best it knows.
const LOOKS: usize = 5;
/// The periods it gives a call that has not won.
const PATIENCE: u64 = 6;
/// The readiness it wants before it organizes: enough to reach four households at once.
const READY: u32 = 4;

fn env<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::var(name).ok().and_then(|text| text.parse().ok())
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").expect("a line is written");
    out.flush().expect("the line is flushed");
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").expect("a string takes text");
        text
    })
}

fn admit(
    live: &Live,
    choice: OrganizerChoice,
    train: Option<OrganizationMemberId>,
) -> Result<OrganizerCommitment, String> {
    let config = live.material().organizer_config().ok_or("no organizer")?;
    let state = live.material().organizer_state().ok_or("no organizer")?;
    babylon_practice_contract::admit_organizer(
        config,
        state,
        &OrganizerCommand {
            meeting: OrganizerMeetingOrder {
                train,
                members_give: hours::asked(&view(live, None)),
                ..OrganizerMeetingOrder::default()
            },
            allocation: if choice == OrganizerChoice::LocalAid {
                OrganizerAllocation::Aid {
                    food_quantity: 1,
                    cash_micros: 0,
                }
            } else {
                OrganizerAllocation::None
            },
            campaign_id: config.campaign_id,
            actor_id: config.controlled_actor_id,
            authority_id: config.input_authority_id,
            expected_period: state.period,
            content_digest: config.content_digest,
            resource_digest: babylon_practice_contract::organizer_resource_digest()
                .map_err(|error| format!("{error:?}"))?,
            nonce: [7; 16],
            choice,
        },
    )
    .map_err(|error| format!("{error:?}"))
}

/// What the player sees: the organizer's view, with the forecasts of calls read from the last close.
fn view(live: &Live, last: Option<&StrikeForecastReceipts>) -> OrganizerView {
    let register = live.material();
    let config = register.organizer_config().expect("the organizer");
    let mut view = babylon_practice_contract::organizer_view(
        config,
        register.organizer_state().expect("the organizer"),
        register.organizer_journal().expect("the organizer"),
        config.controlled_actor_id,
    )
    .expect("the organizer's view");
    if let Some(last) = last {
        view.strike_forecast = material_world::strike_forecasts(register, last).unwrap_or_default();
        view.county_forecast = material_world::county_forecasts(register, last).unwrap_or_default();
    }
    view
}

fn wins(row: &OrganizerStrikeForecast) -> Option<(u16, Reverse<u32>)> {
    row.asks
        .iter()
        .filter_map(|ask| {
            ask.wins_after
                .map(|after| (ask.asked_steps, Reverse(after)))
        })
        .max()
}

fn already_won(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> bool {
    view.won_contracts
        .iter()
        .any(|contract| contract.workplace() == workplace && contract.covers(view.period + 1))
}

/// The strongest hand of the deck by the player's own guess: the State's deck as the county shows it, against dice of
/// the player's own and never the period's. With the chance in a hundred that the fight ends as `good` says.
fn best_hand(
    offer: &EngagementOffer,
    side: &EngagementStateSide,
    good: fn(&EngagementResult) -> bool,
) -> Option<(u32, OrganizerEngagement)> {
    let deck = &offer.deck;
    let lane = |lane: EngagementLane| {
        let mut held: Vec<usize> = (0..deck.len())
            .filter(|&at| deck[at].lane() == lane)
            .collect();
        held.sort_by_key(|&at| Reverse(deck[at].strength.weight()));
        held
    };
    let (street, eyes, word) = (
        lane(EngagementLane::Street),
        lane(EngagementLane::Eyes),
        lane(EngagementLane::Word),
    );
    let mut best = (0, None);
    for s in 0..=street.len().min(ENGAGEMENT_HAND_MAX) {
        for e in 0..=eyes.len().min(ENGAGEMENT_HAND_MAX - s) {
            for w in 0..=word.len().min(ENGAGEMENT_HAND_MAX - s - e) {
                let hand: Vec<usize> = street[..s]
                    .iter()
                    .chain(&eyes[..e])
                    .chain(&word[..w])
                    .copied()
                    .collect();
                if hand.is_empty() {
                    continue;
                }
                let mut picked = [ENGAGEMENT_UNUSED; ENGAGEMENT_HAND_MAX];
                for (slot, at) in picked.iter_mut().zip(hand) {
                    *slot = u8::try_from(at).expect("a deck position fits in a hand");
                }
                let engagement = OrganizerEngagement {
                    site: offer.site,
                    deck: offer.deck_digest,
                    hand: picked,
                    plays: [ENGAGEMENT_UNUSED; ENGAGEMENT_PLAY_MAX],
                    auto: true,
                    seeks_faction: side
                        .faction
                        .as_ref()
                        .is_some_and(|faction| faction.target == FactionTarget::Sought),
                };
                // Use the disclosed file and the patrols answering this hand's cadre.
                // Guess with independent dice, never the period's key.
                let mut setup = babylon_practice_contract::engagement_setup(
                    &engagement,
                    deck,
                    side,
                    [0x5a; 32],
                )
                .expect("the hand names distinct cards from this offer");
                let mut through = 0_u32;
                for guess in 0..400_u32 {
                    setup.key[..4].copy_from_slice(&guess.to_be_bytes());
                    through += u32::from(
                        babylon_practice_contract::replay_engagement(&setup, &[], true)
                            .ok()
                            .and_then(|fight| fight.result().map(good))
                            .unwrap_or(false),
                    );
                }
                if through > best.0 {
                    best = (through, Some(engagement));
                }
            }
        }
    }
    best.1.map(|hand| (best.0 / 4, hand))
}

fn held_the_street(result: &EngagementResult) -> bool {
    matches!(
        result.outcome,
        EngagementOutcome::Clean | EngagementOutcome::Costly
    )
}

/// Whether an ask at the workplace is sure to win and is not won yet.
fn still_to_win(view: &OrganizerView, row: &OrganizerStrikeForecast) -> bool {
    !already_won(view, row.workplace) && wins(row).is_some()
}

/// The calls that are sure to win where members work, the largest ask first.
fn sure_calls(view: &OrganizerView) -> Vec<Wish> {
    let mut sure: Vec<_> = view
        .strike_forecast
        .iter()
        .filter(|row| !already_won(view, row.workplace))
        .flat_map(|row| {
            row.asks.iter().filter_map(|ask| {
                let after = Reverse(ask.wins_after?);
                Some((ask.asked_steps, after, row.workplace))
            })
        })
        .collect();
    sure.sort_by_key(|row| Reverse((row.0, row.1)));
    sure.into_iter()
        .map(|(asked_steps, _, at)| {
            let other = view.other_strike_workplaces.contains(&at);
            let workplace = other.then_some(at);
            let call = OrganizerChoice::CallStrike {
                asked_steps,
                workplace,
            };
            (call, "call an ask that is sure to win")
        })
        .collect()
}

/// The order of Where to organize: what the owner takes for each dollar of wages (ADR406 R5).
fn by_what_the_owner_takes(a: &OrganizerStrikeForecast, b: &OrganizerStrikeForecast) -> Ordering {
    let left = a
        .lost_usual_profit_micros
        .saturating_mul(b.strikers_pay_micros);
    left.cmp(
        &b.lost_usual_profit_micros
            .saturating_mul(a.strikers_pay_micros),
    )
}

/// Growth at one workplace, named by the start of its identity: what a player does who organizes the people the transfer
/// misses where most of them work, and not where a strike would win.
fn growth_at(view: &OrganizerView, site: &str) -> Vec<Wish> {
    let Some(place) = view
        .county_workplaces
        .iter()
        .find(|place| hex(&place.workplace.site_id).starts_with(site))
    else {
        return Vec::new();
    };
    let workplace = place.workplace;
    let inquiry = OrganizerInquiry::Workplace(workplace);
    let known = view
        .investigated_workplaces
        .iter()
        .any(|row| row.workplace == workplace);
    let ready = view
        .agitation
        .is_some_and(|notice| notice.workplace_readiness_after_fade >= READY);
    if !known {
        vec![(OrganizerChoice::Inquiry(inquiry), "investigate")]
    } else if ready {
        vec![(OrganizerChoice::OrganizeAt { workplace }, "organize")]
    } else {
        Vec::new()
    }
}

/// Growth: investigate until a workplace is known where an ask is sure to win, or [`LOOKS`] are known, then organize at
/// the best one known.
fn growth(view: &OrganizerView) -> Vec<Wish> {
    if let Some(site) = env::<String>("PLAY_SITE") {
        return growth_at(view, &site);
    }
    let mut wishes = Vec::new();
    let known = |row: &&OrganizerStrikeForecast| {
        let mut investigated = view.investigated_workplaces.iter();
        investigated.any(|other| other.workplace == row.workplace)
    };
    let county = view.county_forecast.iter();
    let sure = county
        .clone()
        .filter(known)
        .any(|row| still_to_win(view, row));
    let looked = view.investigated_workplaces.len();
    if (!sure && looked < LOOKS) || looked < env("PLAY_LOOK").unwrap_or(0) {
        let first = county
            .clone()
            .filter(|row| !known(row) && row.strikers_pay_micros > 0)
            .max_by(|a, b| by_what_the_owner_takes(a, b));
        wishes.extend(first.map(|row| {
            let inquiry = OrganizerInquiry::Workplace(row.workplace);
            (OrganizerChoice::Inquiry(inquiry), "investigate")
        }));
    }
    let ready = view
        .agitation
        .is_some_and(|notice| notice.workplace_readiness_after_fade >= READY);
    if ready {
        let target = county
            .chain(&view.strike_forecast)
            .filter(known)
            .max_by(|a, b| {
                let key = |row| (still_to_win(view, row), wins(row));
                key(a)
                    .cmp(&key(b))
                    .then_with(|| by_what_the_owner_takes(a, b))
            });
        wishes.extend(target.map(|row| {
            let workplace = row.workplace;
            (OrganizerChoice::OrganizeAt { workplace }, "organize")
        }));
    }
    wishes
}

/// Two workplaces and one strike: organize where nobody of ours works yet once somebody does elsewhere, then from `from` on
/// call people out wherever members work and the strike doesn't stand, for the ask the forecast gives the best chance.
fn spread(view: &OrganizerView, from: u64) -> Vec<Wish> {
    let slices = view.meeting.iter().flat_map(|meeting| &meeting.slices);
    let crews: BTreeSet<_> = slices.map(|row| (row.site_id, row.unit_id)).collect();
    let has_crew = |at: OrganizerStrikeTerms| crews.contains(&(at.site_id, at.unit_id));
    let calls = view.strike.and_then(|strike| strike.call);
    let calls: Vec<_> = calls.iter().chain(&view.strike_spread).collect();
    if calls.is_empty() && (crews.len() < 2 || view.period + 1 < from) {
        let ready = view
            .agitation
            .is_some_and(|notice| notice.workplace_readiness_after_fade >= READY);
        let known = |row: &&OrganizerStrikeForecast| {
            let mut investigated = view.investigated_workplaces.iter();
            investigated.any(|other| other.workplace == row.workplace)
        };
        let beside = view
            .county_forecast
            .iter()
            .filter(known)
            .filter(|row| !has_crew(row.workplace))
            .max_by(|a, b| by_what_the_owner_takes(a, b));
        return match beside {
            Some(row) if ready && crews.len() == 1 => {
                let workplace = row.workplace;
                vec![(OrganizerChoice::OrganizeAt { workplace }, "organize beside")]
            }
            _ => Vec::new(),
        };
    }
    let help = view
        .strike_help
        .as_ref()
        .filter(|help| help.sent_to.is_none());
    let send = help
        .filter(|help| help.someone_to_send)
        .and_then(|help| help.stands_at.first())
        .map(|at| {
            let to = OrganizerMemberHours::Strike(*at);
            (
                OrganizerChoice::SendMembers { to },
                "send members to the strike",
            )
        });
    let calls = view
        .strike_forecast
        .iter()
        .filter(|row| has_crew(row.workplace))
        .flat_map(|row| {
            let other = view.other_strike_workplaces.contains(&row.workplace);
            let workplace = other.then_some(row.workplace);
            let mut asks: Vec<_> = row.asks.iter().collect();
            asks.sort_by_key(|ask| (ask.wins_after.is_none(), Reverse(ask.asked_steps)));
            asks.into_iter().map(move |ask| {
                let asked_steps = ask.asked_steps;
                let call = OrganizerChoice::CallStrike {
                    asked_steps,
                    workplace,
                };
                (call, "take the strike there")
            })
        });
    send.into_iter().chain(calls).collect()
}

/// What each strike's tie on the graph holds: when it was called and began, and each group's hours struck, helped and
/// worked through it.
fn strike_lines(live: &Live) -> Vec<String> {
    let session = live.graph_session();
    let graph = session.graph();
    let tie = |id, field| graph.hyperedge_attribute(id, field).unwrap_or(-1.0);
    graph
        .hyperedges("STRIKE")
        .into_iter()
        .map(|id| {
            let mut text = format!(
                "STRIKE called {} began {} out {} end {}:",
                tie(id, "strike/called"),
                tie(id, "strike/began"),
                tie(id, "strike/turns"),
                tie(id, "strike/end"),
            );
            for member in graph.members_of(id).expect("a strike's groups") {
                let hours = ["hours", "helped", "through"].map(|field| {
                    graph.membership_attribute(id, member, &format!("strike/{field}"))
                });
                if let [Ok(struck), Ok(helped), Ok(through)] = hours {
                    write!(text, " {member:?} {struck}/{helped}/{through};")
                        .expect("a string takes text");
                }
            }
            text
        })
        .collect()
}

/// A choice and why the player would make it.
type Wish = (OrganizerChoice, &'static str);

const HEARING: &str = "the hearing";
const FIGHT: &str = "a fight";
const MILITIA: &str = "meet the militia";
const FINISH: &str = "go to the militia";
/// Whom a brawler goes at when the militia can't be found.
const BRAWL: &str = "brawl with the State";

#[derive(Default)]
struct Player {
    heard: bool,
    since: Option<u64>,
    fought: Option<u64>,
    odds: u32,
}

impl Player {
    /// What the player would do next, best first, with why.
    fn wishes(&mut self, live: &Live, view: &OrganizerView) -> Vec<Wish> {
        let mut wishes: Vec<Wish> = hours::to_care(view).into_iter().collect();
        let brawls = env::<u64>("PLAY_BRAWL").is_some_and(|from| view.period + 1 >= from);
        let comes = view
            .faction
            .as_ref()
            .is_some_and(|notice| notice.coming.is_some());
        if comes && env::<u64>("PLAY_LEAVE").is_none() {
            wishes.extend(self.meet(live, view).map(|choice| (choice, MILITIA)));
            wishes.push((
                OrganizerChoice::Hold,
                "keep to the routine, for the militia",
            ));
        } else if brawls
            || view
                .faction
                .as_ref()
                .is_some_and(|notice| notice.close.is_some())
        {
            wishes.extend(self.seek(live, view, brawls));
        }
        if brawls {
            wishes.extend(self.meet(live, view).map(|choice| (choice, BRAWL)));
        }
        let from = env::<u64>("PLAY_AID_FROM").unwrap_or(0);
        let since = view.period.checked_sub(from);
        if env::<u64>("PLAY_AID")
            .zip(since)
            .is_some_and(|(every, since)| since.is_multiple_of(every))
        {
            wishes.push((OrganizerChoice::LocalAid, "local aid"));
        }
        if env::<u64>("PLAY_RACE").is_some() {
            wishes.extend(race::wishes(live));
        }
        if !self.heard {
            let minutes = OrganizerHearingOffer::JointMinutes;
            wishes.push((OrganizerChoice::InviteToHearing(minutes), HEARING));
        }
        let catalog = babylon_practice_contract::doctrine_tree_catalog();
        let races = env::<u64>("PLAY_RACE").is_some();
        for slug in if races { &race::LINE[..] } else { &LINE } {
            let node = TreeNodeId::new(slug)
                .ok()
                .and_then(|id| catalog.get(&id))
                .expect("the doctrine tree holds the node")
                .identity();
            wishes.push((
                OrganizerChoice::DeclareDoctrine { node },
                "declare the line",
            ));
        }
        let call = view.strike.and_then(|notice| notice.call);
        self.since = call.map(|call| self.since.unwrap_or(call.called_period));
        let stale = |since| view.period.saturating_sub(since) >= PATIENCE;
        if self.since.is_some_and(stale) {
            wishes.push((
                OrganizerChoice::WithdrawStrike,
                "withdraw a call that has not won",
            ));
        }
        if let Some(from) = env::<u64>("PLAY_SPREAD") {
            wishes.extend(spread(view, from));
        } else if call.is_none() {
            wishes.extend(sure_calls(view));
        }
        wishes.extend(self.fight(live, view));
        let site = view
            .agitation
            .expect("the organizer agitates")
            .workplace_cell;
        let agitate = OrganizerChoice::Agitate { site };
        if call.is_some() {
            wishes.push((agitate, "agitate while the call stands"));
        } else if view
            .strike_forecast
            .iter()
            .any(|row| still_to_win(view, row))
        {
            wishes.push((agitate, "ready people for the ask that is sure to win"));
        }
        if env::<u64>("PLAY_LEFT_OUT").is_some_and(|from| view.period + 1 >= from) {
            let ready = view
                .agitation
                .is_some_and(|notice| notice.workplace_readiness_after_fade >= READY);
            wishes.extend(left_out::go(live, view, ready));
        }
        wishes.extend(growth(view));
        wishes.push((agitate, "agitate"));
        wishes
    }

    /// The hand it would seal at its workplace, where its own guess of the odds is good enough.
    fn meet(&mut self, live: &Live, view: &OrganizerView) -> Option<OrganizerChoice> {
        let site = view.agitation?.workplace_cell;
        let offer = live.engagement_offer(site).ok()??;
        // A fight we pick is for the proof. The militia only has to be kept from what it came for.
        let good = if offer.state.faction.is_some() {
            held_the_street
        } else {
            EngagementResult::came_through
        };
        let (odds, engagement) = best_hand(&offer, &offer.state, good)?;
        self.odds = odds;
        if odds < env("PLAY_ODDS").unwrap_or(20) {
            return None;
        }
        Some(OrganizerChoice::Engage(engagement))
    }

    /// The hand it would go to the militia with (ADR507): a brawler whenever there is somebody to find, and anyone else
    /// once one more win breaks it up.
    fn seek(&mut self, live: &Live, view: &OrganizerView, brawls: bool) -> Option<Wish> {
        let site = view.agitation?.workplace_cell;
        let offer = live.engagement_offer(site).ok()??;
        let faction = offer.sought.clone()?;
        if !brawls && faction.chance == FactionChance::Thins {
            return None;
        }
        let mut table = offer.state.clone();
        table.faction = Some(faction);
        let (odds, engagement) = best_hand(&offer, &table, held_the_street)?;
        self.odds = odds;
        (odds >= env("PLAY_ODDS").unwrap_or(20))
            .then_some((OrganizerChoice::Engage(engagement), FINISH))
    }

    /// A fight, where the movement has not proven itself and the player's own guess of the odds is good enough.
    fn fight(&mut self, live: &Live, view: &OrganizerView) -> Option<Wish> {
        self.odds = 0;
        let next = view.period + 1;
        let state = live.material().organizer_state()?;
        let proven = |book: &EngagementBook| book.proven.is_some();
        if state.engagement.as_ref().is_some_and(proven)
            || next < env("PLAY_FIGHT_FROM").unwrap_or(12)
            || self.fought.is_some_and(|last| next < last + 2)
        {
            return None;
        }
        Some((self.meet(live, view)?, FIGHT))
    }

    fn choose(
        &mut self,
        live: &Live,
        view: &OrganizerView,
    ) -> Option<(OrganizerCommitment, &'static str)> {
        let train = learner(view);
        let picked = self
            .wishes(live, view)
            .into_iter()
            .find_map(|(choice, why)| {
                let accepted = admit(live, choice, train).ok()?;
                Some((accepted, why))
            })?;
        match picked.1 {
            HEARING => self.heard = true,
            FIGHT => self.fought = Some(view.period + 1),
            _ => {}
        }
        Some(picked)
    }
}

/// Whom it names to learn, the first the meeting offers, one after another from `PLAY_TRAIN` on.
fn learner(view: &OrganizerView) -> Option<OrganizationMemberId> {
    let from = env::<u64>("PLAY_TRAIN")?;
    let meeting = view.meeting.as_ref()?;
    (view.period + 1 >= from && meeting.learners.is_empty())
        .then(|| meeting.can_learn.first().copied())?
}

/// How many workplaces Where to organize lists before the first one where an ask is sure to win.
fn places_before_a_win(view: &OrganizerView) -> Option<usize> {
    let mut listed: Vec<_> = view
        .county_forecast
        .iter()
        .filter(|row| row.strikers_pay_micros > 0)
        .collect();
    listed.sort_by(|a, b| by_what_the_owner_takes(b, a));
    listed.iter().position(|row| wins(row).is_some())
}

/// Every forecast of a call in the county: what a period of the stoppage costs the owner and the strikers, in dollars,
/// and for the largest ask the periods it needs and the periods people would stay out, without the fund and with it.
fn forecasts(view: &OrganizerView) -> String {
    let mut rows: Vec<_> = view
        .county_forecast
        .iter()
        .chain(&view.strike_forecast)
        .collect();
    rows.sort_by(|a, b| by_what_the_owner_takes(b, a));
    let mut text = "FORECASTS".to_owned();
    for row in rows {
        write!(
            text,
            " | {} {} loses {} of pay {}, rate {}, hours {}, stock {:?}:",
            hex(&row.workplace.site_id[..4]),
            view.county_workplaces
                .iter()
                .find(|place| place.workplace == row.workplace)
                .map_or("its own", |place| place.label.as_str()),
            row.lost_profit_micros / 1_000_000,
            row.strikers_pay_micros / 1_000_000,
            row.rate_micros_per_hour / 10_000,
            row.hours,
            row.finished_goods_bps,
        )
        .expect("a string takes text");
        for ask in row.asks.iter().step_by(2) {
            write!(
                text,
                " {}: needs {:?} out {}/{} of {} deciders;",
                ask.asked_steps,
                ask.periods_needed,
                ask.struck_without_fund,
                ask.struck_with_fund,
                ask.deciders.len(),
            )
            .expect("a string takes text");
        }
    }
    for place in &view.county_workplaces {
        if !view
            .county_forecast
            .iter()
            .any(|row| row.workplace == place.workplace)
        {
            write!(
                text,
                " | {} {} has no forecast",
                hex(&place.workplace.site_id[..4]),
                place.label
            )
            .expect("a string takes text");
        }
    }
    text
}

fn organization_line(live: &Live, view: &OrganizerView, odds: u32) -> String {
    let state = live.material().organizer_state().expect("the organizer");
    let book = state.organization.as_ref();
    let members: u64 = book.map_or(0, |book| {
        book.roster
            .members()
            .map(|member| member.slice_households().unwrap_or(1))
            .sum()
    });
    let forecast: Vec<String> = view
        .strike_forecast
        .iter()
        .map(|row| {
            format!(
                "{}:{:?}",
                hex(&row.workplace.site_id[..4]),
                wins(row).map(|(steps, after)| (steps, after.0))
            )
        })
        .collect();
    let cadre: Vec<_> = view.meeting.iter().flat_map(|row| &row.cadre).collect();
    let learners: Vec<_> = view
        .meeting
        .iter()
        .flat_map(|row| &row.learners)
        .map(|row| (row.turns, row.struggle, row.last_turn))
        .collect();
    format!(
        "cadre {} learning {learners:?} members {members} held {} proven {:?} odds {odds} call {:?} won {} callable [{}] ready {} | sure wins in the \
         county {} of {}, the first after {:?}",
        cadre.len(),
        book.map_or(0, |book| book.detentions.len()),
        state.engagement.as_ref().and_then(|book| book.proven),
        view.strike
            .and_then(|notice| notice.call)
            .map(|call| (call.called_period, call.asked_steps)),
        view.won_contracts.len(),
        forecast.join(" "),
        view.agitation
            .map_or(0, |notice| notice.workplace_readiness),
        view.county_forecast.iter().filter(|row| wins(row).is_some()).count(),
        view.county_forecast.len(),
        places_before_a_win(view),
    )
}

/// The militia as the period closed: its people, what it did and what it does next.
fn militia_line(live: &Live) -> String {
    let state = live.material().organizer_state().expect("the organizer");
    let journal = live.material().organizer_journal().expect("the organizer");
    let last = journal.latest().and_then(|entries| entries.faction);
    state.faction.as_ref().map_or_else(
        || "MILITIA none".to_owned(),
        |book| {
            format!(
                "MILITIA {} people at {} workplaces, last came {:?}, sitting out {}, next {:?} | did {last:?}",
                book.people(),
                book.crews.len(),
                book.came,
                book.out.iter().map(|crew| crew.people).sum::<u64>(),
                book.plan.map(|plan| plan.act),
            )
        },
    )
}

/// A fight of the period: whom with, how it ended and what it cost, and what City PD's file and the officers off the street
/// make of the next one. Nothing in a period without either.
fn fight_lines(live: &Live, view: &OrganizerView) -> Vec<String> {
    let journal = live.material().organizer_journal().expect("the organizer");
    let mut lines = Vec::new();
    if let Some(record) = journal
        .latest()
        .and_then(|entries| entries.engagement.as_ref())
    {
        let hand: Vec<_> = record
            .hand
            .iter()
            .map(|card| (card.kind, card.people))
            .collect();
        lines.push(format!(
            "FIGHT with {:?}: {} | hand {hand:?} | taken {}, hurt {}, killed {}",
            record.faction,
            record.result().map_or_else(
                || format!("refused {:?}", record.refusal),
                |result| format!(
                    "{:?}, word {:?}, came through {}",
                    result.outcome,
                    result.word,
                    result.came_through()
                )
            ),
            record.captured_members().len(),
            record.members_beaten().len(),
            record.killed_members().len(),
        ));
    }
    let offer = view
        .agitation
        .and_then(|notice| live.engagement_offer(notice.workplace_cell).ok().flatten());
    if let Some(offer) = offer {
        let acts = offer.state.cases.iter().filter(|case| case.brings_officers);
        lines.push(format!(
            "STREET next: {} on file, {} of them fights or strikes, {} patrols off the street, outside {:?}, police paid {}, ultra-left {}, militia to find {:?}",
            offer.state.cases.len(),
            acts.count(),
            offer.state.patrols_away,
            offer.state.outside,
            offer.state.paid_bps,
            offer.state.ultra_left,
            offer.sought,
        ));
    }
    lines
}

/// Keep the organizer's view of the period in `PLAY_VIEWS`, where the game names a folder.
fn keep_view(view: &OrganizerView, period: u64) {
    if let Some(folder) = env::<String>("PLAY_VIEWS") {
        let text = serde_json::to_string(view).expect("the view as text");
        std::fs::write(format!("{folder}/{period}.json"), text).expect("the view is written");
    }
}

/// The game's sources. `PLAY_HIRE` leaves out what employers go by: `alike` all of it, `nation` the record and
/// `record` the nation (ADR482).
fn game_input() -> EconomicCatalogInput {
    let mut input = economic_catalog::national_game_catalog_input();
    if env::<String>("PLAY_ARREST").as_deref() == Some("alike") {
        change(&mut input, &["policy = \"by-the-record\""], "\"alike\"");
    }
    if let Some(called) = env::<u64>("PLAY_CALLED") {
        change(&mut input, &["called_bps = 7400"], called);
        return input;
    }
    let ordinary: &[&str] = match env::<String>("PLAY_HIRE").as_deref() {
        None => return input,
        Some("level") => {
            level(&mut input);
            return input;
        }
        Some("alike") => &["called_bps", "let_go_bps", "called_with_record_bps"],
        Some("nation") => &["called_with_record_bps"],
        Some("record") => &["called_bps", "let_go_bps"],
        Some(other) => panic!("PLAY_HIRE is alike, level, nation or record, not {other}"),
    };
    change(&mut input, ordinary, 10_000);
    input
}

/// Employers turn everyone of the county away as often as they turn away the county's people on average in the game as it
/// is, whatever their nation and whether or not they have a record. People who come in from outside carry no nation, so
/// this keeps the county behind its neighbors as the game does and takes away only the sorting inside it. The two
/// figures are the averages of the game with seed 319 over turns 3 to 49: 79.1 calls back for a hundred, by those who
/// look for work, and 126.7 let go for a hundred, by those who have it.
fn level(input: &mut EconomicCatalogInput) {
    change(
        input,
        &["called_bps", "let_go_bps", "called_with_record_bps"],
        10_000,
    );
    rewrite(input, |line| match line {
        "called_bps = 10000" | "let_go_bps = 10000" => String::new(),
        "settler = true" | "settler = false" => {
            format!("{line}\ncalled_bps = 7910\nlet_go_bps = 12670")
        }
        _ => line.to_owned(),
    });
}

/// Set every line of the game's defines that is one of `lines`, or whose field is, to `value`.
fn change(input: &mut EconomicCatalogInput, lines: &[&str], value: impl std::fmt::Display) {
    let mut changed = 0;
    rewrite(input, |line| {
        let field = line.split(" = ").next().unwrap_or_default();
        if lines.contains(&field) || lines.contains(&line) {
            changed += 1;
            format!("{field} = {value}")
        } else {
            line.to_owned()
        }
    });
    assert!(changed > 0, "the game says how employers hire");
}

/// Write the game's defines again, each line as `with` gives it.
fn rewrite(input: &mut EconomicCatalogInput, with: impl FnMut(&str) -> String) {
    let source = input
        .sources
        .iter_mut()
        .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
        .expect("the game's defines");
    let text = std::str::from_utf8(source.bytes()).expect("the defines are text");
    let set = text.lines().map(with);
    let set = set.collect::<Vec<_>>().join("\n") + "\n";
    *source = SourceArtifact::capture(SourceArtifactKind::NationalGamePolicy, set.into_bytes());
}

/// The county as the period closed, whoever's people they are: what the jail took in and holds, who was put out of
/// their homes, what each workplace pays an hour in cents, the lowest first, and the strike.
fn county_line(live: &Live, view: &OrganizerView) -> String {
    let graph = live.graph_session().graph();
    let sum = |kind: &str, field: &str| -> f64 {
        let nodes = graph.nodes(kind).into_iter();
        nodes
            .filter_map(|node| graph.node_attribute(node, field).ok())
            .sum()
    };
    let jail = |field: &str| -> f64 {
        let nodes = graph.nodes(prisons::PRISON).into_iter();
        let of = |node, field: &str| graph.node_attribute(node, field).unwrap_or(0.0);
        nodes
            .filter(|node| of(*node, prisons::KIND).total_cmp(&1.0).is_eq())
            .map(|node| of(node, field))
            .sum()
    };
    let mut rates: Vec<_> = view
        .county_forecast
        .iter()
        .chain(&view.strike_forecast)
        .filter(|row| row.hours > 0)
        .map(|row| {
            (
                row.rate_micros_per_hour / 10_000,
                hex(&row.workplace.site_id[..4]),
            )
        })
        .collect();
    rates.sort();
    let rates: Vec<_> = rates
        .iter()
        .map(|(rate, site)| format!("{site}:{rate}"))
        .collect();
    format!(
        "taken {:.0} for the street {:.0} in jail {:.0} in prison {:.0} | evicted {:.0} filings {:.0} | rates {} | strike {:?} won {:?}",
        jail("prison/taken"),
        jail("prison/taken-street"),
        jail("prison/held"),
        jail("prison/away"),
        sum("LANDLORD", "landlord/evicted"),
        sum("LANDLORD", "landlord/filings"),
        rates.join(" "),
        view.strike,
        view.won_contracts,
    )
}

/// The votes by nation, for the body's holder and against it, in the period that counts a primary or the general
/// election. A seat that nobody contests is not counted.
fn vote_line(live: &Live, reading: &Reading) -> Option<String> {
    let page = county_page::page(live)?;
    let now = live.completed_tick();
    let primary = page.primary.filter(|held| held.counted_period == now);
    let general = page.general.filter(|held| held.counted_period == now);
    let (which, contests) = primary
        .map(|held| ("primary", held.contests))
        .or_else(|| general.map(|held| ("general", held.contests)))?;
    let votes = reading.votes(live, &contests)?;
    let rows: Vec<_> = reading
        .names
        .iter()
        .zip(votes)
        .map(|(name, [kept, against])| format!("{name} {kept} {against}"))
        .collect();
    let totals: Vec<_> = contests.iter().map(|row| &row.totals).collect();
    Some(format!("{which}: {} | {totals:?}", rows.join(", ")))
}

/// Who works and who looks for work in the county, by nation: at work, looking, looking for all of a year, those of them
/// with a prison record, and everyone with one.
fn hiring_lines(live: &Live) -> Vec<String> {
    let session = live.graph_session();
    let graph = session.graph();
    let bodies = graph.nodes(nations::NATION_BODY).into_iter();
    bodies
        .map(|node| {
            let name = match session.stable_resolver().node_key(node) {
                Ok(StableElementKey::Node { local_name, .. }) => local_name.clone(),
                other => panic!("a nation's name: {other:?}"),
            };
            let [at_work, looking, out, record, out_record] = nations::BODY_WORK
                .map(|field| graph.node_attribute(node, field).expect("a count"));
            let lumpen = graph.node_attribute(node, nations::BODY_LUMPEN).expect("a count");
            format!(
                "HIRE {name}: {at_work} at work, {looking} looking, {out} all year, {out_record} of them with a record, {record} with one, {lumpen} lumpen"
            )
        })
        .collect()
}

/// What the player orders in `period`: its own choice, written to the file of `PLAY_ORDERS`, or with `PLAY_FOLLOW` the
/// order that file holds.
fn ordered(
    live: &Live,
    before: &OrganizerView,
    player: &mut Player,
    period: u64,
) -> Option<(OrganizerCommitment, &'static str)> {
    let Some(path) = env::<String>("PLAY_ORDERS") else {
        return player.choose(live, before);
    };
    if env::<u64>("PLAY_FOLLOW").is_none() {
        let picked = player.choose(live, before);
        let choice = picked.as_ref().map(|(accepted, _)| accepted.command.choice);
        race::write(&path, choice);
        return picked;
    }
    let choice = race::read(&path, period)?;
    let call = matches!(choice, OrganizerChoice::CallStrike { .. });
    if call && env::<u64>("PLAY_NO_STRIKES").is_some() {
        return None;
    }
    admit(live, choice, None)
        .map(|accepted| (accepted, "as the other game"))
        .map_err(|error| say(&format!("CANNOT FOLLOW {period}: {choice:?}: {error}")))
        .ok()
}

/// An order with why, as the period's line names it.
fn order_text((accepted, why): &(OrganizerCommitment, &'static str)) -> String {
    let what = match accepted.command.choice {
        OrganizerChoice::OrganizeAt { workplace }
        | OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(workplace)) => {
            hex(&workplace.site_id[..4])
        }
        OrganizerChoice::CallStrike {
            asked_steps,
            workplace,
        } => format!(
            "{asked_steps} steps at {}",
            workplace.map_or("own".to_owned(), |w| hex(&w.site_id[..4]))
        ),
        OrganizerChoice::Engage(fight) => format!("hand {:?}", fight.hand),
        _ => String::new(),
    };
    format!("{why}: {what}")
}

/// The people at work as a period closed: those who live in the counties, and those at Wayne's workplaces by whether they
/// live in Wayne.
struct Jobs {
    counties: u64,
    own: u64,
    others: u64,
}

impl Jobs {
    fn of(
        receipts: &MaterialTickReceipts,
        moves: &PlaceMoves,
        places: &BTreeMap<SiteId, EconomicLocation>,
    ) -> Self {
        let mut jobs = Self {
            counties: 0,
            own: 0,
            others: 0,
        };
        for row in &receipts.staffing_members {
            let people = moves.closing(row).expect("a member's close").0;
            let home = row.member.residence().to_string();
            let there = places.get(&row.site_id);
            if home.starts_with("county:") {
                jobs.counties += people;
            }
            if there.is_some_and(|place| place.to_string() == WAYNE) {
                if home == WAYNE {
                    jobs.own += people;
                } else {
                    jobs.others += people;
                }
            }
        }
        jobs
    }
}

/// What the opening says of goods and homes.
struct Labels {
    goods: BTreeMap<GoodId, String>,
    /// Each household group of the counties: its name, its people and whether it lives in the game's county.
    homes: BTreeMap<FinalDemandPrincipalId, (String, u64, bool)>,
}

impl Labels {
    fn read(opening: &EconomicOpening) -> Self {
        let goods = opening.commodity_labels.iter();
        let homes = opening.households.iter();
        Self {
            goods: goods.map(|row| (row.good_id, row.key.clone())).collect(),
            homes: homes
                .filter(|row| matches!(row.location, EconomicLocation::County(_)))
                .map(|row| {
                    let here = row.location.to_string() == "county:26163";
                    (
                        row.principal_id,
                        (format!("{:?}", row.subject), row.persons, here),
                    )
                })
                .collect(),
        }
    }
}

/// What homes needed and didn't get. For the county: each good or service of which any group went short, how much of all
/// they needed that was, and the groups with the part of their need. For the country: the people who went without, the
/// fewest it can be, by the need of which their group was shortest.
fn without_lines(labels: &Labels, receipts: &MaterialTickReceipts) -> Vec<String> {
    let bought = receipts.household_consumption.iter().map(|row| {
        (
            row.good_id,
            row.principal_id,
            row.unmet_quantity,
            row.required_quantity,
        )
    });
    let served = receipts.household_services.iter().map(|row| {
        (
            row.good_id,
            row.principal_id,
            row.unmet_quantity,
            row.required_quantity,
        )
    });
    let mut needs: BTreeMap<GoodId, (u64, u64, String)> = BTreeMap::new();
    let mut shortest: BTreeMap<FinalDemandPrincipalId, (u64, GoodId)> = BTreeMap::new();
    for (good, home, unmet, required) in bought.chain(served).filter(|row| row.2 > 0) {
        let Some((name, people, here)) = labels.homes.get(&home) else {
            continue;
        };
        let lacking = people * unmet / required.max(1);
        let most = shortest.entry(home).or_insert((0, good));
        *most = (*most).max((lacking, good));
        if *here {
            let need = needs.entry(good).or_default();
            need.0 += unmet;
            need.1 += required;
            write!(need.2, " {name} {unmet}/{required};").expect("a string takes text");
        }
    }
    let mut country: BTreeMap<GoodId, u64> = BTreeMap::new();
    for (people, good) in shortest.values() {
        *country.entry(*good).or_default() += people;
    }
    let name = |good| labels.goods.get(good).map_or("?", String::as_str);
    let here = needs.iter().map(|(good, (unmet, required, who))| {
        format!("WITHOUT {}: {unmet} of {required}:{who}", name(good))
    });
    let all = country
        .iter()
        .map(|(good, people)| format!("WITHOUT-US {}: {people} people", name(good)));
    here.chain(all).collect()
}

#[test]
#[ignore = "a national game played by a newcomer: about a minute a period"]
fn a_newcomer_plays_the_first_year() {
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        game_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the national campaign");
    let name: String =
        env("BABYLON_ELECTION_SESSION").unwrap_or_else(|| "adjusted/national-tick".to_owned());
    let sites = captured.opening().sites.iter();
    let places: BTreeMap<_, _> = sites.map(|site| (site.site_id, site.location)).collect();
    let labels = Labels::read(captured.opening());
    let foundation = captured
        .create_foundation(
            ReplaySessionId::try_from(name.as_str()).expect("the session"),
            ReplaySeed::new(env("PLAY_SEED").unwrap_or(319)),
        )
        .expect("the foundation");
    say(&format!(
        "OPENING graph of {} bytes",
        foundation.graph_foundation().canonical_bytes().len()
    ));
    let mut live = foundation.into_session().expect("a typed replay session");
    let mut player = Player::default();
    let mut last = None;
    for period in 1..=env::<u64>("BABYLON_TICK_PERIODS").unwrap_or(48) {
        let at = Instant::now();
        let before = view(&live, last.as_ref());
        let accepted = ordered(&live, &before, &mut player, period);
        let order = accepted
            .as_ref()
            .map_or_else(|| "none".to_owned(), order_text);
        let actions = babylon_practice_contract::organizer_action_batch(
            live.material().organizer_config().expect("the organizer"),
            live.material().organizer_state().expect("the organizer"),
            accepted.as_ref().map(|(accepted, _)| accepted),
            live.graph_session().session_identity().clone(),
        )
        .expect("the period's actions");
        let tick = live
            .prepare_advance_with_organizer(
                &actions,
                accepted.as_ref().map(|(accepted, _)| accepted),
            )
            .expect("the period closes");
        let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
            .expect("the receipts");
        last = Some(StrikeForecastReceipts::of(&receipts));
        let lacked = without_lines(&labels, &receipts);
        let moves = PlaceMoves::new(&receipts.adjustments).expect("the period's moves");
        let jobs = Jobs::of(&receipts, &moves, &places);
        drop(moves);
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("the period commits");
        let after = view(&live, last.as_ref());
        say(&format!(
            "NEWCOMER {period}: {order} | {} | {:.0} s",
            organization_line(&live, &after, player.odds),
            at.elapsed().as_secs_f64()
        ));
        say(&hours::line(&live, &after));
        say(&hours::leaning_line(&live, &after));
        say(&hours::alive_line(&live, &receipts));
        say(&left_out::line(&live));
        say(&militia_line(&live));
        for line in strike_lines(&live) {
            say(&line);
        }
        for line in fight_lines(&live, &after) {
            say(&line);
        }
        keep_view(&after, period);
        say(&format!(
            "JOBS {period}: {} at work in the counties",
            jobs.counties
        ));
        for line in hiring_lines(&live).iter().chain(&lacked) {
            say(line);
        }
        let reading = Reading::of(&live);
        drop(receipts);
        for line in reading.lines(period) {
            say(&line);
        }
        say(&format!(
            "WAYNE JOBS {period}: {} held by people of the county, {} by people who live outside it",
            jobs.own, jobs.others
        ));
        say(&format!("COUNTY {period}: {}", county_line(&live, &after)));
        if let Some(line) = vote_line(&live, &reading) {
            say(&format!("VOTES {period}: {line}"));
        }
        if env::<u64>("PLAY_FORECASTS").is_some() {
            say(&forecasts(&after));
        }
        say(&region_politics::rent_line(&live));
        for line in region_politics::lines(&live) {
            say(&line);
        }
    }
}
