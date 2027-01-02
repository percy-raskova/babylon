//! A player who runs for the Wayne County Commission with what the screens offer, and nothing else (ADR364).
//!
//! The Campaign screen offers one bill a programme: the order when short, or county relief at twice what a unit pays
//! (`babylon-client`, `campaign::programmes`). `national_elections_play` and the game recorded at `e7deddb41` also
//! pledged a $36 county pay floor, which no screen can declare, so neither shows that a player can win.
//!
//! The player grows the organization at three workplaces, declares county relief, files in the smaller party's
//! primary for its home district, sends the members to doors before the count, and moves the bill it pledged once it
//! holds the seat. `BABYLON_PLAYTHROUGH_RACE=declare,file,doors` changes the turns of the three acts, and
//! `BABYLON_PLAYTHROUGH_SEATS` the seats it files for, by how many or by their numbers, a turn each: a relief bill needs ten, and only the
//! reach at work counts in the other fourteen districts. `BABYLON_PLAYTHROUGH_PLACES` names the workplaces by the start
//! of their site: the three largest hold few households that relief pays, so whom it organizes decides those races.

use babylon_practice_contract::{
    CountyDebtOrder, OrganizerAllocation, OrganizerBill, OrganizerChoice, OrganizerMemberHours,
    OrganizerPreview, OrganizerProgramme, OrganizerReliefUnit, OrganizerStrikeTerms, PartyLine,
    Road,
};
use serde_json::{json, Value};

use super::wayne_playthrough_tests::{self as playthrough, Offer, INVESTIGATE};
use super::DurableMaterialRuntime;
use crate::national_economy::government::{
    self, ContestPage, CountyGovernmentPage, GovernmentReader, Known,
};
use crate::organizer_runtime::OrganizerSnapshot;

/// The policy's name in `BABYLON_PLAYTHROUGH_POLICY`.
pub(super) const POLICY: &str = "county-race";

/// The client's `campaign::RELIEF_PLEDGE_TIMES`.
const RELIEF_PLEDGE_TIMES: i128 = 2;
/// The age at which a demand is renewed, before it lapses at 13.
const RENEW_AT: u64 = 10;
/// The readiness at the workplace worth spending on a contact, and at the neighbourhood on a canvass.
const CONTACT_READINESS: u32 = 8;
const CANVASS_READINESS: u32 = 4;

type Preview = (
    String,
    OrganizerChoice,
    OrganizerAllocation,
    Result<OrganizerPreview, String>,
);
type Pick = (OrganizerChoice, OrganizerAllocation, &'static str);

/// The turns the player declares, files and sends the members to doors.
struct Turns {
    declare: u64,
    file: u64,
    doors: u64,
}

impl Turns {
    fn read() -> Self {
        let text =
            playthrough::env("BABYLON_PLAYTHROUGH_RACE").unwrap_or_else(|| "28,42,43".to_owned());
        let turns: Vec<u64> = text
            .split(',')
            .map(|turn| turn.trim().parse().expect("declare,file,doors"))
            .collect();
        let [declare, file, doors] = turns[..] else {
            panic!("BABYLON_PLAYTHROUGH_RACE=declare,file,doors")
        };
        Self {
            declare,
            file,
            doors,
        }
    }
}

/// The programmes the Campaign screen offers to declare, in its order.
fn programmes(snapshot: &OrganizerSnapshot) -> Vec<OrganizerProgramme> {
    let none = OrganizerProgramme {
        county_pay_floor: None,
        order_when_short: None,
        private_pay_floor: None,
        county_relief: None,
        street_policing: None,
    };
    let orders =
        [CountyDebtOrder::Creditors, CountyDebtOrder::Force].map(|order| OrganizerProgramme {
            order_when_short: Some(order),
            ..none
        });
    let relief = snapshot
        .county_review
        .as_ref()
        .map(|county| OrganizerProgramme {
            county_relief: Some(OrganizerReliefUnit {
                unit_micros: county.unit_price_micros * RELIEF_PLEDGE_TIMES,
            }),
            ..none
        });
    orders.into_iter().chain(relief).collect()
}

fn programme_label(programme: OrganizerProgramme) -> &'static str {
    match programme.bills().first() {
        Some(OrganizerBill::CountyRelief(_)) => "campaign:relief",
        Some(OrganizerBill::OrderWhenShort(CountyDebtOrder::Creditors)) => "campaign:creditors",
        Some(OrganizerBill::OrderWhenShort(CountyDebtOrder::Force)) => "campaign:force",
        _ => "campaign:other",
    }
}

