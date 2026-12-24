//! Agency acts: what this agency decided in the committed period, from the committed events.
//!
//! One card over `committed_period_events`, the full observer's read (ADR340, ADR354). The
//! organization reads none of it in play: in the known-only view the card refuses, names the
//! full view and reads nothing. In the full view it lists each act of the agency in the period
//! and each event that came after one, in the words of the events page outside god mode: who
//! did what after what and what it cost, and never a decision's body.

use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};
use babylon_persistence::ArchiveSubjectKind;
use babylon_practice_contract::{CausalEvent, EventActor, EventKind};

use super::access::{self, PeriodEventsRead};

/// The one decision question this card answers.
const QUESTION: &str = "What did this agency decide this period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("agency-acts");

/// The named refusal of the known-only view.
const KNOWN_ONLY: &str = "KNOWN ONLY | What an agency decides is a full-view reading, and this page shows what the organization knows. The full view reads the committed events of the period.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Agency],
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
    let Ok(agency) = request.subject.id().parse::<u64>() else {
        return CardOutcome::Refused("The page's subject is not an agency identity.".to_owned());
    };
    match read(request) {
        Ok(period) => compose(agency, &period),
        Err(outcome) => outcome,
    }
}

/// Whether `event` is an act this agency decided.
fn decided_by(agency: u64, event: &CausalEvent) -> bool {
    event.kind == EventKind::Act && event.actor == Some(EventActor::StateApparatus(agency))
}

/// Pure composition: the agency's acts of the period and what came after them, in record
/// order. A period with no act of the agency says so.
#[must_use]
pub(crate) fn compose(agency: u64, period: &PeriodEventsRead) -> CardOutcome {
    let rows = access::event_rows(period, |event| decided_by(agency, event));
    if rows.is_empty() {
        return CardOutcome::Missing(format!(
            "The committed record of period {} holds no act of this agency.",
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
            ..fixtures::agency_request(fixtures::known_agency())
        }
    }

    #[test]
    fn the_known_view_refuses_names_the_full_view_and_reads_nothing() {
        let request = fixtures::agency_request(fixtures::known_agency());
        let refused = outcome(&request, |_| {
            panic!("the known-only view must not read the committed events")
        });
        let CardOutcome::Refused(why) = refused else {
            panic!("the known-only view refuses");
        };
        assert!(why.contains("full view"), "{why}");
        for hidden in fixtures::HIDDEN_FROM_PLAY {
            assert!(!why.contains(hidden), "{hidden} shows in the refusal");
        }
    }

    #[test]
    fn the_full_view_lists_the_acts_of_this_agency_and_what_came_after() {
        let CardOutcome::Rows(rows) = outcome(&full_request(), |_| Ok(fixtures::full_period()))
        else {
            panic!("the full view composes rows");
        };
        let shown = fixtures::text(&rows);
        // The fixture's values are visible here, so their absence in play is a real test.
        for seeded in fixtures::HIDDEN_FROM_PLAY {
            assert!(shown.contains(seeded), "{seeded} is not in:\n{shown}");
        }
        for code in [fixtures::CASE_HEX, fixtures::FILE_MEMBER_HEX] {
            assert!(!shown.contains(code), "a page shows no code:\n{shown}");
        }
        assert!(
            shown.contains(
                "Act | City PD | acts by a line of doctrine | to a member of Workers' Collective"
            ),
            "the acts are the agency's own, by name and target:\n{shown}"
        );
        assert!(
            !shown.contains("State apparatus 77"),
            "another apparatus has its own page:\n{shown}"
        );
        assert!(
            !shown.contains(fixtures::FILE_BODY_MARK),
            "a decision's body is never shown:\n{shown}"
        );
        assert!(
            !shown.contains('\u{b7}'),
            "the exact font has no middle dot"
        );
    }

    #[test]
    fn a_period_with_no_act_of_the_agency_is_missing() {
        let mut request = full_request();
        request.subject = fixtures::subject(ArchiveSubjectKind::Agency, "501");
        assert_eq!(
            outcome(&request, |_| Ok(fixtures::full_period())),
            CardOutcome::Missing(
                "The committed record of period 3 holds no act of this agency.".to_owned()
            )
        );
    }

    #[test]
    fn a_refused_read_is_named_and_never_becomes_content() {
        let refused = CardOutcome::Refused("the committed observer refused this read".to_owned());
        assert_eq!(outcome(&full_request(), |_| Err(refused.clone())), refused);
    }

    #[test]
    fn the_known_view_refuses_whatever_the_request_knows() {
        for known in [
            OrganizerKnowledge::NoView,
            OrganizerKnowledge::SubjectNotHeld,
            fixtures::known_agency(),
        ] {
            let request = fixtures::agency_request(known);
            assert_eq!(
                render(&request),
                CardOutcome::Refused(KNOWN_ONLY.to_owned()),
                "the real render refuses before it opens a reader"
            );
        }
    }
}
