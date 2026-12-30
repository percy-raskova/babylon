//! Contracts for the surfaces composed by the durable campaign observer.
//!
//! Observation and administrative presentation cannot satisfy a gameplay gate.
//! The county dossier declares the decision loop, but its Investigate action
//! stays visibly unavailable until Gate 5. `DeclaredSurface` binds rendered
//! entities to this manifest so the production composition is checked directly.

use bevy::prelude::Component;
use fmt::Formatter;
use fmt::Result as FmtResult;
use std::fmt;

/// Stable identifiers for the visible surfaces in the production client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceId {
    TitleLockup,
    CountyDossier,
    ObserverShell,
    ObserverProduction,
    OrganizerWorkspace,
    ArchiveWiki,
    /// The class hypergraph of one county (ADR342), in the Classes workspace.
    ClassHypergraph,
    /// The money and the work of the whole country, on two maps over each other.
    Circulation,
    /// What every company's shares sell for, on its page and on the strip under the top bar.
    Market,
    /// The small test economy's own scene, opened by `--small-world`.
    SmallWorld,
}

impl SurfaceId {
    /// Complete closed set used by the manifest-exhaustiveness sentinel.
    pub const ALL: [Self; 10] = [
        Self::TitleLockup,
        Self::CountyDossier,
        Self::ObserverShell,
        Self::ObserverProduction,
        Self::OrganizerWorkspace,
        Self::ArchiveWiki,
        Self::ClassHypergraph,
        Self::Circulation,
        Self::Market,
        Self::SmallWorld,
    ];
}

impl fmt::Display for SurfaceId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        formatter.write_str(match self {
            Self::TitleLockup => "title-lockup",
            Self::CountyDossier => "county-dossier",
            Self::ObserverShell => "observer-shell",
            Self::ObserverProduction => "observer-production",
            Self::OrganizerWorkspace => "organizer-workspace",
            Self::ArchiveWiki => "archive-wiki",
            Self::ClassHypergraph => "class-hypergraph",
            Self::Circulation => "circulation",
            Self::Market => "market",
            Self::SmallWorld => "small-world",
        })
    }
}

/// Whether a surface is player-decision gameplay, semantic reference, or an
/// administrative/debug instrument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionSurfaceRole {
    Gameplay,
    /// G4 observation and diagnosis; never certifies G5 player agency.
    Observer,
    ArchiveReference,
    AdminDebug,
}

/// Whether one surface action can be taken now, or is declared-but-sealed
/// with the honest reason shown to the player (ADR249 R9: Investigate appears
/// in the dossier's actions slot visibly unavailable until Gate 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionAvailability {
    /// The action can be taken on this surface today.
    Available,
    /// The action is declared but sealed; the carried reason is the
    /// player-facing honesty line.
    Unavailable(&'static str),
}

/// One player-facing action slot on a decision surface, with its typed
/// availability. The slot stays visible even while sealed: a declared,
/// honestly-unavailable action is presentation; an absent action slot is a
/// hole in the decision loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceAction {
    name: &'static str,
    availability: ActionAvailability,
}

impl SurfaceAction {
    /// Declare one actionable verb.
    #[must_use]
    pub const fn available(name: &'static str) -> Self {
        Self {
            name,
            availability: ActionAvailability::Available,
        }
    }

    /// Declare one sealed verb with its honest player-facing reason.
    #[must_use]
    pub const fn unavailable(name: &'static str, reason: &'static str) -> Self {
        Self {
            name,
            availability: ActionAvailability::Unavailable(reason),
        }
    }

    /// Borrow the stable verb name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Return the typed availability.
    #[must_use]
    pub const fn availability(&self) -> ActionAvailability {
        self.availability
    }

    /// Return whether the verb can be taken today.
    #[must_use]
    pub const fn is_available(&self) -> bool {
        matches!(self.availability, ActionAvailability::Available)
    }
}

