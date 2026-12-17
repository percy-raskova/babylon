//! Why work changed in this county at the committed period.
//!
//! One card over the committed production snapshot (ADR343, criterion 5): who let people go and why, and who
//! went short of what, as the reading in `production_observation::work_change` writes it. A period that
//! publishes no production says so; the card never invents a figure.

use babylon_persistence::production_observation::WorkChangeScope;
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "Why did work in this county change at the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("county-work-change");

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::County],
    question: QUESTION,
    render,
};

/// The county's reading: its own workplaces and households.
fn render(request: &CardRequest) -> CardOutcome {
    access::work_change_read(request, WorkChangeScope::County(request.subject.id()))
}
