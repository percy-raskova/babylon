//! The words of the county's government page (ADR364; elections and government design G.3, D,
//! L.3): the Commission seat by seat, the cycle's dates and the periods left to each, the counts
//! as they stand with every row they hold, the law over the county with each row's status, the
//! motion, the roll call seat by seat, the lapses, Michigan's election law, the closed roads and
//! the county's ledger.
//!
//! Every count and every roll call opens on its rows (design L.3, nested explanations). A value
//! the page does not hold is said to be not held, with its name and why, and is never shown as a
//! zero (UI-07).
//!
//! This module is pure: it reads no resource and no database.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use babylon_persistence::national_economy::government::{
    ClosedRoadKind, ContestPage, CountyGovernmentPage, CountyLedgerPage, CountySpending,
    GovernmentKnowledge, Known, LawLine, NotHeld, PrimaryPage,
};
use babylon_persistence::runtime_session::{self, CountyReviewProjection};
use babylon_practice_contract::{
    BodyTerms, Candidacy, CountyLapsedMotion, CountyMotion, CountyRollCall, EnactingAct, Filing,
    LawJurisdiction, LawRow, LawRowId, LawStatus, LawValue, Lever, Nominee, OrganizerBill,
    PartyLine, PositionKey, Road, RollCall, RowCount, SeatVote, StreetPolicing, MICHIGAN,
};

use super::campaign_cards;
use super::workspace::BillVotes;
use crate::human_numbers;

/// How the page names the organizations it lists: ours, and the one that holds the body.
#[derive(Clone, Copy, Debug)]
pub(super) struct Names<'a> {
    /// Our organization, by the actor identity the organizer uses.
    pub(super) ours: Option<u64>,
    /// The county's roster, for a position's name.
    pub(super) county: Option<&'a CountyReviewProjection>,
}

impl<'a> Names<'a> {
    /// The names of `page`, with `ours` as our organization.
    pub(super) fn of(
        page: &CountyGovernmentPage,
        ours: Option<u64>,
        county: Option<&'a CountyReviewProjection>,
    ) -> Self {
        Self {
            ours: page.organization.or(ours),
            county,
        }
    }

    /// An organization: us, or the incumbents, the one other organization of the county's races (ADR364 R17). A
    /// reading that knows no "us" has only its number.
    pub(super) fn organization(self, organization: u64) -> String {
        match self.ours {
            Some(ours) if ours == organization => "us".into(),
            Some(_) => "the incumbents".into(),
            None => format!("organization {organization}"),
        }
    }

    /// A position of the county's roster.
    pub(super) fn position(self, key: PositionKey) -> String {
        self.county.map_or_else(
            || {
                format!(
                    "{} · budget group {} · {} at work · {} looking for work",
                    runtime_session::band_label(key.band),
                    key.group,
                    key.at_work,
                    key.seeking
                )
            },
            |county| super::county::name_of(county, key),
        )
    }
}

/// A count with its noun, in the singular for one.
pub(super) fn counted(count: u64, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(u128::from(count)),
        if count == 1 { one } else { many }
    )
}

/// A party's line, or none.
pub(super) fn line_words(line: Option<PartyLine>) -> String {
    line.map_or_else(
        || "no party's line".into(),
        |line| format!("{}'s line", line.name()),
    )
}

/// A road to the general election.
pub(super) fn road_words(road: Road) -> String {
    match road {
        Road::Primary(line) => format!("in {}'s primary", line.name()),
        Road::WithoutAffiliation => "without party affiliation".into(),
    }
}

/// A government, by its place.
pub(super) fn jurisdiction_words(jurisdiction: LawJurisdiction) -> String {
    match jurisdiction {
        LawJurisdiction::Nation => "the nation".into(),
        LawJurisdiction::State(code) if code == MICHIGAN => "Michigan".into(),
        LawJurisdiction::State(code) => format!("the state {}", String::from_utf8_lossy(&code)),
        LawJurisdiction::Place(code) => {
            format!("the county ({})", String::from_utf8_lossy(&code))
        }
    }
}

