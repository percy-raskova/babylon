//! The Wayne County Commission's election on the real tick (ADR364; elections and government design
//! F.3 step 9): the game's country stepped in memory through the material replay session, with an
//! organizer that grows as ADR363's plays grew it and runs for the Commission on one road. One line
//! a period: the organization's members and its campaign's reach, the petition's signatures, the
//! primary's and the general's counts as the full reader holds them, the nominees, the seats, the
//! roll call and the law, and the county's debt.
//!
//! The roads (`BABYLON_ELECTION_ROAD`): `none` (the baseline: the same growth and no campaign),
//! `larger` and `smaller` (the party's primary for the home district), and `petition` (without
//! party affiliation, filed only once the petition holds the signatures the statute asks).
//! `BABYLON_ELECTION_RELIEF_BPS` pledges county relief at that share of the unit price, which a
//! seat then moves (ADR364 R24), and `BABYLON_ELECTION_CYCLE` runs for a later cycle than 2028's.
//! `BABYLON_ELECTION_LAND_FROM` sends the members to common land from a period on (ADR441).
//! Each period also prints the politics of the regions abroad, the country's people at work and where its workers
//! stand, so the same play shows a movement at home while regions break away (ADR392).
//!
//! `cargo test -p babylon-persistence --test national_elections_play -- --ignored --nocapture`
use std::fmt::Write as _;
use std::io::Write as _;
use std::time::Instant;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::currency::Currency;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, MaterialCircuitState, OrganizationAccountId, PublicAccountId,
};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::national_economy::government::{
    self, ContestPage, CountyGovernmentPage, CountyLedgerPage, GovernmentReader, GovernmentSources,
};
use babylon_persistence::qualification_audit::aid;
use babylon_persistence::runtime_session::{
    RuntimeSessionResponse, RuntimeSessionScope, RUNTIME_SESSION_MAX_LINE_BYTES,
};
use babylon_practice_contract::{
    OrganizerAllocation, OrganizerBill, OrganizerChoice, OrganizerCommand, OrganizerCommitment,
    OrganizerConfig, OrganizerElectionCycle, OrganizerElectionTerms, OrganizerHearingOffer,
    OrganizerInquiry, OrganizerMeetingOrder, OrganizerMemberHours, OrganizerProgramme,
    OrganizerRate, OrganizerReliefUnit, OrganizerState, OrganizerStrikeTerms, PartyLine, Road,
    TreeNodeId,
};
use babylon_tick::farmland;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::MaterialWorldRegister;
use babylon_tick::replay_session::ReplayCommitDisposition;
use uuid::Uuid;

#[path = "support/region_politics.rs"]
mod region_politics;

type Live = MaterialReplaySession<HypergraphStore>;

const CAMPAIGN: Uuid = Uuid::from_u128(0x0026_1631_7036);

fn env<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::var(name).ok().and_then(|text| text.parse().ok())
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").expect("stdout");
    out.flush().expect("stdout");
}

/// Dollars, to one decimal.
fn m(micros: i128) -> String {
    let tenths = micros / 100_000;
    format!("{}.{}", tenths / 10, (tenths % 10).abs())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").expect("a string takes text");
        text
    })
}

/// The road the organization runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plan {
    None,
    Larger,
    Smaller,
    Petition,
}

impl Plan {
    fn from_env() -> Self {
        match std::env::var("BABYLON_ELECTION_ROAD").as_deref() {
            Ok("larger") => Self::Larger,
            Ok("smaller") => Self::Smaller,
            Ok("petition") => Self::Petition,
            Ok("none") | Err(_) => Self::None,
            Ok(other) => panic!("BABYLON_ELECTION_ROAD names no road: {other}"),
        }
    }

    const fn road(self) -> Option<Road> {
        match self {
            Self::None => None,
            Self::Larger => Some(Road::Primary(PartyLine::LargerParty)),
            Self::Smaller => Some(Road::Primary(PartyLine::SmallerParty)),
            Self::Petition => Some(Road::WithoutAffiliation),
        }
    }
}

/// The play's options, each from an environment variable.
struct Options {
    periods: u64,
    session: String,
    plan: Plan,
    /// The period from which the campaign is declared.
    declare_from: u64,
    /// The election the play runs for, by its place in the game's cycles: 0 for 2028's.
    cycle: usize,
    /// The period from which the members go to doors and the organizer canvasses.
    doors_from: u64,
    /// The period from which a filing in a party's primary is made.
    file_from: u64,
    /// The county pay floor the programme pledges and the seat moves, in micros an hour.
    floor_micros: i128,
    /// The county relief the programme pledges and the seat moves, in basis points of the county's
    /// unit price of relief; none where unset (the Director's ruling of 19 December 2026).
    relief_bps: Option<i128>,
    /// The period from which the members tend common land (ADR441); never where unset.
    land_from: Option<u64>,
    /// Site identities (hex prefixes) of the workplaces to investigate, in order.
    workplaces: Vec<String>,
}