/// One complete declaration of what a surface shows and what player loop it
/// closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecisionSurfaceContract {
    pub id: SurfaceId,
    pub role: DecisionSurfaceRole,
    pub decision_question: Option<&'static str>,
    pub visible_signals: &'static [&'static str],
    pub visible_uncertainty: &'static [&'static str],
    pub fog_requirements: &'static [&'static str],
    pub actions: &'static [SurfaceAction],
    pub expected_receipts: &'static [&'static str],
    pub archive_subjects: &'static [&'static str],
    pub admin_debug_exempt: bool,
}

/// A structurally incomplete or contradictory decision-surface declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionSurfaceContractError {
    AdminExemptionMismatch,
    MissingDecisionQuestion,
    MissingVisibleSignals,
    MissingVisibleUncertainty,
    MissingFogRequirements,
    MissingActions,
    MissingExpectedReceipts,
    MissingArchiveSubjects,
}

impl fmt::Display for DecisionSurfaceContractError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        formatter.write_str(match self {
            Self::AdminExemptionMismatch => {
                "admin_debug_exempt must be true exactly for AdminDebug surfaces"
            }
            Self::MissingDecisionQuestion => "gameplay surface has no decision question",
            Self::MissingVisibleSignals => "gameplay surface has no visible signals",
            Self::MissingVisibleUncertainty => "gameplay surface has no visible uncertainty",
            Self::MissingFogRequirements => "gameplay surface has no fog requirements",
            Self::MissingActions => "gameplay surface declares no actions",
            Self::MissingExpectedReceipts => "gameplay surface has no expected receipts",
            Self::MissingArchiveSubjects => "gameplay surface has no Archive subjects",
        })
    }
}

impl std::error::Error for DecisionSurfaceContractError {}

fn has_only_declared_entries(entries: &[&str]) -> bool {
    !entries.is_empty() && entries.iter().all(|entry| !entry.trim().is_empty())
}

fn declares_actions(actions: &[SurfaceAction]) -> bool {
    !actions.is_empty()
        && actions
            .iter()
            .all(|action| !action.name().trim().is_empty())
}

impl DecisionSurfaceContract {
    /// Checks the structural requirements of the declared role.
    ///
    /// Administrative and Archive/reference surfaces may describe signals,
    /// but only gameplay surfaces must close every part of the player decision
    /// loop. The exemption flag is deliberately redundant with the role: that
    /// makes an exemption explicit in every manifest row and lets validation
    /// reject contradictory declarations.
    ///
    /// # Errors
    ///
    /// Returns the first missing gameplay field or an exemption/role
    /// contradiction.
    pub fn validate(&self) -> Result<(), DecisionSurfaceContractError> {
        if self.admin_debug_exempt != (self.role == DecisionSurfaceRole::AdminDebug) {
            return Err(DecisionSurfaceContractError::AdminExemptionMismatch);
        }
        if !matches!(
            self.role,
            DecisionSurfaceRole::Gameplay | DecisionSurfaceRole::Observer
        ) {
            return Ok(());
        }
        if self
            .decision_question
            .is_none_or(|question| question.trim().is_empty())
        {
            return Err(DecisionSurfaceContractError::MissingDecisionQuestion);
        }
        if !has_only_declared_entries(self.visible_signals) {
            return Err(DecisionSurfaceContractError::MissingVisibleSignals);
        }
        if !has_only_declared_entries(self.visible_uncertainty) {
            return Err(DecisionSurfaceContractError::MissingVisibleUncertainty);
        }
        if !has_only_declared_entries(self.fog_requirements) {
            return Err(DecisionSurfaceContractError::MissingFogRequirements);
        }
        if !declares_actions(self.actions) {
            return Err(DecisionSurfaceContractError::MissingActions);
        }
        if !has_only_declared_entries(self.expected_receipts) {
            return Err(DecisionSurfaceContractError::MissingExpectedReceipts);
        }
        if !has_only_declared_entries(self.archive_subjects) {
            return Err(DecisionSurfaceContractError::MissingArchiveSubjects);
        }
        Ok(())
    }

