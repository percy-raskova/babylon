//! How the county's commission voted on our bill, on a page of its own (ADR364, ADR410 L11).
//!
//! It opens by itself in the period of the vote (`ending`), and only for a bill of ours. It says whether the bill is
//! law, what it changes and for how many people, how each seat voted, what it took and what comes next. Every figure is
//! the government page's own record of the roll call and the law, our campaign's book and the county's own roll.

use super::ending::{Picture, SeatMark, Shown};
use super::government_words as words;
use super::rule_boxes::Rules;
use super::sheets::{Ink, Sheet};
use super::ui::OrganizerAction;
use super::{election_page, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use babylon_interface::theme::{CardStock, Glyph};
use babylon_persistence::national_economy::government::CountyGovernmentPage;
use babylon_persistence::runtime_session::CountyReviewProjection;
use babylon_practice_contract::{
    CountyLapsedMotion, CountyRollCall, LawRow, LawStatus, LawValue, SeatVote,
};

/// The title of the page, and the label of the board's control that reopens it.
pub(super) const TITLE: &str = "How the commission voted";

/// The decision question the page answers (UI-10).
pub(super) const QUESTION: &str =
    "Is our bill law, what does it change and for whom, and what comes next?";

pub(super) const RULES: &Rules = &[
    (
        "How a bill becomes law",
        &[
            "More than half of the seats must vote aye. The County Executive can veto what they pass, and two thirds of the seats beat the veto.",
            "It is law from the period after the vote.",
        ],
    ),
    (
        "Why the incumbents vote no",
        &["They vote for a bill only when it pays owners, and none of ours does. The Executive vetoes by the same rule."],
    ),
    (
        "What stands above the county",
        &["A law of Michigan or of the nation voids a county law that it forbids, even after the commission has passed it."],
    ),
];

/// What became of our bill in the page's period.
#[derive(Clone, Copy, Debug)]
enum End<'a> {
    /// The commission voted on it.
    Voted(&'a CountyRollCall),
    /// We held no seat when its vote came, so there was none.
    Lapsed(&'a CountyLapsedMotion),
}

impl End<'_> {
    const fn bill(&self) -> &LawRow {
        match self {
            Self::Voted(record) => &record.roll_call.bill,
            Self::Lapsed(lapse) => &lapse.motion.bill,
        }
    }
}

/// Our bill's end, where `page` is of the period that brought it.
fn end(page: &CountyGovernmentPage) -> Option<End<'_>> {
    let ours = page.organization?;
    let voted = page
        .roll_call
        .as_ref()
        .filter(|record| record.voted_period == page.period && record.roll_call.mover == ours);
    voted.map(End::Voted).or_else(|| {
        page.lapsed
            .iter()
            .find(|lapse| lapse.lapsed_period == page.period && lapse.motion.mover == ours)
            .map(End::Lapsed)
    })
}

/// Whether a law above the county voids `bill`, by the row the page lists for it.
fn void(page: &CountyGovernmentPage, bill: &LawRow) -> bool {
    page.law
        .iter()
        .any(|line| line.row == *bill && matches!(line.status, Some(LawStatus::Preempted { .. })))
}

/// Whether the bill is law and changes something.
fn won(page: &CountyGovernmentPage, end: End<'_>) -> bool {
    match end {
        End::Voted(record) => record.roll_call.enacted() && !void(page, end.bill()),
        End::Lapsed(_) => false,
    }
}

/// What became of it, in one sentence.
fn result(page: &CountyGovernmentPage, end: End<'_>) -> String {
    let End::Voted(record) = end else {
        return "Our bill died without a vote: we hold no seat.".into();
    };
    let call = &record.roll_call;
    let (ayes, nays) = (call.ayes, call.nays);
    match (call.passed, call.enacted(), call.vetoed) {
        (false, _, _) => format!("The commission voted our bill down, {ayes} to {nays}."),
        (true, false, _) => {
            format!("Our bill passed, {ayes} to {nays}, and the Executive's veto killed it.")
        }
        (true, true, _) if void(page, end.bill()) => {
            format!("Our bill passed, {ayes} to {nays}, but a law above the county voids it.")
        }
        (true, true, true) => {
            format!("Our bill is law, {ayes} to {nays}, over the Executive's veto.")
        }
        (true, true, false) => format!("Our bill is law, {ayes} to {nays}."),
    }
}

/// The people on the county's relief, by its roll: one unit for each.
fn on_relief(county: Option<&CountyReviewProjection>) -> Option<u64> {
    county?
        .roll
        .iter()
        .try_fold(0_u64, |sum, (_, units)| sum.checked_add(*units))
        .filter(|people| *people > 0)
}

/// What a unit of relief pays under the bill, where the bill is of relief.
fn relief(bill: &LawRow) -> Option<i128> {
    match &bill.value {
        LawValue::ReliefUnit(steps) => steps.first().map(|step| step.unit_micros),
        _ => None,
    }
}