impl Options {
    fn from_env() -> Self {
        let plan = Plan::from_env();
        // The primary is decisive on the larger party's road (47); the general on the others (51).
        let doors_default = match plan {
            Plan::Smaller => 45,
            Plan::None | Plan::Larger | Plan::Petition => 41,
        };
        Self {
            periods: env("BABYLON_TICK_PERIODS").unwrap_or(56),
            session: std::env::var("BABYLON_ELECTION_SESSION")
                .unwrap_or_else(|_| "adjusted/tick-third".to_owned()),
            plan,
            declare_from: env("BABYLON_ELECTION_DECLARE_FROM").unwrap_or(8),
            cycle: env("BABYLON_ELECTION_CYCLE").unwrap_or(0),
            doors_from: env("BABYLON_ELECTION_DOORS_FROM").unwrap_or(doors_default),
            file_from: env("BABYLON_ELECTION_FILE_FROM").unwrap_or(42),
            floor_micros: env::<i128>("BABYLON_ELECTION_FLOOR_CENTS").unwrap_or(2_000) * 10_000,
            relief_bps: env("BABYLON_ELECTION_RELIEF_BPS"),
            land_from: env("BABYLON_ELECTION_LAND_FROM"),
            workplaces: std::env::var("BABYLON_ELECTION_WORKPLACES")
                .unwrap_or_else(|_| "5a0e9063,677b2cf2".to_owned())
                .split(',')
                .filter(|prefix| !prefix.is_empty())
                .map(str::to_owned)
                .collect(),
        }
    }
}

/// The organizer's order `choice` as the engine admits it, or why not.
fn admit(live: &Live, choice: OrganizerChoice) -> Result<OrganizerCommitment, String> {
    let config = live.material().organizer_config().ok_or("no organizer")?;
    let state = live.material().organizer_state().ok_or("no organizer")?;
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
                .map_err(|error| format!("{error:?}"))?,
            nonce: [7; 16],
            choice,
        },
    )
    .map_err(|error| format!("{error:?}"))
}

fn node(slug: &str) -> [u8; 32] {
    let catalog = babylon_practice_contract::doctrine_tree_catalog();
    TreeNodeId::new(slug)
        .ok()
        .and_then(|id| catalog.get(&id))
        .expect("the doctrine tree holds the node")
        .identity()
}

/// The units of readiness standing at `cell`, for every class.
fn readiness(state: &OrganizerState, cell: u64) -> u32 {
    state.agitation.as_ref().map_or(0, |book| {
        book.rows()
            .iter()
            .filter(|row| row.cell == cell)
            .map(|row| row.units)
            .sum()
    })
}

/// The workers the organization holds: each slice's households, and one for each whole member.
fn workers(state: &OrganizerState) -> u64 {
    state.organization.as_ref().map_or(0, |book| {
        book.roster
            .members()
            .map(|member| member.slice_households().unwrap_or(1))
            .sum()
    })
}

/// The workplaces the play investigates: those named, in order, then the county's list in order, to
/// three.
fn chosen_workplaces(config: &OrganizerConfig, prefixes: &[String]) -> Vec<OrganizerStrikeTerms> {
    let mut chosen: Vec<OrganizerStrikeTerms> = prefixes
        .iter()
        .filter_map(|prefix| {
            config
                .county_workplaces
                .iter()
                .find(|row| hex(&row.workplace.site_id).starts_with(prefix.as_str()))
                .map(|row| row.workplace)
        })
        .collect();
    for row in &config.county_workplaces {
        if chosen.len() >= 3 {
            break;
        }
        if !chosen.contains(&row.workplace) {
            chosen.push(row.workplace);
        }
    }
    chosen.truncate(3);
    chosen
}

/// What the play has done that the books do not say.
#[derive(Default)]
struct Memory {
    moved: bool,
    never_qualified: bool,
}

/// The cycle the play runs for: `BABYLON_ELECTION_CYCLE`'s place in the game's cycles, the first
/// unless set.
fn the_cycle(terms: &OrganizerElectionTerms, options: &Options) -> OrganizerElectionCycle {
    *terms
        .cycles
        .get(options.cycle)
        .expect("the game holds the election")
}

