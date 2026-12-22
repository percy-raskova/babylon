//! The typed panels of the county's government on a god-mode event page (ADR364; elections and
//! government design L.3: every count and roll call opens on its rows).
//!
//! Five decision bodies have a panel: a count, the primary's or the general's, opens on each seat's
//! totals and every household row; the incumbents' filing on each candidacy; a roll call on each
//! seat's vote; a row of law in its first period on what it sets and where it comes from; and a
//! lapsed motion on why it lapsed. A body that does not parse keeps the event page's generic list
//! of its fields.
//!
//! This module is pure: it reads no resource and no database.
use super::government_words::{self as words, Names};
use babylon_persistence::national_economy::government::{ContestPage, ContestTotals, Known};
use babylon_practice_contract::{
    CountyCount, CountyLapsedMotion, CountyPrimary, CountyRollCall, DecisionKind, EventDecision,
    IncumbentsFiling, LawRow, SeatCount,
};
use std::fmt::Write as _;

/// A page of the event record names organizations by their numbers only.
const NAMES: Names<'static> = Names {
    ours: None,
    holds_body: None,
    county: None,
};

/// The panel of a county government's `decision`, each line indented as a field of a body is, or
/// `None` for another kind or a body that does not parse.
pub(super) fn panel(decision: &EventDecision) -> Option<String> {
    let text = match decision.kind {
        DecisionKind::CountyElection => election(&decision.body_json)?,
        DecisionKind::CountyFiling => {
            let filing: IncumbentsFiling = serde_json::from_slice(&decision.body_json).ok()?;
            let mut text = format!(
                "THE INCUMBENTS' FILING · period {} · against the seats another organization holds",
                filing.period
            );
            for candidacy in &filing.candidacies {
                let _ = write!(text, "\n{}", words::candidacy_words(candidacy, NAMES));
            }
            text
        }
        DecisionKind::CountyRollCall => {
            let record: CountyRollCall = serde_json::from_slice(&decision.body_json).ok()?;
            format!("THE ROLL CALL\n{}", words::roll_call_words(&record, NAMES))
        }
        DecisionKind::CountyLaw => {
            let row: LawRow = serde_json::from_slice(&decision.body_json).ok()?;
            format!(
                "THE ROW OF LAW · {} · {} · {} · in force from period {}",
                words::jurisdiction_words(row.jurisdiction),
                words::lever_words(row.lever),
                words::value_words(&row.value),
                row.effective.from
            )
        }
        DecisionKind::CountyMotionLapsed => {
            let lapse: CountyLapsedMotion = serde_json::from_slice(&decision.body_json).ok()?;
            format!("THE LAPSE\n{}", words::lapsed_words(&lapse, NAMES))
        }
        _ => return None,
    };
    Some(indented(&text))
}

/// Each line of `text` as a field of a body is indented.
fn indented(text: &str) -> String {
    text.lines().fold(String::new(), |mut out, line| {
        let _ = write!(out, "\n    {line}");
        out
    })
}

/// A seat's count as a page holds it in the full view: its totals and every row.
fn whole(count: &SeatCount) -> ContestPage {
    ContestPage {
        seat: count.seat,
        primary: count.primary,
        holder: count.holder,
        standing: count.standing,
        totals: Known::Held(ContestTotals {
            slates: count.slates.clone(),
            winner: count.winner,
        }),
        rows: count.rows.iter().copied().map(Known::Held).collect(),
    }
}

/// A count of the county's election: the primary's, with its nominees, or the general's, with the
/// seats taken without a count.
fn election(body: &[u8]) -> Option<String> {
    if let Ok(primary) = serde_json::from_slice::<CountyPrimary>(body) {
        let mut text = format!(
            "THE PRIMARY OF {} · counted in period {} · news in period {}",
            primary.election_year, primary.counted_period, primary.news_period
        );
        for count in &primary.count.count.seats {
            words::contest(&mut text, &whole(count), NAMES);
        }
        for nominee in &primary.count.nominees {
            let _ = write!(
                text,
                "\nNominee · seat {} · on {} · {}",
                nominee.seat,
                words::line_words(Some(nominee.line)),
                NAMES.organization(nominee.organization)
            );
        }
        return Some(text);
    }
    let count: CountyCount = serde_json::from_slice(body).ok()?;
    let mut text = format!(
        "THE GENERAL ELECTION OF {} · counted in period {} · seated in period {}",
        count.election_year, count.counted_period, count.seated_period
    );
    for seat in &count.count.seats {
        words::contest(&mut text, &whole(seat), NAMES);
    }
    for seat in &count.unopposed {
        let _ = write!(
            text,
            "\nSeat {} · taken without a count by {} on {}",
            seat.seat,
            NAMES.organization(seat.organization),
            words::line_words(seat.line)
        );
    }
    Some(text)
}

#[cfg(test)]
#[path = "county_government_panel_tests.rs"]
mod tests;