fn people(count: u64) -> String {
    words::counted(count, "person", "people")
}

/// What the bill changes and for how many, or what stays as it was.
fn changes(
    page: &CountyGovernmentPage,
    end: End<'_>,
    county: Option<&CountyReviewProjection>,
) -> Sheet {
    let bill = end.bill();
    let from = bill.effective.from;
    let today = county.map(|county| county.unit_price_micros);
    let money = human_numbers::money;
    if !won(page, end) {
        let mut lines = Vec::new();
        if let (Some(_), Some(today)) = (relief(bill), today) {
            lines.push((
                Glyph::Coin,
                format!(
                    "County relief stays at {} a period for each person.",
                    money(today)
                ),
            ));
        } else {
            lines.push((
                Glyph::TurnBack,
                format!(
                    "The county has no law of ours on {}.",
                    words::lever_words(bill.lever)
                ),
            ));
        }
        if let (Some(_), Some(count)) = (relief(bill), on_relief(county)) {
            lines.push((Glyph::People, format!("{} are on it now.", people(count))));
        }
        return Sheet {
            lines,
            ..Sheet::named(CardStock::Handbill, "Nothing changes")
        };
    }
    let mut lines = Vec::new();
    let name = if let Some(unit) = relief(bill) {
        if let Some(count) = on_relief(county) {
            lines.push((
                Glyph::People,
                format!(
                    "It goes to everyone on county relief: {} now.",
                    people(count)
                ),
            ));
        }
        if let Some(today) = today {
            lines.push((
                Glyph::Coin,
                format!("Each of them gets {} a period today.", money(today)),
            ));
        }
        lines.push((
            Glyph::Clock,
            format!(
                "It's law from period {from}. The county pays the new amount from period {}.",
                from.saturating_add(1)
            ),
        ));
        format!("{} a period each", money(unit))
    } else {
        lines.push((
            Glyph::Scroll,
            format!(
                "It sets {}: {}.",
                words::lever_words(bill.lever),
                words::value_words(&bill.value)
            ),
        ));
        lines.push((Glyph::Clock, format!("It's law from period {from}.")));
        "A law of our own".into()
    };
    Sheet {
        ink: Ink::Red,
        lines,
        ..Sheet::named(CardStock::Handbill, name)
    }
}

/// The votes it takes, and how it stood against them.
fn tally(page: &CountyGovernmentPage, record: &CountyRollCall) -> String {
    let call = &record.roll_call;
    format!(
        "{} aye and {} nay. A bill needs {} to pass, and {} to beat the Executive's veto.",
        call.ayes, call.nays, page.votes_to_pass, page.votes_to_override
    )
}

fn marks(record: &CountyRollCall) -> Vec<SeatMark> {
    let ours = record.roll_call.mover;
    record
        .roll_call
        .seats
        .iter()
        .map(|seat| SeatMark {
            number: seat.seat,
            ours: seat.organization == ours,
            did: match seat.vote {
                SeatVote::Aye => "Aye".into(),
                SeatVote::Nay => "Nay".into(),
            },
        })
        .collect()
}

/// Who voted which way, and what the Executive did.
fn voted(page: &CountyGovernmentPage, end: End<'_>) -> Sheet {
    let End::Voted(record) = end else {
        return Sheet {
            lines: vec![(
                Glyph::TurnBack,
                "A bill needs a seat of ours when its vote comes.".into(),
            )],
            ..Sheet::named(CardStock::Clipping, "No vote")
        };
    };
    let call = &record.roll_call;
    let count = |mine: bool, vote: SeatVote| {
        call.seats
            .iter()
            .filter(|seat| (seat.organization == call.mover) == mine && seat.vote == vote)
            .count() as u64
    };
    let mut lines = vec![(
        Glyph::BallotBox,
        format!(
            "{} of ours voted aye.",
            words::counted(count(true, SeatVote::Aye), "seat", "seats")
        ),
    )];
    let against = count(false, SeatVote::Nay);
    if against > 0 {
        lines.push((
            Glyph::TurnBack,
            format!(
                "{} of the incumbents voted nay.",
                words::counted(against, "seat", "seats")
            ),
        ));
    }
    if call.vetoed {
        lines.push((
            Glyph::Shield,
            if call.overridden {
                format!(
                    "The Executive vetoed it, and our {} votes beat the veto.",
                    call.ayes
                )
            } else {
                format!(
                    "The Executive vetoed it. Beating that takes {} votes, and it had {}.",
                    page.votes_to_override, call.ayes
                )
            },
        ));
    }
    Sheet {
        lines,
        ..Sheet::named(CardStock::Clipping, "The vote")
    }
}