/// The orders the play would give this period, best first, each with why.
#[allow(
    clippy::too_many_lines,
    reason = "the play's policy reads best as one list of wishes in the order it weighs them"
)]
fn wishes(
    options: &Options,
    relief: Option<OrganizerReliefUnit>,
    chosen: &[OrganizerStrikeTerms],
    memory: &mut Memory,
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Vec<(OrganizerChoice, &'static str)> {
    let period = state.period.saturating_add(1);
    let mut wishes = Vec::new();
    let agitation = config
        .agitation
        .as_ref()
        .expect("the game's organizer agitates");
    if config
        .hearing
        .as_ref()
        .is_some_and(|hearing| hearing.period == period)
    {
        wishes.push((
            OrganizerChoice::InviteToHearing(OrganizerHearingOffer::JointMinutes),
            "the county hearing",
        ));
    }
    if options.land_from.is_some_and(|from| period >= from) && !state.members_on_common_land {
        wishes.push((
            OrganizerChoice::SendMembers {
                to: OrganizerMemberHours::CommonLand,
            },
            "members to common land",
        ));
    }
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
            wishes.push((
                OrganizerChoice::DeclareDoctrine { node: node(slug) },
                "declare the line",
            ));
        }
    }
    let book = state.organization.as_ref();
    let demand_age = |workplace: &OrganizerStrikeTerms| {
        book.and_then(|book| {
            book.organizing_demands
                .iter()
                .find(|row| row.workplace == *workplace)
                .map(|row| period.saturating_sub(row.period))
        })
    };
    let investigated = |workplace: &OrganizerStrikeTerms| {
        book.is_some_and(|book| {
            book.investigated_workplaces
                .iter()
                .any(|row| row.workplace == *workplace)
        })
    };
    // The campaign's deadlines first, then a demand about to lapse, then the campaign's doors.
    let mut doors = Vec::new();
    if let (Some(road), Some(terms)) = (options.plan.road(), config.election.as_ref()) {
        let cycle = the_cycle(terms, options);
        let election = state.election.as_ref();
        let campaign = election.and_then(|book| book.campaign.as_ref());
        let seats = election.map_or(0, |book| book.seats.len());
        if seats > 0 && !memory.moved {
            wishes.push(relief.map_or_else(
                || {
                    (
                        OrganizerChoice::MoveBill {
                            bill: OrganizerBill::CountyPayFloor(OrganizerRate {
                                hourly_micros: options.floor_micros,
                            }),
                        },
                        "move the county pay floor",
                    )
                },
                |unit| {
                    (
                        OrganizerChoice::MoveBill {
                            bill: OrganizerBill::CountyRelief(unit),
                        },
                        "move county relief",
                    )
                },
            ));
        }
        let standing = campaign.filter(|_| period <= cycle.count);
        if let Some(campaign) = standing {
            let filed = campaign
                .candidacies
                .iter()
                .any(|row| row.seat == terms.home_seat);
            let closes = terms.closes(&cycle, road);
            let member = book.map(|book| book.roster.organizer().id);
            if !filed && period <= closes {
                let ready = match road {
                    Road::WithoutAffiliation => {
                        let needed = terms
                            .parties
                            .as_ref()
                            .map_or(0, |parties| parties.petition_signatures);
                        babylon_practice_contract::petition_signatures(
                            terms,
                            campaign,
                            terms.home_seat,
                        ) >= needed
                    }
                    Road::Primary(_) => period >= options.file_from,
                };
                if let (true, Some(member)) = (ready, member) {
                    wishes.push((
                        OrganizerChoice::FileCandidacy {
                            seat: terms.home_seat,
                            member,
                            road,
                        },
                        "file for the home district",
                    ));
                }
            }
            if !filed && period > closes && !memory.never_qualified {
                memory.never_qualified = true;
                say(&format!(
                    "ELECTION NEVER FILED: the filing on {road:?} closed at {closes} unfiled"
                ));
            }
            if period >= options.doors_from {
                if campaign.members_to != OrganizerMemberHours::Doors {
                    doors.push((
                        OrganizerChoice::SendMembers {
                            to: OrganizerMemberHours::Doors,
                        },
                        "members to doors",
                    ));
                }
                if readiness(state, terms.canvass_cell) >= 4 {
                    doors.push((
                        OrganizerChoice::Canvass {
                            site: terms.canvass_cell,
                        },
                        "canvass the neighbourhood",
                    ));
                }
                doors.push((
                    OrganizerChoice::Agitate {
                        site: agitation.neighbourhood_cell,
                    },
                    "agitate the neighbourhood before a canvass",
                ));
            }
        } else if campaign.is_none()
            && period >= options.declare_from
            && period <= terms.last_close(&cycle)
        {
            wishes.push((
                OrganizerChoice::DeclareCampaign {
                    programme: OrganizerProgramme {
                        county_pay_floor: Some(OrganizerRate {
                            hourly_micros: options.floor_micros,
                        }),
                        order_when_short: None,
                        private_pay_floor: None,
                        street_policing: None,
                        county_relief: relief,
                    },
                },
                "declare the campaign",
            ));
        }
    }

    // A demand about to lapse is renewed before the doors and the rest of the growth: ADR363's first
    // exploratory play lost every member when one lapsed.
    if let Some(workplace) = chosen
        .iter()
        .filter(|workplace| investigated(workplace))
        .find(|workplace| demand_age(workplace).is_some_and(|age| age >= 10))
    {
        wishes.push((
            OrganizerChoice::OrganizeAt {
                workplace: *workplace,
            },
            "renew the demand",
        ));
    }

    wishes.append(&mut doors);

    // ADR363's growth: investigate, organize where a demand is to stand, agitate between.
    for workplace in chosen.iter().filter(|workplace| !investigated(workplace)) {
        wishes.push((
            OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(*workplace)),
            "investigate a workplace",
        ));
    }
    for workplace in chosen
        .iter()
        .filter(|workplace| investigated(workplace) && demand_age(workplace).is_none())
    {
        wishes.push((
            OrganizerChoice::OrganizeAt {
                workplace: *workplace,
            },
            "declare a demand",
        ));
    }
    if readiness(state, agitation.workplace_cell) >= 8 {
        if let Some(workplace) = chosen
            .iter()
            .filter(|workplace| demand_age(workplace).is_some())
            .max_by_key(|workplace| demand_age(workplace))
        {
            wishes.push((
                OrganizerChoice::OrganizeAt {
                    workplace: *workplace,
                },
                "organize where a demand stands",
            ));
        }
    }
    wishes.push((
        OrganizerChoice::Agitate {
            site: agitation.workplace_cell,
        },
        "agitate at the workplace",
    ));
    wishes
}

