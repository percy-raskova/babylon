//! The in-game wiki card contract (ADR352): one typed view per card.
//!
//! A card is one subject, one decision question, one typed read against an
//! existing reader capability, one pure composition function, and a citation
//! back to the committed period it read. The inventory is `registry.rs`: a new
//! card is one new file under `cards/`, its module declaration in `cards.rs`,
//! and one registry line. This contract never changes for a card.
//!
//! A card shows only what its reader returns. Empty reads say what is missing
//! and why; refused reads name the refusal; neither invents a value, a
//! default, or a zero. In play the known-only capability governs, and the
//! full observer view exists only in observer mode.

use babylon_material_circuit::{CompanyId, SiteId};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::ObserverVisibility;
use babylon_persistence::{ArchivePageRef, ArchiveSubjectKind};

use crate::ui::dossier_compose::DossierSegment;

/// Stable identity of one card kind, spelled once in the card's own file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CardKindId(&'static str);

impl CardKindId {
    /// Bind one authored kind spelling.
    #[must_use]
    pub const fn new(kind: &'static str) -> Self {
        Self(kind)
    }

    /// The registry spelling of this kind.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        self.0
    }
}

/// One exact committed observation, shared by every card on a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardRequest {
    /// The campaign whose committed period is read.
    pub campaign: CampaignId,
    /// The Archive subject this page is about.
    pub subject: ArchivePageRef,
    /// The committed period the page is reading; zero is the foundation.
    pub tick: u64,
    /// Foundation digest bound to the installed observation.
    pub foundation: [u8; 32],
    /// Committed tick identity, absent only at the foundation.
    pub tick_hash: Option<[u8; 32]>,
    /// The capability this page is showing; every card must honor it.
    pub visibility: ObserverVisibility,
    /// The workplace subject's economy site, resolved once by the page from
    /// reader-returned data; absent when no site is bound at this period.
    pub workplace_site: Option<SiteId>,
    /// The bound site's owning company, resolved off-thread from the
    /// published opening report's member rows; absent when the site is
    /// unbound, unowned, or claimed ambiguously, so no card guesses one.
    pub workplace_company: Option<CompanyId>,
}

/// What one card produced, without any invented content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardOutcome {
    /// Rendered rows in the card's composition order.
    Rows(Vec<Vec<DossierSegment>>),
    /// The read honestly returned nothing; the reason says what is missing.
    Missing(String),
    /// The read refused; the reason names the typed refusal shown to the
    /// player.
    Refused(String),
}

/// One card's complete declaration: identity, audience, question, and its
/// monomorphic read-and-compose function.
#[derive(Clone, Copy)]
pub struct CardSpec {
    /// Stable card kind identity.
    pub kind: CardKindId,
    /// Page kinds this card serves; the page shows only cards that declare it.
    pub page_kinds: &'static [ArchiveSubjectKind],
    /// The one decision question this card answers.
    pub question: &'static str,
    /// One typed read against an existing reader, composed to rows.
    pub render: fn(&CardRequest) -> CardOutcome,
}

impl CardSpec {
    /// Whether this card appears on a page of this subject kind.
    #[must_use]
    pub fn serves(&self, kind: ArchiveSubjectKind) -> bool {
        self.page_kinds.contains(&kind)
    }
}

/// The cards one page kind shows, in registry order.
pub fn cards_for(kind: ArchiveSubjectKind) -> impl Iterator<Item = &'static CardSpec> {
    crate::wiki::registry::WIKI_CARDS
        .iter()
        .filter(move |spec| spec.serves(kind))
}

/// The committed-period citation every card carries, naming the view. The
/// separators are ASCII pipes: card rows render in the exact-role font,
/// which does not carry the middle-dot glyph.
#[must_use]
pub fn citation(request: &CardRequest) -> String {
    let view = match request.visibility {
        ObserverVisibility::FullObserver => "full observer view",
        ObserverVisibility::KnownPreview => "known-only view",
    };
    format!(
        "{view} | campaign {} | committed period {}",
        request.campaign.as_uuid(),
        request.tick
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    /// The business page ships with these cards, in this order (ADR352).
    const WORKPLACE_CARDS: [&str; 12] = [
        "business-identity",
        "business-balance-sheet",
        "business-income",
        "business-cash-flow",
        "business-accounts",
        "business-sites",
        "business-stock",
        "business-staff",
        "business-hours",
        "business-money-flows",
        "business-procurement",
        "business-work-change",
    ];

    fn request() -> CardRequest {
        CardRequest {
            campaign: CampaignId::from_uuid(Uuid::nil()),
            subject: ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, "7".to_owned())
                .expect("the authored fixture satisfies the constructor invariants"),
            tick: 3,
            foundation: [0xab; 32],
            tick_hash: Some([0xcd; 32]),
            visibility: ObserverVisibility::FullObserver,
            workplace_site: Some(SiteId::from_bytes([4; 32])),
            workplace_company: None,
        }
    }

    #[test]
    fn workplace_pages_ship_their_registry_cards_in_order() {
        let kinds: Vec<&str> = cards_for(ArchiveSubjectKind::Workplace)
            .map(|spec| spec.kind.as_str())
            .collect();
        assert_eq!(kinds, WORKPLACE_CARDS);
    }

    /// The organization page ships with these cards, in this order.
    const ORGANIZATION_CARDS: [&str; 1] = ["organization-report"];

    #[test]
    fn organization_pages_ship_their_registry_cards_in_order() {
        let kinds: Vec<&str> = cards_for(ArchiveSubjectKind::Organization)
            .map(|spec| spec.kind.as_str())
            .collect();
        assert_eq!(kinds, ORGANIZATION_CARDS);
    }

    #[test]
    fn every_card_kind_is_unique_and_spelled() {
        let mut kinds: Vec<CardKindId> = crate::wiki::registry::WIKI_CARDS
            .iter()
            .map(|spec| spec.kind)
            .collect();
        kinds.sort();
        assert!(
            kinds.windows(2).all(|pair| pair[0] != pair[1]),
            "duplicate card kinds in the registry"
        );
        assert!(kinds.iter().all(|kind| !kind.as_str().trim().is_empty()));
    }

    #[test]
    fn every_card_answers_exactly_one_decision_question() {
        for spec in crate::wiki::registry::WIKI_CARDS {
            assert_ne!(spec.question.trim(), "");
            assert!(
                spec.question.ends_with('?'),
                "{} does not ask a question",
                spec.kind.as_str()
            );
        }
    }

    #[test]
    fn every_card_serves_at_least_one_page_kind() {
        for spec in crate::wiki::registry::WIKI_CARDS {
            assert!(
                !spec.page_kinds.is_empty(),
                "{} serves no page kind",
                spec.kind.as_str()
            );
        }
    }

    #[test]
    fn cards_for_only_returns_cards_that_declare_the_page_kind() {
        for kind in [
            ArchiveSubjectKind::County,
            ArchiveSubjectKind::Place,
            ArchiveSubjectKind::Organization,
            ArchiveSubjectKind::Workplace,
        ] {
            for spec in cards_for(kind) {
                assert!(spec.serves(kind));
            }
        }
    }

    #[test]
    fn citation_names_the_view_campaign_and_committed_period() {
        let text = citation(&request());
        assert_eq!(
            text,
            format!(
                "full observer view | campaign {} | committed period 3",
                Uuid::nil()
            )
        );
        let known = CardRequest {
            visibility: ObserverVisibility::KnownPreview,
            ..request()
        };
        assert!(citation(&known).starts_with("known-only view | campaign"));
    }
}
