//! Why work changed at this workplace at the committed period.
//!
//! One card over the committed production snapshot (ADR343, criterion 5): who let people go and why, and who
//! went short of what, as the reading in `production_observation::work_change` writes it. A period that
//! publishes no production says so; the card never invents a figure.

use babylon_persistence::production_observation::WorkChangeScope;
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "Why did work at this workplace change at the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-work-change");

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

/// The workplace's reading: its own people and the causes that acted on it.
fn render(request: &CardRequest) -> CardOutcome {
    let Some(site) = request.workplace_site else {
        return CardOutcome::Missing(NO_BOUND_SITE.to_owned());
    };
    let site_id = crate::dossier::hex_bytes(site.as_bytes());
    access::work_change_read(request, WorkChangeScope::Workplace(&site_id))
}