    /// Returns true only for a valid, non-exempt gameplay declaration with at
    /// least one action the player can actually take today. A surface whose
    /// every action is declared-but-sealed renders a decision question it
    /// cannot answer; it stays outside every gameplay gate (ADR249 R9) — the
    /// dossier card is exactly that surface until Gate 5 enables Investigate.
    #[must_use]
    pub fn satisfies_gameplay_gate(&self) -> bool {
        self.role == DecisionSurfaceRole::Gameplay
            && !self.admin_debug_exempt
            && self.validate().is_ok()
            && self.actions.iter().any(SurfaceAction::is_available)
    }
}

/// ECS marker connecting a rendered entity to its manifest row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeclaredSurface {
    pub id: SurfaceId,
}

impl DeclaredSurface {
    #[must_use]
    pub const fn new(id: SurfaceId) -> Self {
        Self { id }
    }
}

const NONE: &[&str] = &[];
const NO_ACTIONS: &[SurfaceAction] = &[];
const UNFOGGED_ADMIN: &[&str] = &["unfogged material truth; no player knowledge state"];

const fn admin_surface(
    id: SurfaceId,
    visible_signals: &'static [&'static str],
    visible_uncertainty: &'static [&'static str],
) -> DecisionSurfaceContract {
    DecisionSurfaceContract {
        id,
        role: DecisionSurfaceRole::AdminDebug,
        decision_question: None,
        visible_signals,
        visible_uncertainty,
        fog_requirements: UNFOGGED_ADMIN,
        actions: NO_ACTIONS,
        expected_receipts: NONE,
        archive_subjects: NONE,
        admin_debug_exempt: true,
    }
}

const SMALL_WORLD_SIGNALS: &[&str] = &[
    "the test economy's workplaces, household groups and sets",
    "the work, goods and payments of the period shown",
    "the shocks struck and when",
];
const SMALL_WORLD_UNCERTAINTY: &[&str] =
    &["the hours of goods from the opening stock were never measured"];

/// The Investigate action's honest unavailability reason. Spelled identically
/// in `ui::dossier_compose::INVESTIGATE_UNAVAILABLE_REASON` (the R6
/// placeholder seal); the contract test pins both spellings to each other so
/// the manifest and the rendered card cannot drift.
const INVESTIGATE_SEALED: &[SurfaceAction] = &[SurfaceAction::unavailable(
    "investigate",
    "Investigation opens this page — unavailable until Gate 5.",
)];

#[allow(
    clippy::too_many_arguments,
    reason = "`gameplay_surface` takes every authored field explicitly"
)]
const fn gameplay_surface(
    id: SurfaceId,
    decision_question: &'static str,
    visible_signals: &'static [&'static str],
    visible_uncertainty: &'static [&'static str],
    fog_requirements: &'static [&'static str],
    actions: &'static [SurfaceAction],
    expected_receipts: &'static [&'static str],
    archive_subjects: &'static [&'static str],
) -> DecisionSurfaceContract {
    DecisionSurfaceContract {
        id,
        role: DecisionSurfaceRole::Gameplay,
        decision_question: Some(decision_question),
        visible_signals,
        visible_uncertainty,
        fog_requirements,
        actions,
        expected_receipts,
        archive_subjects,
        admin_debug_exempt: false,
    }
}