const fn road_label(road: Road) -> &'static str {
    match road {
        Road::Primary(PartyLine::LargerParty) => "larger",
        Road::Primary(PartyLine::SmallerParty) => "smaller",
        Road::WithoutAffiliation => "petition",
    }
}

/// The acts of the Campaign and Government screens. The names a filing can take and the seats are those the
/// Campaign screen lists; it names the first member the meeting shows.
pub(super) fn offers(snapshot: &OrganizerSnapshot) -> Vec<Offer> {
    let Some(page) = &snapshot.government else {
        return Vec::new();
    };
    let view = &snapshot.view;
    let offer = |label: String, choice| Offer {
        label,
        choice,
        allocation: OrganizerAllocation::None,
    };
    let mut out: Vec<Offer> = programmes(snapshot)
        .into_iter()
        .map(|programme| {
            offer(
                programme_label(programme).to_owned(),
                OrganizerChoice::DeclareCampaign { programme },
            )
        })
        .collect();
    let member = view
        .meeting
        .as_ref()
        .and_then(|meeting| meeting.slices.iter().map(|slice| slice.member).min());
    if let Some(member) = member {
        for seat in &page.body.seats {
            for road in [
                Road::Primary(PartyLine::LargerParty),
                Road::Primary(PartyLine::SmallerParty),
                Road::WithoutAffiliation,
            ] {
                out.push(offer(
                    format!("file:{}:{}", seat.number, road_label(road)),
                    OrganizerChoice::FileCandidacy {
                        seat: seat.number,
                        member,
                        road,
                    },
                ));
            }
        }
    }
    if let Some(notice) = view.agitation {
        out.push(offer(
            "canvass".to_owned(),
            OrganizerChoice::Canvass {
                site: notice.neighbourhood_cell,
            },
        ));
    }
    for (label, to) in [
        ("members-to-doors", OrganizerMemberHours::Doors),
        ("members-to-work", OrganizerMemberHours::Workplaces),
    ] {
        out.push(offer(label.to_owned(), OrganizerChoice::SendMembers { to }));
    }
    let bills = page
        .campaign
        .as_ref()
        .and_then(|book| book.campaign.as_ref())
        .map_or_else(Vec::new, |campaign| campaign.programme.bills());
    for bill in bills {
        out.push(offer(
            format!("move-bill:{:?}", bill.lever()),
            OrganizerChoice::MoveBill { bill },
        ));
    }
    out
}

/// The seats the player files for: its home district, which the Campaign screen names, then the others in order that
/// the larger party's incumbents hold, as the screen says of each.
fn wanted_seats(page: &CountyGovernmentPage) -> Vec<u16> {
    let wanted = playthrough::env("BABYLON_PLAYTHROUGH_SEATS").unwrap_or_else(|| "1".to_owned());
    if wanted.contains(',') {
        return wanted
            .split(',')
            .map(|seat| seat.parse().expect("a seat's number"))
            .collect();
    }
    // The party whose primary we enter holds one seat, and its incumbent stands there against us.
    let others = page
        .body
        .seats
        .iter()
        .filter(|seat| seat.line != Some(PartyLine::SmallerParty))
        .map(|seat| seat.number)
        .filter(|seat| Some(*seat) != page.home_seat);
    page.home_seat
        .into_iter()
        .chain(others)
        .take(wanted.parse().expect("a number of seats"))
        .collect()
}