/// The first wish the engine admits, with why, and the refusals before it.
fn choose(
    live: &Live,
    options: &Options,
    chosen: &[OrganizerStrikeTerms],
    memory: &mut Memory,
) -> (Option<(OrganizerCommitment, &'static str)>, Vec<String>) {
    let config = live.material().organizer_config().expect("the organizer");
    let state = live.material().organizer_state().expect("the organizer");
    let mut refused = Vec::new();
    let relief = options.relief_bps.and_then(|bps| {
        live.material()
            .county_review()
            .map(|county| OrganizerReliefUnit {
                unit_micros: county.config().unit_price_micros * bps / 10_000,
            })
    });
    for (choice, why) in wishes(options, relief, chosen, memory, config, state) {
        match admit(live, choice) {
            Ok(accepted) => return (Some((accepted, why)), refused),
            Err(error) => refused.push(format!("{why}: {error}")),
        }
    }
    (None, refused)
}

fn short(choice: &OrganizerChoice) -> String {
    match choice {
        OrganizerChoice::DeclareDoctrine { node } => {
            format!("declare_doctrine:{}", hex(&node[..4]))
        }
        OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(w)) => {
            format!("investigate:{}", hex(&w.site_id[..4]))
        }
        OrganizerChoice::OrganizeAt { workplace } => {
            format!("organize_at:{}", hex(&workplace.site_id[..4]))
        }
        OrganizerChoice::FileCandidacy { seat, road, .. } => format!("file:{seat}:{road:?}"),
        OrganizerChoice::DeclareCampaign { .. } => "declare_campaign".to_owned(),
        other => serde_json::to_string(other).unwrap_or_else(|_| format!("{other:?}")),
    }
}

/// The page of the county's government as the full reader holds it at the session's close. The
/// county's ledger is not read here (the reader that reads it is the crate's own); the debt line
/// reads the county's debt book instead.
fn page(live: &Live) -> Option<CountyGovernmentPage> {
    let terms = live.county_government()?;
    let county = live.material().county_review()?;
    government::county_government_page(
        &GovernmentSources {
            terms,
            government: county.state().government.as_ref(),
            crews: &county.config().crews,
            period: live.material().completed_tick(),
            ledger: CountyLedgerPage {
                cash_micros: 0,
                spending_limit_micros: 0,
                spending: None,
                lines: Vec::new(),
                debt: None,
            },
            book: live
                .material()
                .organizer_state()
                .and_then(|state| state.election.clone()),
            home_seat: live
                .material()
                .organizer_config()
                .and_then(|config| config.election.as_ref())
                .map(|election| election.home_seat),
        },
        &GovernmentReader::Full,
    )
    .map_err(|error| say(&format!("ELECTION PAGE REFUSED: {error}")))
    .ok()
}