/// Authoritative inventory of the surfaces composed by `main.rs`.
///
pub const SHIPPED_SURFACE_MANIFEST: &[DecisionSurfaceContract] = &[
    gameplay_surface(
        SurfaceId::OrganizerWorkspace,
        "How should our organization use its time, which liberal acts should its meeting struggle over, and whose demands can our partners take to the relief hearing? After the final period: what did our work change, and what did it run into? When we call a stoppage: how long can we pay the members who stop? When City PD takes a member: what did we lose, for how long? Which line do we take up, and what can the police do to us now, as far as we know? Do we meet the State in the street, with which cards, and what will it cost us? For the county's body: which road do we take for each seat, whom must we reach before its count, and what does it cost us? Who holds the county, what law is in force over us, and what can our seats do this period? When a count is news: what did the count say, and why?",
        &["earned period-specific reports", "committed organizer time", "attributed proposals and objections", "dated notice, signatory households and authorized delegates", "accepted ruling and actual practice receipts", "the county's lines, money for relief, roll and list order", "who works in each band", "the units paid and unpaid at each session", "a position's own figures once a household there is reached", "the next meeting's agenda, struggle hours, members, slides and split threshold", "the closing report's counts, strike call, strike fund, City PD check-ins, county books and world hash", "the strike fund's money, dues share, orders for the period and our members' lost pay, and the readiness each ask needs", "each detained member, the period taken, the periods left, the release and the price of support", "each detained member's cold contacts and the period they open again", "the doctrine catalog's four trunks with each node's requirements, exclusions, cost, upkeep and grants, and the State's nodes City PD has used on us", "the movement's deck with each card's lane, strength and people, the State's patrols, investigators, files and reserve, and the odds of each State draw", "each seat of the county's body with its holder, its line and its term", "the cycle's filing, qualifying, primary, general and seating periods and the periods left to each", "the filings, the nominees and each count's totals and household rows as they stand", "our campaign's programme, candidacies, door order and reach, a petition's signatures against the statute's minimum, our hours and our fund", "each row of law over the county with its status, the row that preempts it, and whether the economy reads it", "Michigan's election law with its sources and the closed roads with their reasons", "the motion, the roll call seat by seat and the lapsed bills", "the county's ledger once we hold a seat"],
        &["partner cooperation is independent", "speaking authority can be narrower than settlement authority", "maintenance recovery is not political success", "report access expires", "missing knowledge is not zero", "a position's amounts are hidden until a household there is reached", "the preview is the last close seen, not the period the session will use", "nation, legal status, homes and wealth are not in this slice", "the hours free for struggle are known only when the period resolves", "a closing value the client does not hold is not known, with its reason, and never zero", "a strike fund figure the world did not disclose is not known, and never zero", "what the dues of a period take is not known until its wages are paid", "whom City PD watches and what its file holds", "a campaign that does not play the doctrine tree holds no node of it", "a node of the State's tree is not known to us until it is used against us, and the State's holding is never shown", "the State's hand is face down until we hold Eyes, and who is killed and who is taken is drawn when the period resolves", "a count's totals are not known until they are news, and a count's row only where we contacted the position or reached or investigated its workplace", "our home district is not on the organizer's view, so a petition's signatures are known as a least and a most", "the counts as they stand between counts are not read yet", "a row of law the economy does not read yet changes no figure of the game"],
        &["only the player's actor-scoped organizer projection", "historical views cannot submit", "local drafts never execute"],
        &[SurfaceAction::available("inquiry"), SurfaceAction::available("reinforce"), SurfaceAction::available("hold"), SurfaceAction::available("configure-standing-work"), SurfaceAction::available("invite-to-relief-hearing"), SurfaceAction::available("review-contact"), SurfaceAction::available("hold-meeting"), SurfaceAction::available("meet-the-state"), SurfaceAction::available("declare-campaign"), SurfaceAction::available("file-candidacy"), SurfaceAction::available("canvass"), SurfaceAction::available("send-members"), SurfaceAction::available("move-bill")],
        &["immutable accepted commitment", "resolving-period time and partner response", "earned report provenance", "resumed or paused standing work", "committed testimony and the next review agenda", "the county session record and its list", "the contact's receipt and the session that follows it", "the food run's receipt", "the meeting's answer to each agenda item", "the meeting's answer to each detention: support paid or the loss absorbed", "the engagement's hand and every play, kept in the journal", "the campaign's organizer receipt, the candidacy record, the petition and the fee's payment receipt", "the motion, the roll call and the row with its enacting act"],
        &["earned workplace report", "practice receipt", "county/<geoid>", "county review session", "the organization", "the county's body and its seats", "each row of law"],
    ),
    DecisionSurfaceContract {
        id: SurfaceId::ObserverProduction,
        role: DecisionSurfaceRole::Observer,
        decision_question: Some("Whose work does this industry depend on, and who relies on its output?"),
        visible_signals: &["exact inventories and input requirements", "planned and produced batch receipts", "labor and capacity budgets", "actual freight lots and quantity realization"],
        visible_uncertainty: &["county aggregate cohorts have no factory coordinates", "designed physical budgets are separate from observed employment", "physical dependence does not prove organization or readiness for collective action", "absent or ungranted circuit data is explicit"],
        fog_requirements: &["separate full-observer and grant-filtered reader capabilities", "same campaign, committed period, perspective and generation as the map"],
        actions: INVESTIGATE_SEALED,
        expected_receipts: &["production, dispatch, arrival and delivery receipts bound to the committed identity"],
        archive_subjects: &["county/<geoid>", "material cohort identity"],
        admin_debug_exempt: false,
    },
    DecisionSurfaceContract {
        id: SurfaceId::ObserverShell,
        role: DecisionSurfaceRole::Observer,
        decision_question: Some("What constrains this economy, where does it propagate, and what evidence explains the change? In an organizer campaign, on the readiness lens: where are people ready to act with us, and how ready?"),
        visible_signals: &["acknowledged economic observations", "campaign and selected period", "source units and vintage", "our organization's agitation readiness by H3 cell, in five hard bands, with each class standing in the cell that is read"],
        visible_uncertainty: &["missing is not zero", "Archive verification lag", "historical inspection", "readiness is not known in a campaign with no organizer's view or at a period the view is not of, and is never drawn as zero"],
        fog_requirements: &["explicit full-observer capability or separately grant-filtered player preview", "no cached facts across perspective changes"],
        actions: INVESTIGATE_SEALED,
        expected_receipts: &["committed tick identity", "cited Archive verification"],
        archive_subjects: &["county/<geoid>", "place/<geoid>"],
        admin_debug_exempt: false,
    },
    DecisionSurfaceContract {
        id: SurfaceId::ArchiveWiki,
        role: DecisionSurfaceRole::Observer,
        decision_question: Some(
            "What does the committed record show about this subject at the viewed period, and what does each card verify from it?",
        ),
        visible_signals: &[
            "typed cards bound to the exact committed observation",
            "retained Archive dossier through the fog-safe reader",
            "every card cites its committed period",
        ],
        visible_uncertainty: &[
            "unknown subjects render fog chips with zero label bytes",
            "a missing read names what is missing, never zero",
            "Archive materialization lag: verified tick behind the durable tail",
        ],
        fog_requirements: &[
            "known-only Archive reads through the fog-safe reader role",
            "full-observer and known-preview views never mix on one page",
            "reader credentials carry no writer authority",
        ],
        actions: INVESTIGATE_SEALED,
        expected_receipts: &[
            "committed tick identity cited by every card",
            "typed reader rows or a named refusal per card",
        ],
        archive_subjects: &[
            "county/<geoid>",
            "place/<geoid>",
            "workplace/<actor>",
            "organization/<actor>",
        ],
        admin_debug_exempt: false,
    },
    DecisionSurfaceContract {
        id: SurfaceId::ClassHypergraph,
        role: DecisionSurfaceRole::Observer,
        decision_question: Some("Which classes in Wayne County does this firm's workforce and ownership tie together, and where would agitation travel?"),
        visible_signals: &[
            "the classes of the county and their sizes at the committed period",
            "the firms whose workforce and ownership tie classes together",
            "the relations a class shares with another through one firm",
            "the hours each class worked and the hours it commanded back through wages",
        ],
        visible_uncertainty: &[
            "a relation between classes does not prove organization or readiness for collective action",
            "a missing read names what is missing, never zero",
            "the scene shows one county, not the country",
        ],
        fog_requirements: &[
            "company names show only in the full view; the known-only view shows the county's public statistics and every owner as one node",
            "full-observer and known-only views never mix on one page",
            "same campaign, committed period, perspective and generation as the map",
        ],
        actions: INVESTIGATE_SEALED,
        expected_receipts: &["the class hypergraph of the committed period, bound to its tick identity"],
        archive_subjects: &["county/<geoid>", "workplace/<actor>"],
        admin_debug_exempt: false,
    },
    DecisionSurfaceContract {
        id: SurfaceId::Circulation,
        role: DecisionSurfaceRole::Observer,
        decision_question: Some("Where does the money go, where does it stand still, and where does work run short?"),
        visible_signals: &[
            "the dollars that moved between every two places in the period, by what they were for",
            "the cash the businesses of each place held when the period opened and closed",
            "how many periods of sales the goods in stock of each place would last",
            "the people at work and the people looking for work at the workplaces of each place",
        ],
        visible_uncertainty: &[
            "payments with the same way to go share a line on the map, so a line is all that passes there",
            "companies that stand in no one place are told in words and drawn nowhere",
        ],
        fog_requirements: &["the whole country's payments and books show in the full view alone"],
        actions: INVESTIGATE_SEALED,
        expected_receipts: &["the settled payments, the books and the staffing of one committed period"],
        archive_subjects: &["county/<geoid>"],
        admin_debug_exempt: false,
    },
    DecisionSurfaceContract {
        id: SurfaceId::Market,
        role: DecisionSurfaceRole::Observer,
        decision_question: Some("What do buyers think each company's profit is worth, and what changed their minds?"),
        visible_signals: &[
            "what all the shares of each company sell for, and what they sold for the period before",
            "the Babylon 100: the hundred companies whose shares cost most, 10,000 when the market opened",
            "why each price moved: what the company sold, spent and paid, or a walkout and the hours it took",
            "what each company owns less what it owes, under what its shares sell for",
        ],
        visible_uncertainty: &[
            "a price is what buyers hope for: a year's profit at the pace of the last thirteen periods, and no promise of it",
            "the loan rate stands still in this version, so no price moves because of it",
        ],
        fog_requirements: &["share prices are printed in the papers, so both views read them"],
        actions: INVESTIGATE_SEALED,
        expected_receipts: &["the share market of one committed period, as the engine closed it"],
        archive_subjects: &["county/<geoid>"],
        admin_debug_exempt: false,
    },
    gameplay_surface(
        SurfaceId::CountyDossier,
        "What is true here, and what would Investigation reveal?",
        &[
            "county identity and containment",
            "grant-visible signal atoms with provenance citations",
            "place-link chips with fog and pending states",
            "durable tick beside the page's verified tick",
            "chronicle strip from atom supersession",
        ],
        &[
            "earned-tier knowledge stays sealed pending until Gate 5",
            "Archive materialization lag: verified tick behind the durable tail",
            "uninvestigated place subjects render R6 placeholder pages",
        ],
        &[
            "known-only Archive reads through the fog-safe reader role",
            "unacknowledged place subjects render fog chips with zero label bytes",
            "reader credentials carry no writer authority",
        ],
        INVESTIGATE_SEALED,
        &[
            "acknowledged-commit tick status",
            "county card atoms through the fog-safe view",
            "subject atom history for the chronicle strip",
        ],
        &["county/<geoid>", "place/<geoid>"],
    ),
    admin_surface(SurfaceId::TitleLockup, &["application identity"], NONE),
    admin_surface(
        SurfaceId::SmallWorld,
        SMALL_WORLD_SIGNALS,
        SMALL_WORLD_UNCERTAINTY,
    ),
];