/// What it took to bring the bill to a vote.
fn took(page: &CountyGovernmentPage, end: End<'_>) -> Sheet {
    let moved = match end {
        End::Voted(record) => record.motion.moved_period,
        End::Lapsed(lapse) => lapse.motion.moved_period,
    };
    let mut lines = page
        .campaign
        .as_ref()
        .and_then(|book| book.campaign.as_ref())
        .map_or_else(Vec::new, election_page::took);
    let seated = page
        .body
        .seats
        .iter()
        .filter(|seat| Some(seat.organization) == page.organization)
        .map(|seat| seat.seated_period)
        .min();
    if let Some(since) = seated {
        lines.push((
            Glyph::Flag,
            format!("Our people have sat on the commission since period {since}."),
        ));
    }
    lines.push((
        Glyph::Scroll,
        format!("We moved the bill in period {moved}."),
    ));
    Sheet {
        lines,
        ..Sheet::named(CardStock::Bill, "What it took")
    }
}

/// Where the vote leaves us.
fn next(page: &CountyGovernmentPage, end: End<'_>) -> Sheet {
    let go = |label: &str, reading| (label.into(), OrganizerAction::Inspect(reading));
    let mut lines = Vec::new();
    let mut acts = Vec::new();
    if won(page, end) {
        lines.push((
            Glyph::Book,
            "The county's ledger shows each payment, now that we sit there.".into(),
        ));
        acts.push(go(
            "See the county's ledger",
            OrganizerInspector::CountyLedger,
        ));
    } else if let End::Voted(record) = end {
        let call = &record.roll_call;
        let needed = if call.passed {
            page.votes_to_override
        } else {
            page.votes_to_pass
        };
        let short = needed.saturating_sub(call.ayes);
        if short > 0 {
            lines.push((
                Glyph::BallotBox,
                format!(
                    "It was {} short. The incumbents won't give them, so more seats have to be ours.",
                    words::counted(short.into(), "vote", "votes")
                ),
            ));
        }
        lines.push((
            Glyph::Scroll,
            "Who voted against it stands on record.".into(),
        ));
    }
    let until = page
        .body
        .seats
        .iter()
        .filter(|seat| Some(seat.organization) == page.organization)
        .map(|seat| seat.term_ends_period)
        .min();
    if let Some(until) = until {
        lines.push((
            Glyph::Clock,
            format!("We hold our seats until the next commission sits, in period {until}."),
        ));
    }
    acts.push(go("See the government", OrganizerInspector::Government));
    Sheet {
        lines,
        acts,
        ..Sheet::named(CardStock::Index, "What comes next")
    }
}

/// The page of the end of our bill in `page`'s period.
fn of(page: &CountyGovernmentPage, county: Option<&CountyReviewProjection>) -> Option<Shown> {
    let end = end(page)?;
    let (under, seats) = match end {
        End::Voted(record) => (Some(tally(page, record)), marks(record)),
        End::Lapsed(_) => (None, Vec::new()),
    };
    Some(Shown {
        question: QUESTION,
        lead: result(page, end),
        picture: if won(page, end) {
            Picture::BillWon
        } else {
            Picture::BillLost
        },
        under,
        seats,
        cards: vec![
            changes(page, end, county),
            voted(page, end),
            took(page, end),
            next(page, end),
        ],
    })
}

/// The page of the live period, where the client holds it.
fn live<'a>(
    client: &'a OrganizerClient,
    session: &ObserverSession,
) -> Option<&'a CountyGovernmentPage> {
    let view = super::strike_fund::live_view(client, session)?;
    client
        .government
        .as_ref()
        .filter(|page| page.period == view.period)
}

/// What the page shows of the live period, or `None` where no bill of ours came to its end.
pub(super) fn shown(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    of(live(client, session)?, client.county_review.as_ref())
}

/// Whether a bill of ours came to its end in the live period.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    live(client, session).and_then(end).is_some()
}

/// Whether the board's control for the page is shown now, or `None` for any other control.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    (action == OrganizerAction::Inspect(OrganizerInspector::CountyVote))
        .then(|| open.lists_boards() && has_entry(client, session))
}

/// What the message line says when the end of our bill pauses play.
pub(super) fn pause_message(page: Option<&CountyGovernmentPage>) -> Option<String> {
    let page = page?;
    Some(format!("Play paused: {}", result(page, end(page)?)))
}

/// What the bill sets, as the law would have it.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    let Some((page, end)) = live(client, session).and_then(|page| Some((page, end(page)?))) else {
        return "The commission voted on no bill of ours this period.".into();
    };
    let bill = end.bill();
    let mut text = format!(
        "What our bill sets · {} · {}",
        words::lever_words(bill.lever),
        words::value_words(&bill.value)
    );
    if let Some(line) = page
        .law
        .iter()
        .find(|line| line.row == *bill && void(page, bill))
    {
        text.push('\n');
        text.push_str(&words::status_words(page, line));
    }
    text
}