/// This turn's act: the campaign's dates first, then a demand about to lapse, then doors, then the growth that
/// `national_elections_play` measured.
pub(super) fn choose(line: [&str; 3], snapshot: &OrganizerSnapshot, previews: &[Preview]) -> Pick {
    let turns = Turns::read();
    let view = &snapshot.view;
    let resolves = view.period + 1;
    if let Some(places) = named_workplaces(snapshot) {
        return begin_early(line, &places, &turns, snapshot, previews);
    }
    let act = |label: &str, why: &'static str| {
        playthrough::open(previews, label).map(|(choice, allocation)| (choice, allocation, why))
    };
    if let Some(pick) = act("hearing-joint-minutes", "answer the county hearing once") {
        return pick;
    }
    let held: Vec<String> = view.doctrine.as_ref().map_or_else(Vec::new, |notice| {
        notice.held.iter().map(|row| row.node.to_string()).collect()
    });
    for node in line {
        if !held.iter().any(|slug| slug == node) {
            if let Some(pick) = act(&format!("declare:{node}"), "declare the line's next node") {
                return pick;
            }
        }
    }
    let known = |workplace: &OrganizerStrikeTerms| {
        view.investigated_workplaces
            .iter()
            .any(|row| row.workplace == *workplace)
    };
    let age = |workplace: &OrganizerStrikeTerms| {
        view.organizing_demands
            .iter()
            .find(|row| row.workplace == *workplace)
            .map(|row| resolves.saturating_sub(row.period))
    };
    let organize = |workplace: &OrganizerStrikeTerms, why| {
        act(
            &format!("organize-at@{}", playthrough::short(&workplace.site_id)),
            why,
        )
    };
    let chosen = workplaces(snapshot);
    let renewal = || {
        chosen
            .iter()
            .filter(|place| age(place).is_some_and(|age| age >= RENEW_AT))
            .find_map(|place| organize(place, "renew the demand"))
    };
    let act_of_the_race = || campaign(&turns, snapshot, previews, resolves);
    // Filing for many seats takes longer than a demand lasts, so there the demands are renewed first.
    let many = snapshot
        .government
        .as_ref()
        .is_some_and(|page| wanted_seats(page).len() > 1);
    // With no turn to spare before filing closes, the filings come first.
    let dated = if many && !filings_fill_the_time(snapshot, resolves) {
        renewal().or_else(act_of_the_race)
    } else {
        act_of_the_race().or_else(renewal)
    };
    if let Some(pick) = dated {
        return pick;
    }
    if let Some(pick) = doors(&turns, snapshot, previews, resolves) {
        return pick;
    }
    if let Some(pick) = chosen
        .iter()
        .filter(|place| !known(place))
        .find_map(|place| {
            act(
                &format!("investigate@{}", playthrough::short(&place.site_id)),
                "investigate a workplace",
            )
        })
    {
        return pick;
    }
    if let Some(pick) = chosen
        .iter()
        .filter(|place| known(place) && age(place).is_none())
        .find_map(|place| organize(place, "declare a demand"))
    {
        return pick;
    }
    let ready = view
        .agitation
        .map_or(0, |notice| notice.workplace_readiness);
    if ready >= CONTACT_READINESS {
        if let Some(pick) = chosen
            .iter()
            .filter(|place| age(place).is_some())
            .max_by_key(|place| age(place))
            .and_then(|place| organize(place, "organize where a demand stands"))
        {
            return pick;
        }
    }
    act("agitate-workplace", "agitate at the workplace").unwrap_or((
        OrganizerChoice::Hold,
        OrganizerAllocation::None,
        "nothing else open: hold",
    ))
}

/// The workplaces the player organizes at: those it knows, then the largest crews on the county's list.
fn workplaces(snapshot: &OrganizerSnapshot) -> Vec<OrganizerStrikeTerms> {
    let view = &snapshot.view;
    let mut chosen: Vec<OrganizerStrikeTerms> = view
        .investigated_workplaces
        .iter()
        .map(|row| row.workplace)
        .collect();
    let mut rest: Vec<_> = view.county_forecast.iter().collect();
    rest.sort_by_key(|row| std::cmp::Reverse(row.hours));
    for row in rest {
        if chosen.len() < INVESTIGATE && !chosen.contains(&row.workplace) {
            chosen.push(row.workplace);
        }
    }
    chosen.truncate(INVESTIGATE);
    chosen
}

/// The workplaces `BABYLON_PLAYTHROUGH_PLACES` names, in its order.
fn named_workplaces(snapshot: &OrganizerSnapshot) -> Option<Vec<OrganizerStrikeTerms>> {
    let places = playthrough::env("BABYLON_PLAYTHROUGH_PLACES")?;
    let listed = &snapshot.view.county_workplaces;
    Some(
        places
            .split(',')
            .map(|place| {
                listed
                    .iter()
                    .map(|row| row.workplace)
                    .find(|row| playthrough::short(&row.site_id) == place)
                    .expect("a workplace of the county's list")
            })
            .collect(),
    )
}

