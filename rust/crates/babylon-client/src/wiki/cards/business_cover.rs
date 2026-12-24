//! How long this workplace runs on what it holds, and how long its customers run without it.
//!
//! One card over the committed production snapshot (ADR460): the supply that runs out first, the finished
//! goods held, and what the workplaces that can buy here hold, as the reading in
//! `production_observation::stock_cover` writes it. A workplace that planned nothing says so; the card
//! never invents a figure.

use babylon_persistence::observer_reader::ObserverEconomySnapshot;
use babylon_persistence::production_observation;
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "If work stops here, how long until its customers run short?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-cover");

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Workplace],
    question: QUESTION,
    render,
};

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line where no stock can be set against a period's use.
const NO_READING: &str =
    "This view shows no stock here to set against a period's use at the committed period.";

/// One typed read and one pure composition; nothing else is consulted.
fn render(request: &CardRequest) -> CardOutcome {
    let Some(site) = request.workplace_site else {
        return CardOutcome::Missing(NO_BOUND_SITE.to_owned());
    };
    let reader = match access::economy_reader(request.visibility) {
        Ok(reader) => reader,
        Err(error) => return CardOutcome::Refused(error.to_string()),
    };
    match reader.snapshot(request.campaign, request.tick) {
        Ok(snapshot) => outcome(
            &snapshot,
            request,
            &crate::dossier::hex_bytes(site.as_bytes()),
        ),
        Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

/// The reading of a snapshot already in hand: refused when it is not the page's committed observation.
fn outcome(snapshot: &ObserverEconomySnapshot, request: &CardRequest, site: &str) -> CardOutcome {
    if let Some(drift) = access::snapshot_drift(snapshot, request) {
        return CardOutcome::Refused(drift);
    }
    let lines = snapshot
        .production
        .as_ref()
        .map_or_else(Vec::new, |production| {
            production_observation::stock_cover_lines(production, site)
        });
    if lines.is_empty() {
        CardOutcome::Missing(NO_READING.to_owned())
    } else {
        CardOutcome::Rows(access::work_change_rows(&lines))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wiki::card::{ClassReading, OrganizerKnowledge};
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::ArchivePageRef;
    use uuid::Uuid;

    #[test]
    fn a_workplace_with_no_bound_site_says_what_is_missing_before_any_read() {
        let request = CardRequest {
            campaign: CampaignId::from_uuid(Uuid::nil()),
            subject: ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, "7".to_owned())
                .expect("the authored fixture satisfies the constructor invariants"),
            tick: 3,
            foundation: [0xab; 32],
            tick_hash: Some([0xcd; 32]),
            visibility: ObserverVisibility::FullObserver,
            workplace_site: None,
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
        };
        assert_eq!(
            render(&request),
            CardOutcome::Missing(NO_BOUND_SITE.to_owned())
        );
    }
}