/// One contest: each slate's votes and the winner, and the rows summed.
fn contest(contest: &ContestPage, organization: u64, incumbents: u64) -> String {
    let who = |id: u64| {
        if id == organization {
            "org".to_owned()
        } else if id == incumbents {
            "inc".to_owned()
        } else {
            id.to_string()
        }
    };
    let totals = contest.totals.get().map_or_else(
        |not_held| format!("not held {not_held:?}"),
        |totals| {
            let slates: Vec<String> = totals
                .slates
                .iter()
                .map(|slate| {
                    format!(
                        "{}{:?}={}",
                        who(slate.organization),
                        slate.line,
                        slate.votes
                    )
                })
                .collect();
            format!("[{}] winner {}", slates.join(" "), who(totals.winner))
        },
    );
    let mut sums = [0_u64; 5];
    for row in contest.rows.iter().filter_map(|row| row.get().ok()) {
        for (sum, value) in sums.iter_mut().zip([
            row.households,
            row.reached,
            row.kept,
            row.switched,
            row.without_hours,
        ]) {
            *sum = sum.saturating_add(value);
        }
    }
    format!(
        "seat {} {:?} holder {} standing {:?} {totals} | households {} reached {} kept {} switched {} without_hours {}",
        contest.seat,
        contest.primary,
        who(contest.holder),
        contest.standing.map(who),
        sums[0],
        sums[1],
        sums[2],
        sums[3],
        sums[4]
    )
}

/// What the organization's own account holds, the account member dues fill.
fn organization_cash(live: &Live, config: &OrganizerConfig) -> i128 {
    let CircuitAccounting::Monetary(economy) = &live.material().state().accounting else {
        return 0;
    };
    config.collection.as_ref().map_or(0, |collection| {
        economy
            .book
            .cash(AccountId::Organization(OrganizationAccountId::from_bytes(
                collection.organization_account_id,
            )))
            .map_or(0, Currency::micro_units)
    })
}

/// The organization and its campaign at the close.
fn organization_line(live: &Live) -> String {
    let config = live.material().organizer_config().expect("the organizer");
    let state = live.material().organizer_state().expect("the organizer");
    let terms = config.election.as_ref();
    let book = state.organization.as_ref();
    let campaign = state
        .election
        .as_ref()
        .and_then(|book| book.campaign.as_ref());
    let reach = campaign.map_or(0, |campaign| {
        campaign.workplaces.iter().fold(campaign.doors, |sum, row| {
            sum.saturating_add(row.households)
        })
    });
    let signatures = match (terms, campaign) {
        (Some(terms), Some(campaign)) => {
            babylon_practice_contract::petition_signatures(terms, campaign, terms.home_seat)
        }
        _ => 0,
    };
    let needed = terms
        .and_then(|terms| terms.parties.as_ref())
        .map_or(0, |parties| parties.petition_signatures);
    let demands: Vec<String> = book.map_or_else(Vec::new, |book| {
        book.organizing_demands
            .iter()
            .map(|row| format!("{}@{}", hex(&row.workplace.site_id[..4]), row.period))
            .collect()
    });
    format!(
        "members {} slices {} held {} org cash {} demands [{}] readiness w/n {}/{} | campaign {} doors {} at-work {} reach {reach} signatures {signatures}/{needed} members-to {:?} candidacies {:?} seats-held {:?}",
        workers(state),
        book.map_or(0, |book| book.roster.members().filter(|m| m.slice.is_some()).count()),
        book.map_or(0, |book| book.detentions.len()),
        m(organization_cash(live, config)),
        demands.join(" "),
        config
            .agitation
            .as_ref()
            .map_or(0, |a| readiness(state, a.workplace_cell)),
        config
            .agitation
            .as_ref()
            .map_or(0, |a| readiness(state, a.neighbourhood_cell)),
        campaign.map_or("none".to_owned(), |c| format!("{}@{}", c.election_year, c.declared_period)),
        campaign.map_or(0, |c| c.doors),
        campaign.map_or(0, |c| c.workplaces.iter().map(|row| row.households).sum::<u64>()),
        campaign.map(|c| c.members_to),
        campaign.map(|c| {
            c.candidacies
                .iter()
                .map(|row| (row.seat, row.road, row.filed_period))
                .collect::<Vec<_>>()
        }),
        state.election.as_ref().map(|book| book.seats.clone()),
    )
}