/// The readiness that two turns of agitation leave: a demand brings in one household for each unit.
const START_READINESS: u32 = 7;
/// The last age at which a renewal still finds the demand standing.
const LAPSES_AFTER: u64 = 12;

/// A player who begins early at the workplaces it named. Members bring in members by a steady share a turn, and a
/// demand declared with no readiness brings in nobody, and none stands where it hasn't looked into the workplace. So
/// it investigates, agitates, declares a demand with what that gives, and goes on to the next workplace. Once
/// the campaign may be declared its acts come first, because each filing takes a turn; a demand about to lapse comes
/// before them, because its members would leave with it.
fn begin_early(
    line: [&str; 3],
    places: &[OrganizerStrikeTerms],
    turns: &Turns,
    snapshot: &OrganizerSnapshot,
    previews: &[Preview],
) -> Pick {
    let view = &snapshot.view;
    let resolves = view.period + 1;
    let act = |label: &str, why: &'static str| {
        playthrough::open(previews, label).map(|(choice, allocation)| (choice, allocation, why))
    };
    let age = |place: &OrganizerStrikeTerms| {
        view.organizing_demands
            .iter()
            .find(|row| row.workplace == *place)
            .map(|row| resolves.saturating_sub(row.period))
    };
    let organize = |place: &OrganizerStrikeTerms, why| {
        act(
            &format!("organize-at@{}", playthrough::short(&place.site_id)),
            why,
        )
    };
    let renewal = |at: u64| {
        places
            .iter()
            .filter(|place| age(place).is_some_and(|age| age >= at))
            .max_by_key(|place| age(place))
            .and_then(|place| organize(place, "renew the demand"))
    };
    let ready = view
        .agitation
        .map_or(0, |notice| notice.workplace_readiness);
    let start = || {
        let place = places.iter().find(|place| age(place).is_none())?;
        if !view
            .investigated_workplaces
            .iter()
            .any(|row| row.workplace == *place)
        {
            act(
                &format!("investigate@{}", playthrough::short(&place.site_id)),
                "investigate the next workplace",
            )
        } else if ready >= START_READINESS {
            organize(place, "declare a demand with the readiness we built")
        } else {
            act("agitate-workplace", "agitate for the next workplace")
        }
    };
    let race = || campaign(turns, snapshot, previews, resolves);
    line.iter()
        .find_map(|node| act(&format!("declare:{node}"), "declare the line's next node"))
        .or_else(|| renewal(LAPSES_AFTER))
        .or_else(race)
        .or_else(start)
        .or_else(|| renewal(RENEW_AT))
        .or_else(|| act("agitate-workplace", "agitate at the workplace"))
        .unwrap_or((
            OrganizerChoice::Hold,
            OrganizerAllocation::None,
            "nothing else open: hold",
        ))
}

/// Whether the seats still to file for need every turn through the one filing closes in, a seat a turn.
fn filings_fill_the_time(snapshot: &OrganizerSnapshot, resolves: u64) -> bool {
    let Some(page) = snapshot.government.as_ref() else {
        return false;
    };
    let (Some(cycle), Some(campaign)) = (
        page.cycle.as_ref(),
        page.campaign
            .as_ref()
            .and_then(|book| book.campaign.as_ref()),
    ) else {
        return false;
    };
    let left = wanted_seats(page)
        .into_iter()
        .filter(|seat| campaign.candidacies.iter().all(|row| row.seat != *seat))
        .count();
    let turns = (resolves..=cycle.filing_closes).count();
    (1..=left).contains(&turns)
}

