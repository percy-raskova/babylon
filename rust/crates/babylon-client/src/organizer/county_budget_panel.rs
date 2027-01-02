//! The county's yearly vote as its event page shows it (ADR331 G8, G15): each first-class row, what it was set a turn
//! until now and what it is set for the coming year, and when the next vote comes.
//!
//! This module is pure: it reads no resource and no database.

use std::cmp::Ordering;
use std::fmt::Write as _;

use babylon_practice_contract::{
    CountyBudgetRow, CountyBudgetVote, DecisionKind, EventDecision, COUNTY_BUDGET_RULE,
};

use crate::human_numbers;

/// The panel of a county's vote, or `None` for another kind or a body of another form.
pub(super) fn panel(decision: &EventDecision) -> Option<String> {
    if decision.kind != DecisionKind::CountyBudgetVote {
        return None;
    }
    serde_json::from_slice::<CountyBudgetVote>(&decision.body_json)
        .ok()
        .map(|vote| words(&vote))
}

/// What a row is set for the year, beside what it was: "$8 a turn, $1 more".
fn row_words(row: &CountyBudgetRow) -> String {
    let money = human_numbers::money;
    let change = row.after_micros.saturating_sub(row.before_micros);
    let beside = match change.cmp(&0) {
        Ordering::Greater => format!("{} more", money(change)),
        Ordering::Less => format!("{} less", money(change.saturating_neg())),
        Ordering::Equal => "the same as last year".into(),
    };
    format!(
        "{} · {} a turn, {beside}",
        crate::household_names::plain(&row.label),
        money(row.after_micros)
    )
}

fn words(vote: &CountyBudgetVote) -> String {
    let mut text = String::from("\n    THE COUNTY'S BUDGET FOR THE YEAR");
    for row in &vote.rows {
        let _ = write!(text, "\n    {}", row_words(row));
    }
    let _ = write!(
        text,
        "\n    {COUNTY_BUDGET_RULE}\n    The next vote is at the end of turn {}.",
        vote.next_vote
    );
    text
}

#[cfg(test)]
mod tests {
    use super::panel;
    use crate::navigation::GodMode;
    use crate::organizer::event_page::{self, PeriodRecord};
    use babylon_persistence::CampaignNames;
    use babylon_practice_contract::{
        CountyBudgetRow, CountyBudgetVote, DecisionKind, EventDecision,
    };

    fn row(label: &str, before: i128, after: i128) -> CountyBudgetRow {
        CountyBudgetRow {
            label: label.into(),
            before_micros: before * 1_000_000,
            after_micros: after * 1_000_000,
        }
    }

    #[test]
    fn the_vote_says_what_each_office_gets_and_how_that_changed() {
        let vote = CountyBudgetVote {
            period: 13,
            next_vote: 26,
            rows: vec![
                row("Municipal offices", 500, 620),
                row("City PD's force", 300, 300),
                row("County hospital", 90, 40),
            ],
        };
        let decision =
            EventDecision::from_body(vote.digest(), DecisionKind::CountyBudgetVote, &vote)
                .expect("a body");
        let text = panel(&decision).expect("a panel");
        for line in [
            "Municipal offices · $620.00 a turn, $120.00 more",
            "City PD's force · $300.00 a turn, the same as last year",
            "County hospital · $40.00 a turn, $50.00 less",
            "The next vote is at the end of turn 26.",
        ] {
            assert!(text.contains(line), "{line}\n{text}");
        }
    }

    #[test]
    fn a_voted_budget_is_a_public_record_so_its_rows_open_to_everybody() {
        let vote = CountyBudgetVote {
            period: 13,
            next_vote: 26,
            rows: vec![row("Municipal offices", 500, 620)],
        };
        let event = babylon_practice_contract::county_budget_event(&vote, 4, 0).expect("an act");
        let decision =
            EventDecision::from_body(vote.digest(), DecisionKind::CountyBudgetVote, &vote)
                .expect("a body");
        for god_mode in [GodMode::Off, GodMode::On] {
            let record = PeriodRecord {
                period: 13,
                events: std::slice::from_ref(&event),
                decisions: std::slice::from_ref(&decision),
                names: &CampaignNames::default(),
            };
            let page = event_page::page(&record, None, god_mode);
            for words in ["votes its budget for the year", "$120.00 more"] {
                assert!(page.contains(words), "{words}\n{page}");
            }
        }
    }

    #[test]
    fn another_decision_or_a_body_it_cannot_read_has_no_vote() {
        let other = EventDecision {
            digest: [1; 32],
            kind: DecisionKind::CountyDebtDecision,
            body_json: b"{}".to_vec(),
        };
        assert_eq!(panel(&other), None);
        let unread = EventDecision {
            kind: DecisionKind::CountyBudgetVote,
            ..other
        };
        assert_eq!(panel(&unread), None);
    }
}