/// A lever of law, in words.
pub(super) const fn lever_words(lever: Lever) -> &'static str {
    match lever {
        Lever::CountyPayFloor => "a pay floor for the county's own workers",
        Lever::OrderWhenShort => "the claim the county pays first when short",
        Lever::PrivatePayFloor => "a pay floor for the employers in the county",
        Lever::MinimumWage => "the minimum wage",
        Lever::LocalLabourPreemption => "no local labour rule for private employers",
        Lever::PublicStrikeBan => "no strike by a public employee",
        Lever::CountyRelief => "what the county's relief pays each person on it",
        Lever::StreetPolicing => "how the police go after the street",
    }
}

/// How the police go after the street, in words.
pub(super) const fn policing_words(policy: StreetPolicing) -> &'static str {
    match policy {
        StreetPolicing::Sweeps => "street sweeps: jail for selling and for stealing",
        StreetPolicing::ReportedThefts => {
            "the police answer reported thefts, and nobody is jailed for selling"
        }
        StreetPolicing::NoJail => "no jail for selling or stealing",
    }
}

/// What a row of law sets.
pub(super) fn value_words(value: &LawValue) -> String {
    match value {
        LawValue::Floor(steps) => steps
            .iter()
            .map(|step| {
                format!(
                    "{} an hour from period {}",
                    human_numbers::money(step.hourly_micros),
                    step.from_period
                )
            })
            .collect::<Vec<_>>()
            .join(", then "),
        LawValue::DebtOrder(order) => format!(
            "when short, it pays {} first",
            super::county_debt_panel::order_words(*order)
        ),
        LawValue::Preempts(levers) => format!(
            "it forbids a lower row of: {}",
            levers
                .iter()
                .map(|lever| lever_words(*lever))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        LawValue::Prohibition => "it forbids it".into(),
        LawValue::Policing(policy) => policing_words(*policy).into(),
        LawValue::ReliefUnit(steps) => steps
            .iter()
            .map(|step| {
                format!(
                    "{} a period for each person on it, from period {}",
                    human_numbers::money(step.unit_micros),
                    step.from_period
                )
            })
            .collect::<Vec<_>>()
            .join(", then "),
    }
}

/// A bill the organization may pledge or move, in words.
pub(super) fn bill_words(bill: OrganizerBill) -> String {
    match bill {
        OrganizerBill::CountyPayFloor(rate) => format!(
            "a pay floor for the county's own workers of {} an hour",
            human_numbers::money(rate.hourly_micros)
        ),
        OrganizerBill::OrderWhenShort(order) => format!(
            "when the county is short, it pays {} first",
            super::county_debt_panel::order_words(order)
        ),
        OrganizerBill::PrivatePayFloor(rate) => format!(
            "a pay floor for the employers in the county of {} an hour",
            human_numbers::money(rate.hourly_micros)
        ),
        OrganizerBill::CountyRelief(unit) => format!(
            "county relief of {} a period for each person on it",
            human_numbers::money(unit.unit_micros)
        ),
        OrganizerBill::StreetPolicing(policy) => policing_words(policy).into(),
    }
}

/// A row of law by its name: its government, its lever and the period it starts in.
fn row_name(row: &LawRow) -> String {
    format!(
        "{}'s row on {} (from period {})",
        jurisdiction_words(row.jurisdiction),
        lever_words(row.lever),
        row.effective.from
    )
}

/// The row of `page`'s law named `id`, by its name; one the page does not list is
/// said to be so.
fn named_row(page: &CountyGovernmentPage, id: LawRowId) -> String {
    page.law.iter().find(|line| line.id == id).map_or_else(
        || "a law this page does not list".into(),
        |line| row_name(&line.row),
    )
}

pub(super) fn status_words(page: &CountyGovernmentPage, line: &LawLine) -> String {
    match line.status {
        None => "its term has ended".into(),
        Some(LawStatus::Pending) => format!(
            "pending: enacted, in force from period {}",
            line.row.effective.from
        ),
        Some(LawStatus::InForce) => "in force".into(),
        Some(LawStatus::Preempted { by }) => {
            format!("PREEMPTED: void, by {}", named_row(page, by))
        }
        Some(LawStatus::Enjoined) => "enjoined: a court has stayed it".into(),
        Some(LawStatus::Struck) => "struck: a court has struck it".into(),
    }
}

/// The law a row is part of, and what it is on: "The county's law: the minimum wage".
pub(super) fn law_name(line: &LawLine) -> String {
    let of = match line.row.jurisdiction {
        LawJurisdiction::Nation => "The nation's law".to_owned(),
        LawJurisdiction::State(code) if code == MICHIGAN => "Michigan's law".to_owned(),
        LawJurisdiction::Place(_) => "The county's law".to_owned(),
        other @ LawJurisdiction::State(_) => format!("The law of {}", jurisdiction_words(other)),
    };
    format!("{of}: {}", lever_words(line.row.lever))
}

/// What a row of law sets, in a sentence.
pub(super) fn law_sets(line: &LawLine) -> String {
    match &line.row.value {
        LawValue::Preempts(levers) => format!(
            "The county can't make a law on {}.",
            levers
                .iter()
                .map(|lever| lever_words(*lever))
                .collect::<Vec<_>>()
                .join(", nor on ")
        ),
        LawValue::Prohibition => "It is forbidden.".into(),
        value => campaign_cards::sentence(&value_words(value)),
    }
}

/// Where a row of law comes from.
pub(super) fn law_source(line: &LawLine) -> String {
    match &line.row.enacting_act {
        EnactingAct::Event(_) => "The commission voted it in.".into(),
        EnactingAct::Observed(source) => format!("Observed: {source}."),
    }
}

/// The Commission, seat by seat: its holder, its line and its term.
pub(super) fn seats(text: &mut String, page: &CountyGovernmentPage, names: Names<'_>) {
    let holder = page.held_by.map_or_else(
        || "no organization holds a majority".into(),
        |holder| format!("held by {}", names.organization(holder)),
    );
    let _ = write!(
        text,
        "\n\nTHE COMMISSION · {} · {holder}\nA bill passes with {} ayes; the Executive's veto falls to {}.",
        counted(page.body.seats.len() as u64, "seat", "seats"),
        page.votes_to_pass,
        page.votes_to_override
    );
    // Seats held alike read as one line.
    let mut alike: Vec<(String, Vec<u16>)> = Vec::new();
    for seat in &page.body.seats {
        let terms = format!(
            "{} · on {} · seated in period {} · term ends in period {}",
            names.organization(seat.organization),
            line_words(seat.line),
            seat.seated_period,
            seat.term_ends_period
        );
        match alike.iter_mut().find(|(held, _)| *held == terms) {
            Some((_, numbers)) => numbers.push(seat.number),
            None => alike.push((terms, vec![seat.number])),
        }
    }
    for (terms, numbers) in alike {
        let _ = write!(text, "\n{} · {terms}", seat_numbers(&numbers));
    }
}

/// Seat numbers in order as their runs: "Seat 9", "Seats 1 to 8, 10 to 15", "Seats 14, 15".
pub(super) fn seat_numbers(numbers: &[u16]) -> String {
    let runs: Vec<_> = numbers
        .chunk_by(|low, high| low.checked_add(1) == Some(*high))
        .filter_map(|run| match run {
            [] => None,
            [one] => Some(one.to_string()),
            [first, last] => Some(format!("{first}, {last}")),
            [first, .., last] => Some(format!("{first} to {last}")),
        })
        .collect();
    let word = if numbers.len() == 1 { "Seat" } else { "Seats" };
    format!("{word} {}", runs.join(", "))
}

/// When a date of the cycle falls against the page's period: the periods left to it, or that it
/// has passed.
pub(super) fn left(period: u64, at: u64) -> String {
    match at.checked_sub(period) {
        Some(0) => "this period".into(),
        Some(periods) => format!("{} left", counted(periods, "period", "periods")),
        None => "passed".into(),
    }
}

/// A count's totals: each slate's votes and the winner, or the totals not held, by name.
fn totals(contest: &ContestPage, names: Names<'_>) -> String {
    match &contest.totals {
        Known::Held(totals) => {
            let slates = totals
                .slates
                .iter()
                .map(|slate| {
                    format!(
                        "{} on {} · {}",
                        names.organization(slate.organization),
                        line_words(slate.line),
                        counted(slate.votes, "vote", "votes")
                    )
                })
                .collect::<Vec<_>>()
                .join(" · ");
            format!(
                "Totals · {slates}\nWon by {}",
                names.organization(totals.winner)
            )
        }
        Known::NotHeld(refusal) => format!("Totals · not known: {refusal}"),
    }
}

/// One row of a count: the district's households in the position, and what each did.
pub(super) fn row_words(row: &RowCount, names: Names<'_>) -> String {
    let voted = row
        .kept
        .checked_add(row.switched)
        .and_then(|voted| voted.checked_add(row.without_hours));
    let home = voted.and_then(|voted| row.households.checked_sub(voted));
    let never = row.households.checked_sub(row.reached);
    format!(
        "{} · {} · {} kept what they have · {} switched to the slate that reached them · {} would have voted and had no hour left · {} · {}",
        names.position(row.key),
        counted(row.households, "household", "households"),
        human_numbers::grouped(u128::from(row.kept)),
        human_numbers::grouped(u128::from(row.switched)),
        human_numbers::grouped(u128::from(row.without_hours)),
        home.map_or_else(
            || "who stayed home is not counted: the row's votes exceed its households".into(),
            |home| format!("{} stayed home", human_numbers::grouped(u128::from(home)))
        ),
        never.map_or_else(
            || "who was never reached is not counted: the row's reach exceeds its households".into(),
            |never| format!("{} never reached by any slate", human_numbers::grouped(u128::from(never)))
        )
    )
}

/// The rows of a count the page holds, then the rows it does not, by count and by why.
fn rows(text: &mut String, contest: &ContestPage, names: Names<'_>) {
    let mut not_held: Option<(usize, NotHeld)> = None;
    for row in &contest.rows {
        match row {
            Known::Held(row) => {
                let _ = write!(text, "\n  {}", row_words(row, names));
            }
            Known::NotHeld(refusal) => {
                let count = not_held.map_or(1, |(count, _)| count + 1);
                not_held = Some((count, *refusal));
            }
        }
    }
    if let Some((count, refusal)) = not_held {
        let _ = write!(
            text,
            "\n  {} of the district not known: {refusal}",
            counted(count as u64, "row", "rows")
        );
    }
    if contest.rows.is_empty() {
        text.push_str("\n  The district holds no household row.");
    }
}

/// One contest of a count: its seat and primary, its holder, the payroll's standing slate, the
/// totals and every row.
pub(super) fn contest(text: &mut String, contest: &ContestPage, names: Names<'_>) {
    let race = contest.primary.map_or_else(
        || "the general election".into(),
        |line| format!("{}'s primary", line.name()),
    );
    let standing = contest.standing.map_or_else(
        || "the payroll stands with no slate here, so the households the county pays and nobody reached stay home".into(),
        |standing| format!("the payroll's standing vote goes to {}", names.organization(standing)),
    );
    let _ = write!(
        text,
        "\nSeat {} · {race} · held by {} · {standing}\n{}",
        contest.seat,
        names.organization(contest.holder),
        totals(contest, names)
    );
    rows(text, contest, names);
}

/// How our own race came out, before the tables that explain it: `then` is what a win brings. None where we did not
/// stand.
pub(super) fn our_result(contest: &ContestPage, then: &str, names: Names<'_>) -> Option<String> {
    let ours = names.ours?;
    let Known::Held(totals) = &contest.totals else {
        return None;
    };
    let most = |mine: bool| {
        totals
            .slates
            .iter()
            .filter(|slate| (slate.organization == ours) == mine)
            .map(|slate| slate.votes)
            .max()
    };
    let votes = format!(
        "{} to {}",
        counted(most(true)?, "vote", "votes"),
        human_numbers::grouped(u128::from(most(false).unwrap_or(0)))
    );
    let race = contest.primary.map_or_else(
        || format!("seat {}", contest.seat),
        |line| format!("{}'s primary for seat {}", line.name(), contest.seat),
    );
    Some(if totals.winner == ours {
        format!("We won {race}, {votes}. {then}")
    } else {
        format!("We lost {race}, {votes}.")
    })
}

fn nominees_words(nominees: &[Nominee], names: Names<'_>) -> String {
    if nominees.is_empty() {
        return "none".into();
    }
    nominees
        .iter()
        .map(|nominee| {
            format!(
                "seat {} on {}: {}",
                nominee.seat,
                line_words(Some(nominee.line)),
                names.organization(nominee.organization)
            )
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The primaries that named us with nobody against us, so that nothing was counted: one sentence for each line.
pub(super) fn unopposed_result(primary: &PrimaryPage, then: &str, names: Names<'_>) -> Vec<String> {
    let Known::Held(nominees) = &primary.nominees else {
        return Vec::new();
    };
    let mut seats: BTreeMap<PartyLine, Vec<u16>> = BTreeMap::new();
    for nominee in nominees {
        let counted = primary
            .contests
            .iter()
            .any(|row| row.seat == nominee.seat && row.primary == Some(nominee.line));
        if names.ours == Some(nominee.organization) && !counted {
            seats.entry(nominee.line).or_default().push(nominee.seat);
        }
    }
    seats
        .into_iter()
        .map(|(line, seats)| {
            format!(
                "Nobody ran against us in {}'s primary for {}. {then}",
                line.name(),
                seat_numbers(&seats).to_lowercase()
            )
        })
        .collect()
}

/// Each line's nominee for each seat that a primary named, or why they are not held.
pub(super) fn primary_nominees(text: &mut String, primary: &PrimaryPage, names: Names<'_>) {
    match &primary.nominees {
        Known::Held(nominees) => {
            let _ = write!(text, "\nNominees · {}", nominees_words(nominees, names));
        }
        Known::NotHeld(refusal) => {
            let _ = write!(text, "\nNominees · not known: {refusal}");
        }
    }
}

/// The counts the page holds: the primary from its count to its news, the general count from its
/// count to its seating. A period with no count says when the next one falls.
pub(super) fn counts(text: &mut String, page: &CountyGovernmentPage, names: Names<'_>) {
    text.push_str("\n\nTHE COUNTS");
    if page.primary.is_none() && page.general.is_none() {
        let next = page.cycle.as_ref().map_or_else(
            || "The game holds no later count.".into(),
            |cycle| {
                format!(
                    "The primary is counted in period {} and the general election in period {}.",
                    cycle.primary, cycle.count
                )
            },
        );
        let _ = write!(
            text,
            "\nNo count is held in period {}. {next} The counts as they stand between counts are not read yet.",
            page.period
        );
    }
    if let Some(primary) = &page.primary {
        let _ = write!(
            text,
            "\nThe primary of {} · counted in period {} · news in period {}",
            primary.election_year, primary.counted_period, primary.news_period
        );
        if primary.contests.is_empty() {
            text.push_str("\nNo primary had two slates, so none was counted.");
        }
        for one in &primary.contests {
            contest(text, one, names);
        }
        primary_nominees(text, primary, names);
    }
    if let Some(general) = &page.general {
        let _ = write!(
            text,
            "\nThe general election of {} · counted in period {} · news in period {} · seated in period {}",
            general.election_year, general.counted_period, general.news_period, general.seated_period
        );
        for one in &general.contests {
            contest(text, one, names);
        }
        match &general.unopposed {
            Known::Held(elected) if elected.is_empty() => {}
            Known::Held(elected) => {
                for seat in elected {
                    let _ = write!(
                        text,
                        "\nSeat {} · taken without a count by {} on {}",
                        seat.seat,
                        names.organization(seat.organization),
                        line_words(seat.line)
                    );
                }
            }
            Known::NotHeld(refusal) => {
                let _ = write!(
                    text,
                    "\nThe seats taken without a count · not known: {refusal}"
                );
            }
        }
    }
}

/// A candidacy: who stands, for which seat, on which road, and how it came to stand.
pub(super) fn candidacy_words(candidacy: &Candidacy, names: Names<'_>) -> String {
    let filing = match candidacy.filing {
        Filing::StandsAgain => "stands again without an act".into(),
        Filing::Filed { period } => format!("filed in period {period}"),
    };
    format!(
        "Seat {} · {} · {} · {filing}",
        candidacy.seat,
        names.organization(candidacy.organization),
        road_words(candidacy.road)
    )
}

/// The cycle's filings and nominees: public records.
pub(super) fn filings(text: &mut String, page: &CountyGovernmentPage, names: Names<'_>) {
    text.push_str("\n\nTHE FILINGS · public records");
    if page.candidacies.is_empty() {
        text.push_str("\nNo organization has filed this cycle. The incumbents stand again for every seat they hold, without an act.");
    }
    for candidacy in &page.candidacies {
        let _ = write!(text, "\n{}", candidacy_words(candidacy, names));
    }
    if !page.nominees.is_empty() {
        let _ = write!(
            text,
            "\nNominees, news · {}",
            nominees_words(&page.nominees, names)
        );
    }
}

/// A motion waiting for its vote.
pub(super) fn motion_words(motion: &CountyMotion, names: Names<'_>) -> String {
    format!(
        "A bill waits for its vote · moved in period {} by {} · {} · the body votes in period {}; passed, it is in force in period {}",
        motion.moved_period,
        names.organization(motion.mover),
        lever_words(motion.bill.lever),
        motion.moved_period.saturating_add(1),
        motion.bill.effective.from
    )
}

/// How the incumbents vote, where the bill pays owners nothing (`Body::roll_call`).
pub(super) const INCUMBENTS_VOTE: &str = "The incumbents vote for a bill only when it pays owners";

/// What our bill would get and what it needs, on the card of the act before the hours are spent.
pub(super) fn our_bill_on_the_card(votes: BillVotes) -> String {
    let (ours, to_pass) = (votes.ours, usize::from(votes.to_pass));
    let end = if ours < to_pass {
        "so it fails: the incumbents vote only for bills that pay owners. The vote goes on record"
            .into()
    } else if ours < usize::from(votes.to_override) {
        format!(
            "so it passes, but beating the Executive's veto takes {}",
            votes.to_override
        )
    } else {
        "enough to beat the Executive's veto too".into()
    };
    format!("The commission votes on it the period after. It needs {to_pass} and we hold {ours}, {end}.")
}

/// Why a bill did not become law: the ayes it lacked, and why the incumbents voted against it.
fn why_not_law(call: &RollCall) -> String {
    let terms = BodyTerms {
        seats: u16::try_from(call.seats.len()).unwrap_or(u16::MAX),
        ..babylon_practice_contract::wayne_county_commission_terms()
    };
    let (Ok(to_pass), Ok(to_override)) = (terms.votes_to_pass(), terms.votes_to_override()) else {
        return "The body has no seat.".into();
    };
    let needed = format!(
        "It needed {to_pass} ayes to pass, and {to_override} to beat the Executive's veto."
    );
    if call.bill.lever.pays_ownership_income() {
        needed
    } else {
        format!("{needed} {INCUMBENTS_VOTE}, and this one doesn't.")
    }
}

/// A roll call: the bill, the tally, the outcome and the veto, why it is no law where it is none, then every seat's
/// vote.
pub(super) fn roll_call_words(record: &CountyRollCall, names: Names<'_>) -> String {
    let call = &record.roll_call;
    let outcome = match (call.passed, call.vetoed, call.overridden) {
        (false, _, _) => "FAILED".to_owned(),
        (true, false, _) => format!("PASSED · in force in period {}", call.bill.effective.from),
        (true, true, false) => "PASSED, then VETOED by the Executive, and the veto stood".into(),
        (true, true, true) => format!(
            "PASSED, VETOED, and the veto OVERRIDDEN · in force in period {}",
            call.bill.effective.from
        ),
    };
    let mut text = format!(
        "The roll call of period {} · on {} ({}) · moved by {} in period {}\n{} · {} · {outcome}",
        record.voted_period,
        lever_words(call.bill.lever),
        value_words(&call.bill.value),
        names.organization(call.mover),
        record.motion.moved_period,
        counted(u64::from(call.ayes), "aye", "ayes"),
        counted(u64::from(call.nays), "nay", "nays"),
    );
    if !call.enacted() {
        let _ = write!(text, "\n{}", why_not_law(call));
    }
    for seat in &call.seats {
        let _ = write!(
            text,
            "\n  Seat {} · {} · {}",
            seat.seat,
            names.organization(seat.organization),
            match seat.vote {
                SeatVote::Aye => "aye",
                SeatVote::Nay => "nay",
            }
        );
    }
    text
}

/// How the body voted on our bill, in the period it voted: the count, and whether the bill is law. None for another
/// organization's bill, and once the vote is a period old.
pub(super) fn vote_news(page: &CountyGovernmentPage) -> Option<String> {
    let record = page
        .roll_call
        .as_ref()
        .filter(|record| record.voted_period == page.period)?;
    let call = &record.roll_call;
    if page.organization != Some(call.mover) {
        return None;
    }
    let (ayes, nays, from) = (call.ayes, call.nays, call.bill.effective.from);
    Some(match (call.passed, call.vetoed, call.overridden) {
        (false, _, _) => format!(
            "THE COMMISSION VOTED DOWN OUR BILL, {ayes} to {nays}. {}",
            why_not_law(call)
        ),
        (true, false, _) => format!(
            "OUR BILL PASSED, {ayes} to {nays}. It is law from period {from}."
        ),
        (true, true, false) => format!(
            "THE EXECUTIVE VETOED OUR BILL. It passed {ayes} to {nays}, and beating the veto takes {} votes.",
            page.votes_to_override
        ),
        (true, true, true) => format!(
            "OUR BILL PASSED OVER THE EXECUTIVE'S VETO, {ayes} to {nays}. It is law from period {from}."
        ),
    })
}

/// A motion that lapsed, and why.
pub(super) fn lapsed_words(lapse: &CountyLapsedMotion, names: Names<'_>) -> String {
    format!(
        "A bill lapsed in period {} · {} · moved by {} in period {} · no roll call was taken, because its mover holds no seat",
        lapse.lapsed_period,
        lever_words(lapse.motion.bill.lever),
        names.organization(lapse.motion.mover),
        lapse.motion.moved_period
    )
}

/// The body's business: the bill waiting, the last roll call and the lapses.
pub(super) fn business(text: &mut String, page: &CountyGovernmentPage, names: Names<'_>) {
    text.push_str("\n\nTHE COMMISSION'S VOTES");
    if page.motion.is_none() && page.roll_call.is_none() && page.lapsed.is_empty() {
        text.push_str("\nNo bill has been moved.");
    }
    if let Some(motion) = &page.motion {
        let _ = write!(text, "\n{}", motion_words(motion, names));
    }
    if let Some(record) = &page.roll_call {
        let _ = write!(text, "\n{}", roll_call_words(record, names));
    }
    for lapse in &page.lapsed {
        let _ = write!(text, "\n{}", lapsed_words(lapse, names));
    }
}

/// A rule of election law by its name: the contract's rules in words, any other name as it
/// reads.
fn rule_words(rule: &str) -> String {
    match rule {
        "partisan_office" => "an office elected on party lines".into(),
        "one_partys_ticket_in_a_primary" => "one party's ticket in a primary".into(),
        "one_line_at_one_election" => "one line at one election".into(),
        "new_party_only_statewide" => "a new party only statewide".into(),
        other => other.replace('_', " "),
    }
}

/// Michigan's election law, a line for each rule with its source.
pub(super) fn election_law_lines(page: &CountyGovernmentPage) -> Vec<String> {
    page.election_law
        .iter()
        .map(|line| {
            format!(
                "{} · {} · {}",
                jurisdiction_words(line.jurisdiction),
                rule_words(&line.rule),
                line.source
            )
        })
        .collect()
}

/// The roads that are closed, a line for each with its reason.
pub(super) fn closed_road_lines(page: &CountyGovernmentPage) -> Vec<String> {
    page.closed_roads
        .iter()
        .map(|road| {
            let name = match road.road {
                ClosedRoadKind::Legislature(jurisdiction) => {
                    format!("The legislature of {}", jurisdiction_words(jurisdiction))
                }
                ClosedRoadKind::NewParty => "A new party of our own".into(),
                ClosedRoadKind::StatewideBallotInitiative => "Statewide ballot initiative".into(),
            };
            format!("{name} · CLOSED · {}", road.reason)
        })
        .collect()
}

/// Michigan's election law, each rule with its source, and the roads that are closed.
pub(super) fn election_law(text: &mut String, page: &CountyGovernmentPage) {
    text.push_str("\n\nELECTION LAW · Observed; no body of the game can write it");
    for line in election_law_lines(page) {
        let _ = write!(text, "\n{line}");
    }
    text.push_str("\n\nCLOSED ROADS");
    for line in closed_road_lines(page) {
        let _ = write!(text, "\n{line}");
    }
}

fn spending_words(text: &mut String, spending: &CountySpending) {
    let money = human_numbers::money;
    let _ = write!(text, "\n\nTurn {} · payments", spending.period);
    if spending.rows.is_empty() {
        text.push_str("\nThe county received no requests.");
    }
    let cuts = spending.rows.iter().filter(|row| row.cut_micros > 0);
    let paid = spending.rows.iter().filter(|row| row.cut_micros == 0);
    for row in cuts.chain(paid) {
        let _ = write!(
            text,
            "\n{} · asked {} · paid {} · cut {}",
            crate::household_names::plain(&row.label),
            money(row.asked_micros),
            money(row.paid_micros),
            money(row.cut_micros),
        );
    }
}

fn ledger_words(ledger: &CountyLedgerPage) -> String {
    let money = human_numbers::money;
    let mut text = format!(
        "Cash · {} · spending limit {}",
        money(ledger.cash_micros),
        money(ledger.spending_limit_micros)
    );
    match &ledger.spending {
        Some(spending) => spending_words(&mut text, spending),
        None => text.push_str("\nNo closed payments to show yet."),
    }
    text.push_str("\n\nNext turn · standing amounts");
    for line in &ledger.lines {
        let _ = write!(
            text,
            "\n{} · {}{}",
            crate::household_names::plain(&line.label),
            money(line.amount_micros),
            if line.first_class {
                " · priority spending"
            } else {
                ""
            }
        );
        super::county::office_funding(&mut text, line);
    }
    match &ledger.debt {
        Some(debt) => {
            let _ = write!(text, "\n{}", super::county_debt_ledger::lines(debt));
        }
        None => text.push_str("\nThe county keeps no debt book in this game."),
    }
    text
}

/// The county's ledger, or why it is not held.
pub(super) fn ledger(text: &mut String, page: &CountyGovernmentPage) {
    text.push_str(match page.knowledge {
        GovernmentKnowledge::Full => "\n\nTHE COUNTY'S LEDGER · FULL VIEW",
        GovernmentKnowledge::KnownOnly => "\n\nTHE COUNTY'S LEDGER",
    });
    match &page.ledger {
        Known::Held(ledger) => {
            let _ = write!(text, "\n{}", ledger_words(ledger));
        }
        Known::NotHeld(NotHeld::CountyLedger) => text.push_str(
            "\nWin a seat to see each request, payment and cut. Open County ledger for public totals.",
        ),
        Known::NotHeld(refusal) => {
            let _ = write!(text, "\nNot known: {refusal}.");
        }
    }
}
