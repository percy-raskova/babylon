//! The in-game wiki card contract (ADR352): one typed view per card.
//!
//! A card is one subject, one decision question, one typed read against an
//! existing reader capability, one pure composition function, and a citation
//! back to the committed period it read. The inventory is `registry.rs`: a new
//! card is one new file under `cards/`, its module declaration in `cards.rs`,
//! and one registry line. This contract never changes for a card.
//!
//! A page of a live kind (ADR354) has no retained Archive page. Its request also carries what
//! the organizer view the client holds says of the subject, as an owned snapshot
//! ([`OrganizerKnowledge`]), so a card of a live kind still composes from its request alone.
//! A class page's request carries the county's class hypergraph in the same way
//! ([`ClassReading`]): the client reads it once for the page, and both class cards compose
//! from that one reading.
//!
//! A card shows only what its reader returns. Empty reads say what is missing
//! and why; refused reads name the refusal; neither invents a value, a
//! default, or a zero. In play the known-only capability governs, and the
//! full observer view exists only in observer mode.

use babylon_material_circuit::{CompanyId, SiteId};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::{CountyClassGraph, ObserverVisibility};
use babylon_persistence::{ArchivePageRef, ArchiveSubjectKind};
use babylon_practice_contract::{OrganizerStrikeFund, OrganizerStrikePay};

use crate::ui::dossier_compose::{DossierSegment, Named};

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
    /// What the organizer view the client holds says of a live subject; a part of the
    /// observation's identity, so a changed view is another request.
    pub known: OrganizerKnowledge,
    /// What the client's one read of the county's class hypergraph holds for a class page in
    /// the full view; a part of the observation's identity.
    pub class_reading: ClassReading,
}

/// The class hypergraph of a class page's county at the page's committed observation, as the
/// client's one read of it left it (ADR342, ADR354).
///
/// The client holds one reading of a county's class hypergraph, which the Classes workspace
/// draws. The page takes its snapshot from that reading, so a page opened from the workspace
/// reads nothing, and a page opened elsewhere is read once and not once for each card. The
/// graph is a full-view reading: a known-only request never carries it (UI-09).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ClassReading {
    /// The page shows no class value: its subject is no class, or its view is the known-only
    /// view.
    #[default]
    NotAsked,
    /// The graph of the page's committed observation.
    Graph(Box<CountyClassGraph>),
    /// The record stores no class reading for the observation; the words say why.
    Missing(String),
    /// The read refused, in the reader's words.
    Refused(String),
}

/// What the organizer view the client holds says of a live page's subject (ADR354).
///
/// The page takes this snapshot once, from the view of the request's committed period, and
/// carries it in the request. It holds what the organization knows and nothing of the full
/// view: no case, no member of an agency's file, no method an agency holds and has not used.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OrganizerKnowledge {
    /// The subject's kind has no card that composes from the organizer view.
    #[default]
    NotAsked,
    /// The client holds no organizer view of the request's committed period.
    NoView,
    /// The organizer view of the period does not hold the subject.
    SubjectNotHeld,
    /// The organization's own record of an agency it has met.
    Agency(AgencyFacts),
    /// The organization's own record of a stoppage it called.
    Stoppage(Box<StoppageFacts>),
}

/// One method of the State's tree that an agency has used on the organization.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodUse {
    /// The method's name.
    pub name: String,
    /// The first period the agency used it on the organization.
    pub first_period: u64,
}

/// One visit of an agency on the organization's record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgencyVisit {
    /// The period the visit resolved in.
    pub period: u64,
    /// The name of the place visited.
    pub place: String,
}

/// The organization's own record of an agency: what the agency has done to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgencyFacts {
    /// The methods used on the organization, in the State tree's order.
    pub methods: Vec<MethodUse>,
    /// The visits on record, in the order the client holds them. Never empty: a visit is
    /// what discloses the agency.
    pub visits: Vec<AgencyVisit>,
    /// Each detention of a member, in the words of the detention notice, in member order;
    /// `None` where the campaign keeps no organization book.
    pub detentions: Option<Vec<String>>,
}