/// Resolves one surface id to its sole manifest declaration.
///
/// # Panics
///
/// Panics when `id` is absent. The manifest exhaustiveness test proves that
/// every closed [`SurfaceId`] variant resolves in the shipped build.
#[must_use]
pub fn contract_for(id: SurfaceId) -> &'static DecisionSurfaceContract {
    SHIPPED_SURFACE_MANIFEST
        .iter()
        .find(|contract| contract.id == id)
        .unwrap_or_else(|| panic!("surface {id} has no manifest contract"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGNAL: &[&str] = &["declared"];

    fn gameplay_contract(actions: &'static [SurfaceAction]) -> DecisionSurfaceContract {
        DecisionSurfaceContract {
            id: SurfaceId::ObserverShell,
            role: DecisionSurfaceRole::Gameplay,
            decision_question: Some("What is true here?"),
            visible_signals: SIGNAL,
            visible_uncertainty: SIGNAL,
            fog_requirements: SIGNAL,
            actions,
            expected_receipts: SIGNAL,
            archive_subjects: SIGNAL,
            admin_debug_exempt: false,
        }
    }

    #[test]
    fn availability_constructors_pin_their_fields() {
        let open = SurfaceAction::available("investigate");
        assert_eq!(open.name(), "investigate");
        assert!(open.is_available());
        assert_eq!(open.availability(), ActionAvailability::Available);

        let sealed = SurfaceAction::unavailable("investigate", "sealed until Gate 5");
        assert_eq!(sealed.name(), "investigate");
        assert!(!sealed.is_available());
        assert_eq!(
            sealed.availability(),
            ActionAvailability::Unavailable("sealed until Gate 5")
        );
    }

    /// ADR249 R9, pinned as executable policy: a structurally complete
    /// gameplay declaration whose EVERY action is declared-but-sealed is
    /// valid but cannot satisfy the gameplay gate — the contract test
    /// `current_client_cannot_claim_a_gameplay_gate` depends on exactly this
    /// rule staying false for the shipped dossier row.
    #[test]
    fn all_actions_unavailable_is_valid_but_never_satisfies_the_gate() {
        const SEALED: &[SurfaceAction] = &[SurfaceAction::unavailable(
            "investigate",
            "sealed until Gate 5",
        )];
        let contract = gameplay_contract(SEALED);
        assert!(contract.validate().is_ok());
        assert!(!contract.satisfies_gameplay_gate());
    }

    #[test]
    fn one_available_action_flips_the_gate_true() {
        const MIXED: &[SurfaceAction] = &[
            SurfaceAction::unavailable("investigate", "sealed until Gate 5"),
            SurfaceAction::available("survey"),
        ];
        assert!(gameplay_contract(MIXED).satisfies_gameplay_gate());
    }

    #[test]
    fn the_small_world_row_is_an_unfogged_admin_surface_outside_every_gate() {
        let row = contract_for(SurfaceId::SmallWorld);
        assert!(row.validate().is_ok());
        assert_eq!(row.role, DecisionSurfaceRole::AdminDebug);
        assert!(!row.satisfies_gameplay_gate());
        assert_eq!(row.fog_requirements, UNFOGGED_ADMIN);
        assert_eq!(SurfaceId::SmallWorld.to_string(), "small-world");
    }

    #[test]
    fn blank_action_names_fail_structural_validation() {
        const BLANK: &[SurfaceAction] = &[SurfaceAction::available("  ")];
        let contract = gameplay_contract(BLANK);
        assert_eq!(
            contract.validate(),
            Err(DecisionSurfaceContractError::MissingActions)
        );
        assert!(!contract.satisfies_gameplay_gate());
    }

    #[test]
    fn the_class_hypergraph_surface_asks_its_question_and_names_companies_only_in_the_full_view() {
        let contract = contract_for(SurfaceId::ClassHypergraph);
        assert!(contract.validate().is_ok());
        assert_eq!(SurfaceId::ClassHypergraph.to_string(), "class-hypergraph");
        assert_eq!(contract.role, DecisionSurfaceRole::Observer);
        assert!(!contract.admin_debug_exempt);
        assert_eq!(
            contract.decision_question,
            Some("Which classes in Wayne County does this firm's workforce and ownership tie together, and where would agitation travel?")
        );
        assert!(
            contract.fog_requirements.iter().any(|line| line
                .contains("company names show only in the full view")
                && line.contains("public statistics")),
            "the surface states what each view shows (UI-09)"
        );
        assert!(SurfaceId::ALL.contains(&SurfaceId::ClassHypergraph));
        assert!(
            !contract.satisfies_gameplay_gate(),
            "an observation claims no gameplay gate"
        );
    }

    #[test]
    fn the_archive_wiki_surface_declares_an_observer_contract_without_a_gate() {
        let contract = contract_for(SurfaceId::ArchiveWiki);
        assert!(contract.validate().is_ok());
        assert_eq!(contract.role, DecisionSurfaceRole::Observer);
        assert!(!contract.admin_debug_exempt);
        assert!(contract
            .decision_question
            .is_some_and(|question| question.ends_with('?')));
        assert!(SurfaceId::ALL.contains(&SurfaceId::ArchiveWiki));
        assert_eq!(SurfaceId::ALL.len(), 10);
        assert!(
            !contract.satisfies_gameplay_gate(),
            "no wiki display claims a gameplay gate before Gate 5"
        );
    }
}