/// The county's government at the close, as the full reader holds it.
fn government_line(
    page: Option<&CountyGovernmentPage>,
    organization: u64,
    incumbents: u64,
    home_seat: u16,
) -> String {
    let Some(page) = page else {
        return " | no government page".to_owned();
    };
    let mut text = String::new();
    let candidacies: Vec<String> = page
        .candidacies
        .iter()
        .map(|row| {
            format!(
                "{}:{}:{:?}:{:?}",
                if row.organization == organization {
                    "org"
                } else {
                    "inc"
                },
                row.seat,
                row.road,
                row.filing
            )
        })
        .collect();
    let nominees: Vec<String> = page
        .nominees
        .iter()
        .filter(|row| row.seat == home_seat || row.organization == organization)
        .map(|row| {
            format!(
                "{}:{:?}:{}",
                row.seat,
                row.line,
                if row.organization == organization {
                    "org"
                } else {
                    "inc"
                }
            )
        })
        .collect();
    write!(
        text,
        " | body held by {:?} org seats {} | gov candidacies [{}] nominees(home/org) [{}]",
        page.held_by.map(|id| if id == incumbents {
            "inc".to_owned()
        } else {
            id.to_string()
        }),
        page.body.seats_held_by(organization),
        candidacies.join(" "),
        nominees.join(" "),
    )
    .expect("a string takes text");
    text.push_str(&counts_text(page, organization, incumbents));
    text.push_str(&law_text(page));
    text
}

/// The primary's and the general's counts the page holds.
fn counts_text(page: &CountyGovernmentPage, organization: u64, incumbents: u64) -> String {
    let mut text = String::new();
    if let Some(primary) = &page.primary {
        let contests: Vec<String> = primary
            .contests
            .iter()
            .map(|row| contest(row, organization, incumbents))
            .collect();
        write!(
            text,
            " | PRIMARY {} counted {} news {}: {}",
            primary.election_year,
            primary.counted_period,
            primary.news_period,
            if contests.is_empty() {
                "no contested primary".to_owned()
            } else {
                contests.join(" ; ")
            }
        )
        .expect("a string takes text");
    }
    if let Some(general) = &page.general {
        let contests: Vec<String> = general
            .contests
            .iter()
            .map(|row| contest(row, organization, incumbents))
            .collect();
        write!(
            text,
            " | GENERAL {} counted {} seated {}: {} unopposed {:?}",
            general.election_year,
            general.counted_period,
            general.seated_period,
            if contests.is_empty() {
                "no seat counted".to_owned()
            } else {
                contests.join(" ; ")
            },
            general.unopposed.get().ok()
        )
        .expect("a string takes text");
    }
    text
}

/// The motion, the roll call, the motions that lapsed and the county's own law.
fn law_text(page: &CountyGovernmentPage) -> String {
    let mut text = String::new();
    if let Some(motion) = &page.motion {
        write!(
            text,
            " | MOTION moved {} {:?}",
            motion.moved_period, motion.bill.value
        )
        .expect("a string takes text");
    }
    if let Some(roll) = &page.roll_call {
        write!(
            text,
            " | ROLL CALL {} ayes {} nays {} passed {} vetoed {} overridden {:?}",
            roll.voted_period,
            roll.roll_call.ayes,
            roll.roll_call.nays,
            roll.roll_call.passed,
            roll.roll_call.vetoed,
            serde_json::to_value(&roll.roll_call)
                .ok()
                .and_then(|value| value.get("overridden").cloned())
        )
        .expect("a string takes text");
    }
    for lapsed in &page.lapsed {
        write!(
            text,
            " | LAPSED {} {:?}",
            lapsed.lapsed_period, lapsed.reason
        )
        .expect("a string takes text");
    }
    let county_law: Vec<String> = page
        .law
        .iter()
        .filter(|row| {
            matches!(
                row.row.enacting_act,
                babylon_practice_contract::EnactingAct::Event(_)
            )
        })
        .map(|row| {
            format!(
                "{:?} {:?} from {}",
                row.row.lever, row.status, row.row.effective.from
            )
        })
        .collect();
    if !county_law.is_empty() {
        write!(text, " | LAW [{}]", county_law.join(" ; ")).expect("a string takes text");
    }
    text
}

fn money(state: &MaterialCircuitState) -> i128 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the game keeps money");
    };
    economy
        .book
        .total_cash_and_reserves()
        .expect("the book totals")
        .micro_units()
}