/// The forecast of the steps a call asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskForecast {
    /// A year of what is asked, in micros.
    pub year_of_ask_micros: i128,
    /// Whether the call wins and after how long, in the words of the strike readings.
    pub outcome: String,
}

/// The forecast of a call at the workplace where a stoppage stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoppageForecast {
    /// What a period out costs the strikers in pay, in micros.
    pub strikers_pay_micros: i128,
    /// What a period with every waged hour withheld costs the employer, in micros.
    pub lost_profit_micros: i128,
    /// The forecast of the steps asked; `None` where the forecast holds no row for them.
    pub ask: Option<AskForecast>,
}

/// The organization's own record of a stoppage it called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoppageFacts {
    /// The name of the workplace where the call stands.
    pub workplace: String,
    /// The workplace itself, by its identity.
    pub at: Named,
    /// The period the call was put.
    pub called_period: u64,
    /// What is asked, in steps of pay.
    pub asked_steps: u16,
    /// What is asked, as a share of the rate.
    pub asked_share: String,
    /// What the organization's own households are paid; present only for a call at the
    /// organization's own workplace, once the world discloses it.
    pub pay: Option<OrganizerStrikePay>,
    /// The fund behind the call; `None` where the campaign keeps none.
    pub fund: Option<OrganizerStrikeFund>,
    /// The forecast of a call there; `None` where the world disclosed none.
    pub forecast: Option<StoppageForecast>,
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

/// The committed-period citation every card carries, naming the view. Every
/// card of a page reads the page's one request, so the page paints this once,
/// under its cards. The game that is open is the only one a page can read, so its
/// code is not printed. The separator is an ASCII pipe.
#[must_use]
pub fn citation(request: &CardRequest) -> String {
    let view = match request.visibility {
        ObserverVisibility::FullObserver => "full observer view",
        ObserverVisibility::KnownPreview => "known-only view",
    };
    format!("{view} | committed period {}", request.tick)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    /// The business page ships with these cards, in this order (ADR352).
    const WORKPLACE_CARDS: [&str; 15] = [
        "business-identity",
        "business-balance-sheet",
        "business-income",
        "business-cash-flow",
        "business-accounts",
        "business-bills",
        "business-sites",
        "business-stock",
        "business-cover",
        "business-staff",
        "business-hours",
        "business-money-use",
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
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
        }
    }

    /// The pages of the live kinds ship with these cards, in this order (ADR354).
    const LIVE_CARDS: [(ArchiveSubjectKind, [&str; 2]); 3] = [
        (ArchiveSubjectKind::Agency, ["agency-record", "agency-acts"]),
        (
            ArchiveSubjectKind::Stoppage,
            ["stoppage-call", "stoppage-record"],
        ),
        (ArchiveSubjectKind::Class, ["class-standing", "class-ties"]),
    ];

    #[test]
    fn live_pages_ship_their_registry_cards_in_order() {
        for (kind, cards) in LIVE_CARDS {
            assert!(!kind.retained(), "{kind:?} is a live kind");
            let kinds: Vec<&str> = cards_for(kind).map(|spec| spec.kind.as_str()).collect();
            assert_eq!(kinds, cards, "{kind:?}");
        }
    }

    #[test]
    fn no_card_serves_a_live_kind_and_a_retained_kind_together() {
        for spec in crate::wiki::registry::WIKI_CARDS {
            let live = spec
                .page_kinds
                .iter()
                .filter(|kind| !kind.retained())
                .count();
            assert!(
                live == 0 || live == spec.page_kinds.len(),
                "{} mixes a live page with a retained page",
                spec.kind.as_str()
            );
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
        for kind in ArchiveSubjectKind::ALL {
            for spec in cards_for(kind) {
                assert!(spec.serves(kind));
            }
        }
    }

    #[test]
    fn citation_names_the_view_and_the_committed_period_and_no_code() {
        let text = citation(&request());
        assert_eq!(text, "full observer view | committed period 3");
        let known = CardRequest {
            visibility: ObserverVisibility::KnownPreview,
            ..request()
        };
        assert!(citation(&known).starts_with("known-only view | committed"));
    }
}
