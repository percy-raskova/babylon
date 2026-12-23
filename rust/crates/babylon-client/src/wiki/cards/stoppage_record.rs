//! Stoppage record: who stopped, and whether the employer gave way, from the committed events.
//!
//! One card over `committed_period_events`, the full observer's read (ADR340, ADR354). The
//! organization reads none of it in play: in the known-only view the card refuses, names the
//! full view and reads nothing. In the full view it lists each strike act of the calling
//! organization in the period and each event that came after one, in the words of the events
//! page outside god mode.

use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};
use babylon_persistence::ArchiveSubjectKind;
use babylon_practice_contract::{CausalEvent, EventActor, EventKind, EventPractice, PracticeId};

use super::access::{self, PeriodEventsRead};

/// The one decision question this card answers.
const QUESTION: &str = "Who stopped, and did the employer give way?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("stoppage-record");

/// The named refusal of the known-only view.
const KNOWN_ONLY: &str = "KNOWN ONLY | Who stopped at a workplace and what the employer decided is a full-view reading, and this page shows what the organization knows. The full view reads the committed events of the period.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Stoppage],
    question: QUESTION,
    render,
};

/// One typed read and one pure composition; nothing else is consulted.
fn render(request: &CardRequest) -> CardOutcome {
    outcome(request, access::period_events_read)
}

/// The card's outcome with the read as a value, so a test answers without a database. The
/// known-only view never calls `read`.
fn outcome(
    request: &CardRequest,
    read: impl FnOnce(&CardRequest) -> Result<PeriodEventsRead, CardOutcome>,
) -> CardOutcome {
    if let Some(refused) = access::full_view_only(request, KNOWN_ONLY) {
        return refused;
    }
    let Some((organization, called_period)) = request.subject.stoppage_parts() else {
        return CardOutcome::Refused("The page's subject is not a stoppage identity.".to_owned());
    };
    if request.tick < called_period {
        return CardOutcome::Missing(format!(
            "The call of this stoppage is put in period {called_period}, after the period this page reads."
        ));
    }
    match read(request) {
        Ok(period) => compose(organization, &period),
        Err(outcome) => outcome,
    }
}

/// Whether `event` is a strike act of this organization.
fn struck_by(organization: u64, event: &CausalEvent) -> bool {
    event.kind == EventKind::Act
        && event.actor == Some(EventActor::Organization(organization))
        && event.practice == Some(EventPractice::Practice(PracticeId::Strike))
}

/// Pure composition: the organization's strike acts of the period and what came after them, in
/// record order. A period with none says so.
#[must_use]
pub(crate) fn compose(organization: u64, period: &PeriodEventsRead) -> CardOutcome {
    let rows = access::event_rows(period, |event| struck_by(organization, event));
    if rows.is_empty() {
        return CardOutcome::Missing(format!(
            "The committed record of period {} holds no strike act of the organization that called this stoppage.",
            period.period
        ));
    }
    CardOutcome::Rows(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wiki::card::OrganizerKnowledge;
    use crate::wiki::cards::fixtures;
    use babylon_persistence::observer_reader::ObserverVisibility;

    fn full_request() -> CardRequest {
        CardRequest {
            visibility: ObserverVisibility::FullObserver,
            ..fixtures::stoppage_request(OrganizerKnowledge::SubjectNotHeld)
        }
    }

    #[test]
    fn the_known_view_refuses_names_the_full_view_and_reads_nothing() {
        let request = fixtures::stoppage_request(OrganizerKnowledge::SubjectNotHeld);
        let refused = outcome(&request, |_| {
            panic!("the known-only view must not read the committed events")
        });
        let CardOutcome::Refused(why) = refused else {
            panic!("the known-only view refuses");
        };
        assert!(why.contains("full view"), "{why}");
        assert_eq!(
            render(&request),
            CardOutcome::Refused(KNOWN_ONLY.to_owned())
        );
        for hidden in fixtures::HIDDEN_FROM_PLAY {
            assert!(!why.contains(hidden), "{hidden} shows in the refusal");
        }
    }

    #[test]
    fn the_full_view_lists_the_call_and_what_came_after_it() {
        let CardOutcome::Rows(rows) = outcome(&full_request(), |_| Ok(fixtures::full_period()))
        else {
            panic!("the full view composes rows");
        };
        let shown = fixtures::text(&rows);
        assert!(
            shown.contains("Workers' Collective | Strike | at Harbor Foods"),
            "{shown}"
        );
        assert!(
            shown.contains(fixtures::CASE_HEX),
            "the case City PD opened from the call came after it:\n{shown}"
        );
        assert!(
            !shown.contains(fixtures::FILE_MEMBER_HEX),
            "a detention is no part of the stoppage:\n{shown}"
        );
        assert!(
            !shown.contains('\u{b7}'),
            "the exact font has no middle dot"
        );
    }

    #[test]
    fn a_period_before_the_call_or_with_no_strike_act_is_missing() {
        let mut early = full_request();
        early.tick = 2;
        assert_eq!(
            outcome(&early, |_| panic!("no read before the call")),
            CardOutcome::Missing(
                "The call of this stoppage is put in period 3, after the period this page reads."
                    .to_owned()
            )
        );
        let mut other = full_request();
        other.subject = fixtures::subject(ArchiveSubjectKind::Stoppage, "501-3");
        assert_eq!(
            outcome(&other, |_| Ok(fixtures::full_period())),
            CardOutcome::Missing(
                "The committed record of period 3 holds no strike act of the organization that called this stoppage."
                    .to_owned()
            )
        );
    }
}