/// The county's debt book: cash, receipts, owed, rate, skips, the claim it protects, and the
/// opening's bonds and service.
fn debt_line(live: &Live, public: PublicAccountId) -> String {
    let state = live.material().state();
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the game keeps money");
    };
    let cash = economy
        .book
        .cash(AccountId::Public(public))
        .map_or(0, Currency::micro_units);
    economy
        .financial
        .debt_books
        .iter()
        .find(|book| book.account == public)
        .map_or_else(
            || format!("cash {} no debt book", m(cash)),
            |book| {
                format!(
                    "cash {} receipts {} owed {} rate {} skips {} protects {:?} sold {} due {} paid {} force {}/{}",
                    m(cash),
                    m(book.receipts().micro_units()),
                    m(book.owed().map_or(0, Currency::micro_units)),
                    book.rate_bps,
                    book.skips_in_year(),
                    book.protects,
                    m(book.last.sold.micro_units()),
                    m(book.last.service_due.micro_units()),
                    m(book.last.service_paid.micro_units()),
                    m(book.force_paid.micro_units()),
                    m(book.force_asked.micro_units()),
                )
            },
        )
}

/// One period with `accepted`; the world's hash after it, and what the organizer's receipts read.
fn step(
    live: &mut Live,
    accepted: Option<&OrganizerCommitment>,
) -> Result<([u8; 32], String), String> {
    let identity = live.graph_session().session_identity().clone();
    let actions = babylon_practice_contract::organizer_action_batch(
        live.material().organizer_config().expect("the organizer"),
        live.material().organizer_state().expect("the organizer"),
        accepted,
        identity,
    )
    .map_err(|error| format!("at the organizer's actions: {error:?}"))?;
    let tick = live
        .prepare_advance_with_organizer(&actions, accepted)
        .map_err(|error| format!("at prepare_advance: {error:?}"))?;
    let hash = tick.identity().result_world_hash();
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .map_err(|error| format!("at the commit: {error:?}"))?;
    let outcomes: Vec<String> = live
        .material()
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .map_or_else(Vec::new, |entries| {
            entries
                .receipts
                .iter()
                .map(|receipt| format!("{}={:?}", short(&receipt.choice), receipt.outcome))
                .collect()
        });
    Ok((hash, outcomes.join(" ")))
}

/// The play's options, the campaign's terms and the workplaces it investigates.
fn opening_line(
    options: &Options,
    config: &OrganizerConfig,
    chosen: &[OrganizerStrikeTerms],
    opening: i128,
    live: &Live,
) -> String {
    let terms = config
        .election
        .as_ref()
        .expect("the game's organizer campaigns");
    format!(
        "ELECTION OPEN: road {:?} session {} declare-from {} cycle {} doors-from {} file-from {} floor {} relief {:?} bps of the unit price {} | home seat {} canvass {:x} cycle {:?} parties {:?} | county workplaces {} chosen [{}] | money {opening} world {}",
        options.plan,
        options.session,
        options.declare_from,
        options.cycle,
        options.doors_from,
        options.file_from,
        m(options.floor_micros),
        options.relief_bps,
        live.material()
            .county_review()
            .map_or(0, |county| county.config().unit_price_micros),
        terms.home_seat,
        terms.canvass_cell,
        the_cycle(terms, options),
        terms.parties,
        config.county_workplaces.len(),
        chosen
            .iter()
            .map(|w| {
                let label = config
                    .county_workplaces
                    .iter()
                    .find(|row| row.workplace == *w)
                    .map_or("", |row| row.label.as_str());
                format!("{} {label}", hex(&w.site_id[..4]))
            })
            .collect::<Vec<_>>()
            .join(", "),
        live.current_world_hash().map_or_else(|e| format!("{e:?}"), |h| hex(&h)),
    )
}

/// Common land where the organization works: the hours the members gave, the food those before grew, the tons they put
/// back of those lost, and the soil (ADR441).
fn land_line(live: &Live) -> String {
    let graph = live.graph_session().graph();
    let read = |node, field| graph.node_attribute(node, field).unwrap_or_default();
    let michigan = graph
        .nodes(farmland::LAND)
        .into_iter()
        .find(|node| (read(*node, farmland::CODE) - 26.0).abs() < 0.5);
    michigan.map_or_else(String::new, |node| {
        format!(
            "ELECTION LAND: hours {:.0} food {:.0} tons put back {:.0} of {:.0} soil {:.0}",
            read(node, farmland::COMMON_HOURS),
            read(node, farmland::COMMON_FOOD),
            read(node, farmland::TONS_KEPT),
            read(node, farmland::TONS_LOST),
            read(node, farmland::SOIL),
        )
    })
}