fn campaign(
    turns: &Turns,
    snapshot: &OrganizerSnapshot,
    previews: &[Preview],
    resolves: u64,
) -> Option<Pick> {
    let act = |label: &str, why: &'static str| {
        playthrough::open(previews, label).map(|(choice, allocation)| (choice, allocation, why))
    };
    let page = snapshot.government.as_ref()?;
    let book = page.campaign.as_ref()?;
    // The bill it pledged, once: a roll call or a waiting motion says that it was moved.
    if !book.seats.is_empty() && page.motion.is_none() && page.roll_call.is_none() {
        if let Some(pick) = act("move-bill:CountyRelief", "move the relief we pledged") {
            return Some(pick);
        }
    }
    let Some(campaign) = &book.campaign else {
        return (resolves >= turns.declare)
            .then(|| act("campaign:relief", "declare county relief"))
            .flatten();
    };
    if resolves < turns.file {
        return None;
    }
    wanted_seats(page)
        .into_iter()
        .filter(|seat| campaign.candidacies.iter().all(|row| row.seat != *seat))
        .find_map(|seat| {
            act(
                &format!("file:{seat}:smaller"),
                "file for a seat in the smaller party's primary",
            )
        })
}

fn doors(
    turns: &Turns,
    snapshot: &OrganizerSnapshot,
    previews: &[Preview],
    resolves: u64,
) -> Option<Pick> {
    let act = |label: &str, why: &'static str| {
        playthrough::open(previews, label).map(|(choice, allocation)| (choice, allocation, why))
    };
    let page = snapshot.government.as_ref()?;
    let campaign = page.campaign.as_ref()?.campaign.as_ref()?;
    let count = page
        .cycle
        .as_ref()
        .filter(|cycle| cycle.election_year == campaign.election_year)?
        .count;
    if resolves < turns.doors || resolves > count {
        return None;
    }
    if campaign.members_to != OrganizerMemberHours::Doors {
        if let Some(pick) = act("members-to-doors", "send the members to doors") {
            return Some(pick);
        }
    }
    let ready = snapshot
        .view
        .agitation
        .map_or(0, |notice| notice.neighbourhood_readiness);
    if ready >= CANVASS_READINESS || resolves == count {
        if let Some(pick) = act("canvass", "canvass the neighborhood") {
            return Some(pick);
        }
    }
    act(
        "agitate-neighbourhood",
        "agitate the neighborhood before a canvass",
    )
}

fn contest(contest: &ContestPage) -> Value {
    let mut sums = [0_u64; 5];
    for row in &contest.rows {
        let Known::Held(row) = row else { continue };
        for (sum, value) in sums.iter_mut().zip([
            row.households,
            row.reached,
            row.kept,
            row.switched,
            row.without_hours,
        ]) {
            *sum += value;
        }
    }
    json!({
        "seat": contest.seat,
        "primary": contest.primary,
        "holder": contest.holder,
        "standing": contest.standing,
        "totals": contest.totals,
        "households": sums[0],
        "reached": sums[1],
        "kept": sums[2],
        "switched": sums[3],
        "without_hours": sums[4],
    })
}

/// The race at the close, as god mode reads it: the campaign's reach, the counts, the seats, the roll call and what
/// the player's own page says of them.
pub(super) fn record(runtime: &DurableMaterialRuntime) -> Value {
    let session = runtime.session();
    let register = session.material();
    let Some(terms) = runtime.session().county_government() else {
        return Value::Null;
    };
    let page: CountyGovernmentPage =
        match government::read_page(session.catalog(), register, terms, &GovernmentReader::Full) {
            Ok(Some(page)) => page,
            Ok(None) => return Value::Null,
            Err(error) => return json!({"error": error.to_string()}),
        };
    let book = page.campaign.as_ref();
    let campaign = book.and_then(|book| book.campaign.as_ref());
    json!({
        "seats": book.map(|book| &book.seats),
        "programme": campaign.map(|campaign| campaign.programme),
        "candidacies": campaign.map(|campaign| &campaign.candidacies),
        "members_to": campaign.map(|campaign| campaign.members_to),
        "doors": campaign.map(|campaign| campaign.doors),
        "at_work": campaign.map(|campaign| campaign.workplaces.iter().map(|row| row.households).sum::<u64>()),
        "primary": page.primary.as_ref().map(|primary| primary.contests.iter().map(contest).collect::<Vec<_>>()),
        "general": page.general.as_ref().map(|general| general.contests.iter().map(contest).collect::<Vec<_>>()),
        "motion": page.motion,
        "roll_call": page.roll_call,
        "lapsed": page.lapsed,
        "votes_to_pass": page.votes_to_pass,
        "votes_to_override": page.votes_to_override,
    })
}
