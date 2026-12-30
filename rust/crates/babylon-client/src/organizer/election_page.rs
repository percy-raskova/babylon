//! How the county voted, on a page of its own (ADR364, ADR410 L11): the head of the Election reading.
//!
//! It opens by itself when a count is news (`ending`). It says whether we won, what we hold then and what that lets us
//! do, how many voted for whom, what the race took and what comes next. Every figure is the government page's own: the
//! seats, the counts once they are news, and our campaign's book. What a count held row by row stands under it
//! (`election_notice`).

use super::ending::{Picture, SeatMark, Shown};
use super::government_words::{self as words, Names};
use super::rule_boxes::Rules;
use super::sheets::{Ink, Sheet};
use super::ui::OrganizerAction;
use super::{election_notice, strike_sites, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use babylon_interface::theme::{CardStock, Glyph};
use babylon_persistence::national_economy::government::{
    ContestPage, CountyGovernmentPage, GeneralPage, Known, PrimaryPage,
};
use babylon_practice_contract::{OrganizerCampaign, Road, MICHIGAN_COUNTY_FILING_FEE_MICROS};

/// The decision question the page answers (UI-10).
pub(super) const QUESTION: &str = election_notice::QUESTION;

pub(super) const RULES: &Rules = &[
    (
        "How a household votes",
        &[
            "Each household weighs what it would have under each side it has heard from. It votes for the one that leaves it best off, when that is worth the trip and it has the hour.",
            "One that the county pays has heard from the incumbents already.",
            "One that nobody reached, and that the county doesn't pay, stays home.",
        ],
    ),
    (
        "What a seat does",
        &[
            "Each seat of ours votes aye on our own bill, and any one of them can move it.",
            "The incumbents vote for a bill only when it pays owners.",
        ],
    ),
    (
        "Whom to reach",
        &["Our members reach the people they work with, in every district. Doors count in our home district alone."],
    ),
];

/// One race of ours: its seat and the votes for each side, or no votes where nobody ran against us.
#[derive(Clone, Copy, Debug)]
struct Race {
    seat: u16,
    votes: Option<(u64, u64)>,
    won: bool,
}

/// Our race in a contest whose totals are news: none where we did not stand.
fn race(contest: &ContestPage, ours: u64) -> Option<Race> {
    let Known::Held(totals) = &contest.totals else {
        return None;
    };
    let most = |mine: bool| {
        let sides = totals.slates.iter();
        sides
            .filter(|slate| (slate.organization == ours) == mine)
            .map(|slate| slate.votes)
            .max()
    };
    Some(Race {
        seat: contest.seat,
        votes: Some((most(true)?, most(false).unwrap_or(0))),
        won: totals.winner == ours,
    })
}

/// Our races in the general election, those nobody contested among them, in order of seat.
fn races(general: &GeneralPage, ours: u64) -> Vec<Race> {
    let mut races: Vec<_> = general
        .contests
        .iter()
        .filter_map(|contest| race(contest, ours))
        .collect();
    if let Known::Held(taken) = &general.unopposed {
        races.extend(
            taken
                .iter()
                .filter(|seat| seat.organization == ours)
                .map(|seat| Race {
                    seat: seat.seat,
                    votes: None,
                    won: true,
                }),
        );
    }
    races.sort_by_key(|race| race.seat);
    races
}

fn seats(count: usize) -> String {
    words::counted(count as u64, "seat", "seats")
}

fn votes(count: u64) -> String {
    human_numbers::grouped(count.into())
}

/// Who holds each seat once the count's winners sit, with the votes where we ran for it.
fn after(page: &CountyGovernmentPage, general: &GeneralPage, ours: u64) -> Vec<SeatMark> {
    let races = races(general, ours);
    page.body
        .seats
        .iter()
        .map(|seat| {
            let race = races.iter().find(|race| race.seat == seat.number);
            SeatMark {
                number: seat.number,
                ours: race.map_or(seat.organization == ours, |race| race.won),
                did: match race.map(|race| race.votes) {
                    Some(Some((us, them))) => format!("{}\nto {}", votes(us), votes(them)),
                    Some(None) | None => "no race".into(),
                },
            }
        })
        .collect()
}

/// How we did, in one sentence.
fn result(races: &[Race]) -> String {
    let won = races.iter().filter(|race| race.won).count();
    let every = if races.len() == 2 {
        "both seats".to_owned()
    } else {
        format!("all {}", seats(races.len()))
    };
    match (races, won) {
        ([], _) => "The county voted, and we weren't on the ballot.".into(),
        ([only], 0) => format!("We lost the race for seat {}.", only.seat),
        ([only], _) => format!("We won seat {} on the county commission.", only.seat),
        (_, 0) => format!("We lost {every} we ran for."),
        (_, won) if won == races.len() => format!("We won {every} we ran for."),
        (_, won) => format!("We won {won} of the {} we ran for.", seats(races.len())),
    }
}

/// What `held` seats let us do.
fn reach_of(page: &CountyGovernmentPage, held: usize) -> String {
    let (pass, veto) = (
        usize::from(page.votes_to_pass),
        usize::from(page.votes_to_override),
    );
    if held >= veto {
        format!("A bill needs {pass} votes, and {veto} to beat the Executive's veto. We have enough for both.")
    } else if held >= pass {
        format!("That's enough to pass a bill, which takes {pass}. Beating the Executive's veto takes {veto}.")
    } else {
        format!(
            "A bill needs {pass} votes to pass, so we need {} more.",
            pass - held
        )
    }
}

/// The seats we hold from the count on, and what they let us do.
fn standing(page: &CountyGovernmentPage, general: &GeneralPage, held: usize) -> String {
    let all = page.body.seats.len();
    let from = general.seated_period;
    if held == 0 {
        return format!("The incumbents hold all {all} seats from period {from}.");
    }
    format!(
        "From period {from} we hold {held} of the {all} seats. {}",
        reach_of(page, held)
    )
}

/// What the count changed.
fn changed(page: &CountyGovernmentPage, general: &GeneralPage, ours: u64) -> Sheet {
    let before = page
        .body
        .seats
        .iter()
        .filter(|seat| seat.organization == ours)
        .count();
    let held = after(page, general, ours)
        .iter()
        .filter(|seat| seat.ours)
        .count();
    if held == 0 {
        return Sheet {
            lines: vec![(
                Glyph::TurnBack,
                "The incumbents keep the county, and our bill can't be moved.".into(),
            )],
            ..Sheet::named(CardStock::Handbill, "No seat for us")
        };
    }
    let mut lines = vec![(
        Glyph::Clock,
        format!("Our people sit from period {}.", general.seated_period),
    )];
    if before == 0 {
        lines.push((
            Glyph::Book,
            "A seat opens the county's books to us: who asked for money, who got it and who was cut."
                .into(),
        ));
    }
    Sheet {
        ink: Ink::Red,
        lines,
        ..Sheet::named(CardStock::Handbill, format!("{} for us", seats(held)))
    }
}

/// How many voted for whom, where the race was closest, and who stayed home as far as we know.
fn counted(general: &GeneralPage, races: &[Race]) -> Sheet {
    let run: Vec<_> = races
        .iter()
        .filter_map(|race| race.votes.map(|votes| (race.seat, votes)))
        .collect();
    let mut lines = Vec::new();
    let sum = |side: fn((u64, u64)) -> u64| {
        run.iter()
            .try_fold(0_u64, |sum, (_, votes)| sum.checked_add(side(*votes)))
    };
    if let (Some(us), Some(them), false) = (sum(|v| v.0), sum(|v| v.1), run.is_empty()) {
        lines.push((
            Glyph::BallotBox,
            format!(
                "{} households voted for us, and {} against.",
                votes(us),
                votes(them)
            ),
        ));
    }
    if run.len() > 1 {
        if let Some((seat, (us, them))) =
            run.iter().min_by_key(|(_, (us, them))| us.abs_diff(*them))
        {
            lines.push((
                Glyph::Lens,
                format!(
                    "Seat {seat} was the closest: {} to {}.",
                    votes(*us),
                    votes(*them)
                ),
            ));
        }
    }
    let alone = races.len() - run.len();
    if alone > 0 {
        lines.push((
            Glyph::Flag,
            format!("Nobody ran against us for {}.", seats(alone)),
        ));
    }
    if let Some((homes, stayed)) = stayed_home(general, races) {
        lines.push((
            Glyph::House,
            format!(
                "Of the {} households there that we know about, {} stayed home.",
                votes(homes),
                votes(stayed)
            ),
        ));
    }
    Sheet {
        lines,
        ..Sheet::named(CardStock::Clipping, "The count")
    }
}

/// The households we know about in the districts we ran in, and those of them that stayed home.
fn stayed_home(general: &GeneralPage, races: &[Race]) -> Option<(u64, u64)> {
    let rows = general
        .contests
        .iter()
        .filter(|contest| races.iter().any(|race| race.seat == contest.seat))
        .flat_map(|contest| &contest.rows)
        .filter_map(|row| row.get().ok());
    let mut sum = (0_u64, 0_u64);
    for row in rows {
        let voted = row.kept.checked_add(row.switched)?;
        sum.0 = sum.0.checked_add(row.households)?;
        sum.1 = sum.1.checked_add(row.households.checked_sub(voted)?)?;
    }
    (sum.0 > 0).then_some(sum)
}

/// Our campaign of the election held in `year`.
fn campaign_of(page: &CountyGovernmentPage, year: u16) -> Option<&OrganizerCampaign> {
    page.campaign
        .as_ref()?
        .campaign
        .as_ref()
        .filter(|campaign| campaign.election_year == year)
}

/// What the race took: whom we reached (at work a household that said no counts again when it is asked again, and a
/// workplace of the county stands for every employer of its kind), how often we filed and what we pledged.
pub(super) fn took(campaign: &OrganizerCampaign) -> Vec<(Glyph, String)> {
    let mut lines = Vec::new();
    let at_work = campaign
        .workplaces
        .iter()
        .fold(0_u64, |sum, row| sum.saturating_add(row.households));
    if at_work > 0 {
        lines.push((
            Glyph::Factory,
            format!(
                "Our members took our programme to coworkers {}, at {} across the county.",
                words::counted(at_work, "time", "times"),
                words::counted(
                    campaign.workplaces.len() as u64,
                    "kind of workplace",
                    "kinds of workplace"
                )
            ),
        ));
    }
    if campaign.doors > 0 {
        lines.push((
            Glyph::Door,
            format!(
                "We reached {} households at their doors.",
                votes(campaign.doors)
            ),
        ));
    }
    let filed = campaign.candidacies.iter().map(|row| row.filed_period);
    if let (Some(first), Some(last)) = (filed.clone().min(), filed.max()) {
        let race = words::counted(campaign.candidacies.len() as u64, "race", "races");
        let when = if first == last {
            format!("in period {first}")
        } else {
            format!("from period {first} to period {last}")
        };
        // A petition without a party has no fee.
        let fees = campaign
            .candidacies
            .iter()
            .all(|row| matches!(row.road, Road::Primary(_)));
        let fee = human_numbers::currency_to_dollar(MICHIGAN_COUNTY_FILING_FEE_MICROS);
        lines.push((
            Glyph::CaseFile,
            match (fees, campaign.candidacies.len()) {
                (false, _) => format!("We filed for {race}, {when}."),
                (true, 1) => format!("We filed for {race}, {when}, and it cost {fee}."),
                (true, _) => format!("We filed for {race}, {when}, and each cost {fee}."),
            },
        ));
    }
    lines
}

/// What the race took, with what we pledged.
fn effort(page: &CountyGovernmentPage, year: u16) -> Sheet {
    let mut lines = Vec::new();
    if let Some(campaign) = campaign_of(page, year) {
        lines = took(campaign);
        lines.extend(campaign.programme.bills().into_iter().map(|bill| {
            (
                Glyph::Speech,
                format!("We pledged {}.", words::bill_words(bill)),
            )
        }));
    }
    Sheet {
        lines,
        ..Sheet::named(CardStock::Bill, "What it took")
    }
}

fn go(label: &str, reading: OrganizerInspector) -> (String, OrganizerAction) {
    (label.into(), OrganizerAction::Inspect(reading))
}

/// Where the count leaves us.
fn next(page: &CountyGovernmentPage, general: &GeneralPage, ours: u64) -> Sheet {
    let held = after(page, general, ours)
        .iter()
        .filter(|seat| seat.ours)
        .count();
    let (lines, acts) = if held == 0 {
        (
            vec![
                (
                    Glyph::People,
                    "Whom we reach decides a race, more than how many. The incumbents' votes come from households the county pays."
                        .into(),
                ),
                (
                    Glyph::Barricade,
                    "Strikes don't wait for an election.".into(),
                ),
            ],
            vec![
                go("See where to organize", OrganizerInspector::OrganizeSites),
                go("See our campaign", OrganizerInspector::Campaign),
            ],
        )
    } else {
        let from = general.seated_period;
        (
            vec![
                (
                    Glyph::Scroll,
                    format!(
                        "Move our bill in period {} at the earliest. The commission votes on it a period later.",
                        from.saturating_add(1)
                    ),
                ),
                (Glyph::BallotBox, "Each vote goes on record, seat by seat.".into()),
            ],
            vec![go("See the government", OrganizerInspector::Government)],
        )
    };
    Sheet {
        lines,
        acts,
        ..Sheet::named(CardStock::Index, "What comes next")
    }
}

fn general_page(page: &CountyGovernmentPage, general: &GeneralPage, ours: u64) -> Shown {
    let races = races(general, ours);
    let seats = after(page, general, ours);
    let held = seats.iter().filter(|seat| seat.ours).count();
    Shown {
        question: QUESTION,
        lead: result(&races),
        picture: if races.iter().any(|race| race.won) {
            Picture::SeatsWon
        } else {
            Picture::SeatsLost
        },
        under: Some(standing(page, general, held)),
        seats,
        cards: vec![
            changed(page, general, ours),
            counted(general, &races),
            effort(page, general.election_year),
            next(page, general, ours),
        ],
    }
}

/// The seats for which we stand in the general election: those a party named us for, and those we filed for without one.
fn on_the_ballot(page: &CountyGovernmentPage, primary: &PrimaryPage, ours: u64) -> Vec<u16> {
    let mut seats: Vec<u16> = page
        .candidacies
        .iter()
        .filter(|row| row.organization == ours && row.road == Road::WithoutAffiliation)
        .map(|row| row.seat)
        .collect();
    if let Known::Held(nominees) = &primary.nominees {
        seats.extend(
            nominees
                .iter()
                .filter(|row| row.organization == ours)
                .map(|row| row.seat),
        );
    }
    seats.sort_unstable();
    seats.dedup();
    seats
}

fn primary_page(
    page: &CountyGovernmentPage,
    primary: &PrimaryPage,
    ours: u64,
    names: Names<'_>,
) -> Shown {
    let ballot = on_the_ballot(page, primary, ours);
    let mut lost: Vec<_> = primary
        .contests
        .iter()
        .filter_map(|contest| race(contest, ours))
        .filter(|race| !race.won)
        .map(|race| race.seat)
        .collect();
    lost.dedup();
    let beaten = words::seat_numbers(&lost).to_lowercase();
    let stands = !ballot.is_empty();
    let lead = match (stands, lost.len()) {
        (true, 0) => format!("We're on the ballot for {}.", seats(ballot.len())),
        (true, _) => format!(
            "We're on the ballot for {}, and lost the primary for {beaten}.",
            seats(ballot.len())
        ),
        (false, 0) => "The parties named their candidates, and we aren't among them.".into(),
        (false, _) => format!("We lost the primary for {beaten}."),
    };
    let mut told: Vec<_> = primary
        .contests
        .iter()
        .filter_map(|contest| words::our_result(contest, "", names))
        .map(|line| (Glyph::BallotBox, line.trim_end().into()))
        .collect();
    told.extend(
        words::unopposed_result(primary, "", names)
            .into_iter()
            .map(|line| (Glyph::Flag, line.trim_end().into())),
    );
    let count = page.cycle.map(|cycle| cycle.count);
    Shown {
        question: QUESTION,
        lead,
        picture: if stands {
            Picture::SeatsWon
        } else {
            Picture::SeatsLost
        },
        under: count.filter(|_| stands).map(|at| {
            format!(
                "The county votes in period {at}, {}.",
                strike_sites::periods(at.saturating_sub(page.period)) + " from now"
            )
        }),
        seats: Vec::new(),
        cards: vec![
            Sheet {
                ink: if stands { Ink::Red } else { Ink::Black },
                lines: vec![if stands {
                    (
                        Glyph::Flag,
                        format!(
                            "We stand for {}.",
                            words::seat_numbers(&ballot).to_lowercase()
                        ),
                    )
                } else {
                    (Glyph::TurnBack, "We don't stand in this election.".into())
                }],
                ..Sheet::named(CardStock::Handbill, "Our races")
            },
            Sheet {
                lines: told,
                ..Sheet::named(CardStock::Clipping, "The primary")
            },
            effort(page, primary.election_year),
            Sheet {
                lines: vec![if stands {
                    (
                        Glyph::People,
                        "Until the count, reach the households our pledge would leave better off, at work and at their doors.".into(),
                    )
                } else {
                    (
                        Glyph::Barricade,
                        "Strikes don't wait for an election.".into(),
                    )
                }],
                acts: vec![
                    go("See our campaign", OrganizerInspector::Campaign),
                    go("See where to organize", OrganizerInspector::OrganizeSites),
                ],
                ..Sheet::named(CardStock::Index, "What comes next")
            },
        ],
    }
}

/// The page of `page`'s newest count that is news, for us as `page` names us.
fn of(page: &CountyGovernmentPage, names: Names<'_>) -> Option<Shown> {
    let ours = names.ours?;
    if let Some(general) = page
        .general
        .as_ref()
        .filter(|general| page.period >= general.news_period)
    {
        return Some(general_page(page, general, ours));
    }
    let primary = page
        .primary
        .as_ref()
        .filter(|primary| page.period >= primary.news_period)?;
    Some(primary_page(page, primary, ours, names))
}

/// What the page shows of the live period, or `None` where no count is news.
pub(super) fn shown(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    let view = super::strike_fund::live_view(client, session)?;
    let page = client
        .government
        .as_ref()
        .filter(|page| page.period == view.period)?;
    let names = Names::of(page, Some(view.actor_id), client.county_review.as_ref());
    of(page, names)
}

/// What the message line says when a count's news pauses play.
pub(super) fn pause_message(page: &CountyGovernmentPage) -> Option<String> {
    let names = Names {
        ours: page.organization,
        county: None,
    };
    Some(format!("Play paused: {}", of(page, names)?.lead))
}