/// The game's country for `BABYLON_TICK_PERIODS` periods (56 unless set) on `BABYLON_ELECTION_SESSION`
/// (`adjusted/tick-third` unless set), the organizer growing and running on `BABYLON_ELECTION_ROAD`.
#[test]
#[ignore = "ADR364 step 9: the county election over a year of play, about a minute a period"]
fn the_county_election_over_the_periods() {
    let options = Options::from_env();
    let started = Instant::now();
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(CAMPAIGN),
    )
    .expect("the national campaign");
    let public = PublicAccountId::from_bytes(
        captured
            .city_pd_config()
            .expect("the game has City PD")
            .public_account_id,
    );
    let mut live = captured
        .create_foundation(
            ReplaySessionId::try_from(options.session.as_str()).expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("a typed replay session");
    let opening = money(live.material().state());
    let config = live
        .material()
        .organizer_config()
        .expect("the organizer")
        .clone();
    let chosen = chosen_workplaces(&config, &options.workplaces);
    let terms = config
        .election
        .as_ref()
        .expect("the game's organizer campaigns");
    say(&opening_line(&options, &config, &chosen, opening, &live));
    say(&format!("ELECTION OPENED in {:?}", started.elapsed()));
    let organization = config.controlled_actor_id;
    let incumbents = live.county_government().map_or(0, |terms| terms.incumbents);
    let mut memory = Memory::default();
    let mut faults = 0_u64;
    for period in 1..=options.periods {
        let at = Instant::now();
        let (accepted, refused) = choose(&live, &options, &chosen, &mut memory);
        if let Some((commitment, _)) = &accepted {
            if matches!(commitment.command.choice, OrganizerChoice::MoveBill { .. }) {
                memory.moved = true;
            }
        }
        let order = accepted.as_ref().map_or_else(
            || "none".to_owned(),
            |(commitment, why)| format!("{} ({why})", short(&commitment.command.choice)),
        );
        let (hash, outcomes) = match step(&mut live, accepted.as_ref().map(|(c, _)| c)) {
            Ok(stepped) => stepped,
            Err(error) => {
                say(&format!("ELECTION REFUSED period {period} {error}"));
                std::process::exit(1);
            }
        };
        let exact = money(live.material().state()) == opening;
        faults += u64::from(!exact);
        let page = page(&live);
        say(&format!(
            "ELECTION {period}: order {order} | outcome [{outcomes}] | {}{} | DEBT {} | money exact {} | world {} | {:.0} s",
            organization_line(&live),
            government_line(page.as_ref(), organization, incumbents, terms.home_seat),
            debt_line(&live, public),
            if exact { "yes" } else { "NO" },
            hex(&hash),
            at.elapsed().as_secs_f64()
        ));
        say(&land_line(&live));
        say(&region_politics::rent_line(&live));
        for line in region_politics::lines(&live) {
            say(&line);
        }
        if !refused.is_empty() {
            say(&format!(
                "ELECTION {period} REFUSED BEFORE: {}",
                refused.join(" | ")
            ));
        }
    }
    assert_eq!(faults, 0, "money is the opening's at every close");
    check_election_close(&live);
}

/// Read back the register and check the size of its material disclosure.
/// The full runtime adds the government, payment receipts and other projections.
fn check_election_close(live: &Live) {
    let reopened = MaterialWorldRegister::decode_external_with_resolver(
        live.catalog(),
        live.material().canonical_bytes().to_vec(),
        live.graph_session().stable_resolver(),
    )
    .expect("read back the election close");
    assert!(
        &reopened == live.material(),
        "the register changed on readback at turn {}",
        live.material().completed_tick()
    );
    let snapshot =
        aid::material_disclosure(live.catalog(), &reopened, live.duration(), live.continued())
            .expect("the election close has a material disclosure");
    let response = serde_json::to_vec(&RuntimeSessionResponse::OrganizerStatus {
        request_id: 1,
        scope: RuntimeSessionScope {
            epoch: 1,
            campaign_id: Some(CAMPAIGN.to_string()),
        },
        snapshot: Box::new(snapshot),
    })
    .expect("serialize the material disclosure");
    let names = reopened
        .city_pd()
        .and_then(|pd| pd.detention.as_ref())
        .map_or(0, |record| record.records.len());
    say(&format!(
        "ELECTION REOPENED: {names} public record names, {} register bytes, {} of {RUNTIME_SESSION_MAX_LINE_BYTES} status bytes for the material disclosure alone",
        reopened.canonical_bytes().len(), response.len()
    ));
    assert!(response.len() < RUNTIME_SESSION_MAX_LINE_BYTES);
}
