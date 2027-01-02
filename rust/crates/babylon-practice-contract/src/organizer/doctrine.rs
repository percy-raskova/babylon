//! The organization's declared line (PER-403; the Director's rulings of 2026-12-09).
//!
//! Doctrine is the declared line only. A campaign that plays the doctrine tree keeps a book: the nodes
//! the organization holds, each with the period it was declared. Declaring a node is an organizer's
//! choice. It is valid only while the node's requirements are held and no held node excludes it.
//!
//! What pays: the organizer's own body gives the hours, from its standing hours of the period, as it
//! gives the meeting's struggle hours. Doctrine is the organization's internal life, not a practice a
//! participant promised hours to. Each resolved period first pays the upkeep of every held node, as the
//! State's tree does, and a node whose upkeep cannot be paid lapses with every node that needs it. The
//! period's declaration pays from what the upkeep left.
//!
//! A node whose adoption also costs money is paid from the organization's own account, the one member
//! dues fill and strike pay draws (PER-409). The contract holds no money: the host supplies what the
//! account can pay this period, after the close paid the period's strike pay from it, and the
//! declaration pays first, before the meeting's detention support, because the practice resolves
//! before the meeting. Admission cannot see the account, so it refuses a money node only where the
//! campaign gives the organization no account; the declaration is judged against the money when the
//! period resolves. A declaration the money covers writes an [`OrganizerDoctrinePayment`] that names
//! the payer, the price and the declaration receipt: the tick moves that money.
//!
//! Study (the Director's ruling of 2026-12-12: "a declaration builds up hours across turns until
//! paid, so deep nodes cost turns of other work"). The body's standing hours are few, so most nodes
//! cost more hours than one period leaves after upkeep. A declaration therefore pays what it can:
//!
//! - Each period the organizer chooses to declare a node, the declaration pays from the body's
//!   standing hours that the upkeep left, within what its household has free, up to the hours the
//!   node still owes. Hours are whole; nothing is rounded.
//! - Where those hours do not complete the node, the period is a study period: the receipt reads
//!   [`OrganizerOutcome::DoctrineStudied`], its hours are the hours paid, and the book keeps the
//!   node's hours in [`DoctrineStudy`]. Where they complete it, the node is adopted that period and
//!   the receipt reads [`OrganizerOutcome::DoctrineDeclared`], with the hours of that period.
//! - The money price is judged only in the period the hours would complete the node. If the account
//!   cannot pay it then, the declaration reads [`OrganizerOutcome::DoctrineFundsShort`] and spends
//!   nothing that period: the hours paid so far stay in the book, and the next declaration of the
//!   node with the money there pays the rest of the hours and the price together.
//! - Hours paid toward a node stay with that node, without decay, while the organization acts,
//!   holds, or studies another node. One declaration is the period's one act, so one node is studied
//!   a period. No number is added.
//! - A node that cannot be declared, because a held node excludes it or a requirement has lapsed,
//!   keeps its hours frozen: admission refuses its declaration (or the period's upkeep lapses the
//!   requirement first and the declaration reads [`OrganizerOutcome::DoctrineNotDeclared`]), nothing
//!   is spent, and the hours count again once it can be declared. Adoption uses the hours up; a node
//!   that later lapses starts from none if declared again.
//! - Admission refuses a declaration for hours only where the upkeep leaves none of the body's
//!   standing hours; the preview's required hours are what the period would pay.
//! - The hours are the organizer's own body time: the declaration replaces the period's other act
//!   and its routine work, and the meeting's struggle draws on what the declaration left of the same
//!   standing hours, so a study period leaves the meeting fewer hours to struggle with.
//! - Evidence: the period's entries carry an [`OrganizerDoctrineStudy`] for a study period and for an
//!   adoption that completes earlier study, naming the receipt, the node, the hours paid before and
//!   the hours paid now. Entry validation holds it to its receipt and the node's cost, and journal
//!   validation replays the records from the first period to the book's hours exactly.
//! - Events: each study period is an act of the node costing the hours paid that period, with the
//!   outcome `organizer/DoctrineStudied`. The adoption act costs the node's whole price, its hours and
//!   its money, whatever periods paid the hours.
//!
//! Not every node has work yet (ADR411 N1). A campaign plays [`DoctrineLines::WithWork`] unless its terms
//! say otherwise: a node that nothing in play reads cannot be declared, and one a saved campaign
//! already holds, or studies, is kept and takes no hours.
//!
//! What the line changes: agitation and the strike are not in the base loop, so an organization that
//! plays the tree may take them only once a held node opens them. A node never writes a number.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::nonnegative_decimal_i128;
use super::time_resources::OrganizerPeriodTimeResources;
use super::time_resources::StandingHours;
use super::{
    OrganizerChoice, OrganizerConfig, OrganizerError, OrganizerOutcome, OrganizerParticipant,
    OrganizerPeriodJournalEntries, OrganizerReceipt, OrganizerRefusal, OrganizerState,
    OrganizerTimeUse,
};
use crate::{
    AdoptionRefusal, DoctrineLines, EventCost, PracticeId, PracticeTargetTag, TreeCatalog,
    TreeHolding, TreeNode, TreeNodeId,
};

/// The campaign plays the doctrine tree (PER-403). The tree's nodes, costs and upkeep are the authored
/// catalog, so the terms carry no number, only which of its nodes are open (ADR411 N1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerDoctrineTerms {
    /// Left off the wire at its default, so a campaign saved before it keeps its bytes.
    #[serde(default, skip_serializing_if = "DoctrineLines::is_default")]
    pub lines: DoctrineLines,
}

/// The nodes `config`'s campaign plays.
fn lines(config: &OrganizerConfig) -> DoctrineLines {
    config.doctrine.unwrap_or_default().lines
}

/// One held node and the period the organization declared it: a row of its chronology.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoctrineAdoption {
    pub node: TreeNodeId,
    pub adopted_period: u64,
}

/// The hours paid toward a node the organization does not hold yet: declarations whose periods could
/// not complete it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoctrineStudy {
    pub node: TreeNodeId,
    /// The organizer hours paid toward the node's adoption so far: at least one, short of its cost.
    pub hours_paid: u64,
}

/// The organization's doctrine holding: the nodes it holds, in the order it declared them, and the
/// nodes in study. One node is declared a period, so the periods strictly increase and every node
/// follows its requirements.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoctrineBook {
    adoptions: Vec<DoctrineAdoption>,
    /// The nodes in study, in node order, one row a node. Left off the wire when empty, so a book
    /// with no study keeps its bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    study: Vec<DoctrineStudy>,
}

impl DoctrineBook {
    /// The held nodes with their adoption periods, in adoption order.
    #[must_use]
    pub fn adoptions(&self) -> &[DoctrineAdoption] {
        &self.adoptions
    }

    /// The nodes in study with the hours paid toward each, in node order.
    #[must_use]
    pub fn study(&self) -> &[DoctrineStudy] {
        &self.study
    }

    /// The hours paid toward `node` so far: none for a node not in study.
    #[must_use]
    pub fn studied_hours(&self, node: &TreeNodeId) -> u64 {
        studied_hours(&self.study, node)
    }

    /// Keep `hours` as the hours paid toward `node`, or drop its row where `hours` is none.
    fn set_study(&mut self, node: &TreeNodeId, hours: u64) {
        self.study.retain(|row| row.node != *node);
        if hours > 0 {
            self.study.push(DoctrineStudy {
                node: node.clone(),
                hours_paid: hours,
            });
            self.study.sort_by(|left, right| left.node.cmp(&right.node));
        }
    }

    /// The holding the adoptions make, replayed through the catalog's own adoption rule.
    ///
    /// # Errors
    ///
    /// Returns [`OrganizerError::InvalidState`] when a row names no node of the catalog, or a node
    /// whose requirements are not held before it or that a held node excludes.
    pub fn holding(&self, catalog: &TreeCatalog) -> Result<TreeHolding, OrganizerError> {
        let mut holding = TreeHolding::new();
        for row in &self.adoptions {
            let node = catalog.get(&row.node).ok_or(OrganizerError::InvalidState)?;
            holding = crate::adopt(catalog, &holding, &row.node, node.cost)
                .map_err(|_| OrganizerError::InvalidState)?;
        }
        Ok(holding)
    }
}

/// The line a strike is called under (the Director's ruling of 2026-12-17 on trade-union strikes):
/// the root that opened the strike. Workplace committees open it on the trade-union line, whose
/// win is the ceiling of trade-union consciousness while imperial rent holds; the labour
/// aristocracy thesis opens it on the anti-imperialist line, which pays in organization hours.
/// Mass-line nodes held beside either root open no strike, so they do not change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrikeLine {
    TradeUnion,
    AntiImperialist,
}

impl DoctrineBook {
    /// The line a strike called now would be called under: the root it holds that opens the
    /// strike. None where it holds neither root; the two roots exclude each other.
    #[must_use]
    pub fn strike_line(&self) -> Option<StrikeLine> {
        self.adoptions
            .iter()
            .find_map(|row| match row.node.as_str() {
                crate::WORKPLACE_COMMITTEES => Some(StrikeLine::TradeUnion),
                crate::LABOUR_ARISTOCRACY_THESIS => Some(StrikeLine::AntiImperialist),
                _ => None,
            })
    }
}

/// What the organizer sees of its doctrine, present exactly where the campaign plays the tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerDoctrineNotice {
    /// The held nodes with the period each was declared, in adoption order.
    pub held: Vec<DoctrineAdoption>,
    /// The organizer hours the held nodes' upkeep takes each period.
    pub upkeep_hours: u64,
    /// The organizer's standing hours a period, which upkeep and a declaration draw on. What is really
    /// free is known only when the period resolves.
    pub hours_available: u64,
    /// The organization's own account, which pays a node's money price. Absent where the campaign
    /// gives the organization none, so no node that costs money can be declared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organization_account_id: Option<[u8; 32]>,
    /// The nodes in study with the hours paid toward each, in node order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub studying: Vec<DoctrineStudy>,
    /// Which nodes of the tree the campaign plays.
    #[serde(default, skip_serializing_if = "DoctrineLines::is_default")]
    pub lines: DoctrineLines,
}

/// One period's study of a node: the hours the period's declaration paid toward it and the hours
/// earlier periods paid. Written for a study period, and for an adoption that completes earlier
/// study; a node adopted in one period writes none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerDoctrineStudy {
    /// The receipt of the declaration that paid.
    pub receipt_id: [u8; 32],
    /// The node declared.
    pub node: TreeNodeId,
    /// The hours earlier periods paid toward the node.
    pub hours_before: u64,
    /// The hours this period paid: the receipt's hours. Always positive.
    pub hours_paid: u64,
}

/// The money one declaration owes: the price of the node, from the organization's own account
/// (PER-409). The tick consumes it and moves the money; the contract moves none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerDoctrinePayment {
    /// The receipt of the declaration that owes the money.
    pub receipt_id: [u8; 32],
    /// The organization's account that pays.
    pub payer_account_id: [u8; 32],
    /// The node declared.
    pub node: TreeNodeId,
    /// The node's money price, in micros. Always positive.
    #[serde(with = "nonnegative_decimal_i128")]
    pub amount_micros: i128,
}

/// What the held line cost in one period: the upkeep paid and the nodes that lapsed unpaid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerDoctrineReceipt {
    pub receipt_id: [u8; 32],
    /// The organizer hours paid for upkeep.
    pub upkeep_hours: u64,
    /// The household hours the upkeep charged: one use of the organizer's body, or none.
    pub time_use: Vec<OrganizerTimeUse>,
    /// The nodes whose upkeep went unpaid or whose requirement lapsed, in settlement order.
    pub lapsed: Vec<TreeNodeId>,
}

impl OrganizerDoctrineNotice {
    /// The holding the notice shows, replayed through the catalog.
    fn holding(&self, catalog: &TreeCatalog) -> Option<TreeHolding> {
        DoctrineBook {
            adoptions: self.held.clone(),
            study: vec![],
        }
        .holding(catalog)
        .ok()
    }

    /// The standing hours a declaration may pay this period, as far as the view knows: what the
    /// upkeep leaves. What the household really has free is known only when the period resolves.
    #[must_use]
    pub const fn hours_after_upkeep(&self) -> u64 {
        self.hours_available.saturating_sub(self.upkeep_hours)
    }

    /// The hours paid toward the node `identity` names so far: none for a node not in study.
    #[must_use]
    pub fn studied_hours(&self, identity: [u8; 32]) -> u64 {
        let catalog = crate::doctrine_tree_catalog();
        node_of(&catalog, identity).map_or(0, |node| studied_hours(&self.studying, &node.id))
    }

    /// The hours the node `identity` names still owes before it can be adopted, or `None` for an
    /// identity that names no node.
    #[must_use]
    pub fn hours_owed(&self, identity: [u8; 32]) -> Option<u64> {
        let catalog = crate::doctrine_tree_catalog();
        node_of(&catalog, identity).map(|node| {
            node.cost
                .hours
                .saturating_sub(studied_hours(&self.studying, &node.id))
        })
    }

    /// Why the organization cannot declare the node `identity` names now, as admission will refuse
    /// it, or `None` when it can: an unknown node, one already held, one that is not open yet, a
    /// missing requirement, an excluding node, a money price with no account to pay it, or no standing hour left after the
    /// upkeep. A node that costs more hours than the period leaves is studied, not refused. Whether
    /// the account holds the price is known only when the period resolves.
    #[must_use]
    pub fn declaration_refusal(&self, identity: [u8; 32]) -> Option<OrganizerRefusal> {
        let catalog = crate::doctrine_tree_catalog();
        let Some(holding) = self.holding(&catalog) else {
            return Some(OrganizerRefusal::InvalidCommand);
        };
        let account = self.organization_account_id;
        declaration_refusal(&catalog, &holding, self.lines, identity, account).or_else(|| {
            (self.hours_after_upkeep() == 0).then_some(OrganizerRefusal::InsufficientCommittedTime)
        })
    }

    /// Whether the declared line lets the organization aim `practice` at `target`.
    #[must_use]
    pub fn opens(&self, practice: PracticeId, target: PracticeTargetTag) -> bool {
        let catalog = crate::doctrine_tree_catalog();
        self.holding(&catalog)
            .is_some_and(|holding| crate::doctrine_opens(&catalog, &holding, practice, target))
    }
}

/// The doctrine node an identity names.
fn node_of(catalog: &TreeCatalog, identity: [u8; 32]) -> Option<&TreeNode> {
    catalog.nodes().find(|node| node.identity() == identity)
}

/// The hours `rows` keep for `node`: none for a node not in study.
fn studied_hours(rows: &[DoctrineStudy], node: &TreeNodeId) -> u64 {
    rows.iter()
        .find(|row| row.node == *node)
        .map_or(0, |row| row.hours_paid)
}

/// The organization's own account, where the campaign gives it one: the account member dues fill.
fn organization_account(config: &OrganizerConfig) -> Option<[u8; 32]> {
    config
        .collection
        .as_ref()
        .map(|collection| collection.organization_account_id)
}

/// The organizer's own body: the participant that gives hours to the controlled organization.
fn body(config: &OrganizerConfig) -> Result<&OrganizerParticipant, OrganizerError> {
    config
        .participants
        .iter()
        .find(|participant| {
            participant
                .commitments
                .iter()
                .any(|commitment| commitment.actor_id == config.controlled_actor_id)
        })
        .ok_or(OrganizerError::InvalidConfig)
}

/// The hours the body's household still has in `resources`, within what the body's standing hours
/// keep after the period's upkeep in `entries` took its part.
fn free_hours(
    config: &OrganizerConfig,
    resources: &OrganizerPeriodTimeResources,
    entries: &OrganizerPeriodJournalEntries,
) -> Result<u64, OrganizerError> {
    let body = body(config)?;
    let upkeep = entries
        .doctrine
        .iter()
        .flat_map(|receipt| &receipt.time_use)
        .filter(|row| row.contributor_id == body.contributor_id)
        .try_fold(0_u64, |sum, row| {
            sum.checked_add(row.hours).ok_or(OrganizerError::Arithmetic)
        })?;
    let budget = resources
        .bindings
        .iter()
        .find(|binding| binding.contributor_id == body.contributor_id)
        .ok_or(OrganizerError::TimeBindingMismatch)?
        .budget_id;
    let capacity = resources
        .capacities
        .iter()
        .find(|capacity| capacity.resource_id == budget)
        .ok_or(OrganizerError::TimeCapacityMissing)?;
    Ok(capacity
        .available
        .min(body.available_hours.saturating_sub(upkeep)))
}

/// Take `hours` of the body's household out of `resources` and name the use. No hour names no use.
fn draw(
    config: &OrganizerConfig,
    resources: &mut OrganizerPeriodTimeResources,
    hours: u64,
) -> Result<Vec<OrganizerTimeUse>, OrganizerError> {
    if hours == 0 {
        return Ok(vec![]);
    }
    let body = body(config)?;
    let budget = resources
        .bindings
        .iter()
        .find(|binding| binding.contributor_id == body.contributor_id)
        .ok_or(OrganizerError::TimeBindingMismatch)?
        .budget_id;
    let capacity = resources
        .capacities
        .iter_mut()
        .find(|capacity| capacity.resource_id == budget)
        .ok_or(OrganizerError::TimeCapacityMissing)?;
    capacity.available = capacity
        .available
        .checked_sub(hours)
        .ok_or(OrganizerError::ResourceAllocation)?;
    Ok(vec![OrganizerTimeUse {
        contributor_id: body.contributor_id,
        actor_id: config.controlled_actor_id,
        hours,
    }])
}

/// The hours the held nodes' upkeep takes each period.
fn upkeep_hours(catalog: &TreeCatalog, book: &DoctrineBook) -> Result<u64, OrganizerError> {
    book.adoptions.iter().try_fold(0_u64, |sum, row| {
        let node = catalog.get(&row.node).ok_or(OrganizerError::InvalidState)?;
        sum.checked_add(node.upkeep.hours)
            .ok_or(OrganizerError::Arithmetic)
    })
}

/// The opening book of a config that plays the tree: nothing declared.
pub(super) fn opening_book(config: &OrganizerConfig) -> Option<DoctrineBook> {
    config.doctrine.map(|_| DoctrineBook::default())
}

/// Check the book's own rows: periods that strictly increase inside the state's past, and a holding
/// the catalog admits in that order.
pub(super) fn validate_book_shape(state: &OrganizerState) -> Result<(), OrganizerError> {
    let Some(book) = &state.doctrine else {
        return Ok(());
    };
    let catalog = crate::doctrine_tree_catalog();
    if book.adoptions.len() > catalog.len() {
        return Err(OrganizerError::SizeLimit);
    }
    let dated = book
        .adoptions
        .iter()
        .all(|row| row.adopted_period >= 1 && row.adopted_period <= state.period)
        && book
            .adoptions
            .windows(2)
            .all(|pair| pair[0].adopted_period < pair[1].adopted_period);
    if !dated {
        return Err(OrganizerError::InvalidState);
    }
    let holding = book.holding(&catalog)?;
    validate_study_rows(&catalog, &holding, &book.study)
}

/// Check the study rows: in strict node order, each a node of the catalog the organization does not
/// hold, with at least one hour paid and fewer than its cost.
fn validate_study_rows(
    catalog: &TreeCatalog,
    holding: &TreeHolding,
    rows: &[DoctrineStudy],
) -> Result<(), OrganizerError> {
    if rows.len() > catalog.len() {
        return Err(OrganizerError::SizeLimit);
    }
    let ordered = rows.windows(2).all(|pair| pair[0].node < pair[1].node);
    let valid = rows.iter().all(|row| {
        catalog.get(&row.node).is_some_and(|node| {
            !holding.contains(&row.node) && row.hours_paid > 0 && row.hours_paid < node.cost.hours
        })
    });
    if ordered && valid {
        Ok(())
    } else {
        Err(OrganizerError::InvalidState)
    }
}

/// Check that the state keeps a book exactly when the config plays the tree.
pub(super) fn validate_book_pair(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<(), OrganizerError> {
    if config.doctrine.is_some() == state.doctrine.is_some() {
        Ok(())
    } else {
        Err(OrganizerError::InvalidState)
    }
}

/// What the organizer sees of its doctrine. Absent where the campaign does not play the tree.
pub(super) fn notice(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<Option<OrganizerDoctrineNotice>, OrganizerError> {
    let Some(book) = &state.doctrine else {
        return Ok(None);
    };
    Ok(Some(OrganizerDoctrineNotice {
        held: book.adoptions.clone(),
        upkeep_hours: upkeep_hours(&lines(config).catalog(), book)?,
        hours_available: body(config)?.available_hours,
        organization_account_id: organization_account(config),
        studying: book.study.clone(),
        lines: lines(config),
    }))
}

/// The organizer hours a declaration would pay in the period it resolves, as far as admission knows:
/// the hours the node still owes, within the standing hours the upkeep leaves. An identity that names
/// no node costs nothing and is refused as no command.
pub(super) fn declaration_hours(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> u64 {
    let OrganizerChoice::DeclareDoctrine { node } = choice else {
        return 0;
    };
    let catalog = crate::doctrine_tree_catalog();
    let Some(node) = node_of(&catalog, node) else {
        return 0;
    };
    let studied = state
        .doctrine
        .as_ref()
        .map_or(0, |book| book.studied_hours(&node.id));
    node.cost
        .hours
        .saturating_sub(studied)
        .min(hours_after_upkeep(config, state).unwrap_or(0))
}

/// The body's standing hours a declaration may use: what the held nodes' upkeep leaves.
pub(super) fn hours_after_upkeep(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<u64, OrganizerError> {
    let upkeep = match &state.doctrine {
        Some(book) => upkeep_hours(&lines(config).catalog(), book)?,
        None => 0,
    };
    Ok(body(config)?.available_hours.saturating_sub(upkeep))
}

/// What each body keeps of its standing hours once the held nodes' upkeep is paid.
pub(super) fn standing_after_upkeep(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<StandingHours, OrganizerError> {
    let Some(book) = &state.doctrine else {
        return Ok(StandingHours::after(config, []));
    };
    let upkeep = OrganizerTimeUse {
        contributor_id: body(config)?.contributor_id,
        actor_id: config.controlled_actor_id,
        hours: upkeep_hours(&lines(config).catalog(), book)?,
    };
    Ok(StandingHours::after(config, [&upkeep]))
}

/// The (practice, target kind) a choice needs the declared line to open, where the campaign offers
/// the choice at all. Every other choice is the base loop.
const fn gated_pair(
    config: &OrganizerConfig,
    choice: OrganizerChoice,
) -> Option<(PracticeId, PracticeTargetTag)> {
    match choice {
        OrganizerChoice::Agitate { .. } if config.agitation.is_some() => {
            Some((PracticeId::Agitate, PracticeTargetTag::SocialClass))
        }
        OrganizerChoice::CallStrike { .. } if config.strike.is_some() => {
            Some((PracticeId::Strike, PracticeTargetTag::LaborProcess))
        }
        _ => None,
    }
}

/// Why the node cannot be declared, read apart from its hours and from how much money the account
/// holds. Where the organization has an account, admission takes the node's own price as
/// available: the account is judged when the period resolves.
fn declaration_refusal(
    catalog: &TreeCatalog,
    holding: &TreeHolding,
    lines: DoctrineLines,
    identity: [u8; 32],
    account: Option<[u8; 32]>,
) -> Option<OrganizerRefusal> {
    let Some(node) = node_of(catalog, identity) else {
        return Some(OrganizerRefusal::InvalidCommand);
    };
    if !lines.opens(&node.id) && !holding.contains(&node.id) {
        return Some(OrganizerRefusal::DoctrineNotOpen);
    }
    let unjudged = EventCost {
        hours: u64::MAX,
        money_micros: account.map_or(0, |_| node.cost.money_micros),
    };
    match crate::check_adoption(catalog, holding, &node.id, unjudged) {
        Ok(()) => None,
        Err(AdoptionRefusal::UnknownNode(_)) => Some(OrganizerRefusal::InvalidCommand),
        Err(AdoptionRefusal::AlreadyHeld) => Some(OrganizerRefusal::DoctrineAlreadyHeld),
        Err(AdoptionRefusal::MissingRequirement(_)) => {
            Some(OrganizerRefusal::DoctrineRequirementMissing)
        }
        Err(AdoptionRefusal::Excluded(_)) => Some(OrganizerRefusal::DoctrineExcluded),
        Err(AdoptionRefusal::Unaffordable) => Some(OrganizerRefusal::DoctrineFundsShort),
    }
}

/// The refusal doctrine gives a choice: a declaration the tree does not admit, or an act the declared
/// line does not open. A campaign that does not play the tree refuses only a declaration.
pub(super) fn refusal(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> Option<OrganizerRefusal> {
    let Some(book) = &state.doctrine else {
        return matches!(choice, OrganizerChoice::DeclareDoctrine { .. })
            .then_some(OrganizerRefusal::DoctrineUnavailable);
    };
    let catalog = crate::doctrine_tree_catalog();
    let Ok(holding) = book.holding(&catalog) else {
        return Some(OrganizerRefusal::InvalidCommand);
    };
    if let OrganizerChoice::DeclareDoctrine { node } = choice {
        // A node that costs more than the period leaves is studied; only no hour at all refuses.
        let account = organization_account(config);
        return declaration_refusal(&catalog, &holding, lines(config), node, account).or_else(
            || {
                (hours_after_upkeep(config, state).unwrap_or(0) == 0)
                    .then_some(OrganizerRefusal::InsufficientCommittedTime)
            },
        );
    }
    let (practice, target) = gated_pair(config, choice)?;
    (!crate::doctrine_opens(&catalog, &holding, practice, target))
        .then_some(OrganizerRefusal::DoctrineLineMissing)
}

/// Pay the held nodes' upkeep for `period` from the body's hours in `resources`, before the period's
/// act. A node that cannot be paid lapses with every node that needs it. A period in which nothing is
/// paid and nothing lapses writes no receipt.
pub(super) fn pay_upkeep(
    config: &OrganizerConfig,
    next: &mut OrganizerState,
    period: u64,
    resources: &mut OrganizerPeriodTimeResources,
    entries: &mut OrganizerPeriodJournalEntries,
) -> Result<(), OrganizerError> {
    let Some(book) = &mut next.doctrine else {
        return Ok(());
    };
    if book.adoptions.is_empty() {
        return Ok(());
    }
    let catalog = lines(config).catalog();
    let holding = book.holding(&catalog)?;
    let available = EventCost {
        hours: free_hours(config, resources, entries)?,
        money_micros: 0,
    };
    let settlement = crate::settle_upkeep(&catalog, &holding, available);
    book.adoptions
        .retain(|row| settlement.holding.contains(&row.node));
    // Nodes that are not open take no hours: where they are all we hold, the period has nothing to say.
    if settlement.paid.hours == 0 && settlement.lapsed.is_empty() {
        return Ok(());
    }
    entries.doctrine = Some(OrganizerDoctrineReceipt {
        receipt_id: super::contract::identity(
            b"babylon.organizer-doctrine-upkeep.v1",
            &(config.campaign_id, config.controlled_actor_id, period),
        )?,
        upkeep_hours: settlement.paid.hours,
        time_use: draw(config, resources, settlement.paid.hours)?,
        lapsed: settlement.lapsed,
    });
    Ok(())
}

/// What a declaration resolves against: the period it resolves in, the body's hours left after the
/// upkeep, and the money the organization's account can pay this period.
pub(super) struct DeclarationSupply<'a> {
    pub(super) period: u64,
    pub(super) resources: &'a mut OrganizerPeriodTimeResources,
    pub(super) funds_micros: i128,
}

/// Resolve the declaration of the node `identity` names. Where the body's free hours cover what the
/// node still owes, adopt it, spend those hours and owe its money price from the organization's
/// account; where they do not, spend them all as study and keep them in the book; otherwise write
/// why not and spend nothing. The money is judged only where the hours would complete the node.
pub(super) fn declare(
    config: &OrganizerConfig,
    next: &mut OrganizerState,
    identity: [u8; 32],
    supply: &mut DeclarationSupply<'_>,
    receipt: &mut OrganizerReceipt,
    entries: &mut OrganizerPeriodJournalEntries,
) -> Result<(), OrganizerError> {
    let book = next
        .doctrine
        .as_mut()
        .ok_or(OrganizerError::InvalidCommitment)?;
    let catalog = crate::doctrine_tree_catalog();
    let node = node_of(&catalog, identity).ok_or(OrganizerError::InvalidCommitment)?;
    // An order that an earlier build admitted for a node that is not open spends nothing.
    if !lines(config).opens(&node.id) {
        receipt.outcome = OrganizerOutcome::DoctrineNotDeclared;
        return Ok(());
    }
    let holding = book.holding(&catalog)?;
    let account = organization_account(config);
    let price = node.cost.money_micros;
    let before = book.studied_hours(&node.id);
    let owed = node
        .cost
        .hours
        .checked_sub(before)
        .ok_or(OrganizerError::InvalidState)?;
    let free = free_hours(config, supply.resources, entries)?;
    let unlimited = EventCost {
        hours: u64::MAX,
        money_micros: price,
    };
    let paid = match crate::check_adoption(&catalog, &holding, &node.id, unlimited) {
        // The upkeep of this period let a requirement lapse after the order was admitted.
        Err(_) => {
            receipt.outcome = OrganizerOutcome::DoctrineNotDeclared;
            return Ok(());
        }
        Ok(()) if free == 0 => {
            receipt.outcome = OrganizerOutcome::InsufficientTime;
            return Ok(());
        }
        Ok(()) if owed > free => {
            let after = before.checked_add(free).ok_or(OrganizerError::Arithmetic)?;
            book.set_study(&node.id, after);
            receipt.outcome = OrganizerOutcome::DoctrineStudied;
            free
        }
        Ok(()) if price > 0 && (account.is_none() || supply.funds_micros < price) => {
            receipt.outcome = OrganizerOutcome::DoctrineFundsShort;
            return Ok(());
        }
        Ok(()) => {
            book.set_study(&node.id, 0);
            book.adoptions.push(DoctrineAdoption {
                node: node.id.clone(),
                adopted_period: supply.period,
            });
            if price > 0 {
                entries.doctrine_payment = Some(OrganizerDoctrinePayment {
                    receipt_id: receipt.receipt_id,
                    payer_account_id: account.ok_or(OrganizerError::InvalidState)?,
                    node: node.id.clone(),
                    amount_micros: price,
                });
            }
            receipt.outcome = OrganizerOutcome::DoctrineDeclared;
            owed
        }
    };
    receipt.hours_spent = paid;
    receipt.time_use = draw(config, supply.resources, paid)?;
    if receipt.outcome == OrganizerOutcome::DoctrineStudied || before > 0 {
        entries.doctrine_study = Some(OrganizerDoctrineStudy {
            receipt_id: receipt.receipt_id,
            node: node.id.clone(),
            hours_before: before,
            hours_paid: paid,
        });
    }
    Ok(())
}

/// The money the period's declaration owes, which the period's later acts cannot also spend.
pub(super) fn owed_micros(entries: &OrganizerPeriodJournalEntries) -> i128 {
    entries
        .doctrine_payment
        .as_ref()
        .map_or(0, |payment| payment.amount_micros)
}

/// Check the period's payment for a declaration: present exactly where a declaration of a node with
/// a money price succeeded, naming that receipt, that node, its exact price and the organization's
/// own account.
fn validate_payment(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
) -> Result<(), OrganizerError> {
    let catalog = crate::doctrine_tree_catalog();
    let owing: Vec<(&OrganizerReceipt, &TreeNode)> = entries
        .receipts
        .iter()
        .filter(|receipt| receipt.outcome == OrganizerOutcome::DoctrineDeclared)
        .filter_map(|receipt| match receipt.choice {
            OrganizerChoice::DeclareDoctrine { node } => node_of(&catalog, node)
                .filter(|node| node.cost.money_micros > 0)
                .map(|node| (receipt, node)),
            _ => None,
        })
        .collect();
    let valid = match (owing.as_slice(), &entries.doctrine_payment) {
        ([], None) => true,
        ([(receipt, node)], Some(payment)) => {
            payment.receipt_id == receipt.receipt_id
                && payment.node == node.id
                && payment.amount_micros == node.cost.money_micros
                && Some(payment.payer_account_id) == organization_account(config)
        }
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(OrganizerError::InvalidState)
    }
}

/// Whether the study record `row` is the exact evidence of the declaration `receipt` of `node`:
/// for a study period, positive hours that leave the node short of its cost; for an adoption,
/// earlier hours that the period's hours bring to exactly its cost. Without a record, only an
/// adoption that paid the node's whole cost in its period is valid, and every other outcome.
fn study_matches(
    receipt: &OrganizerReceipt,
    node: &TreeNode,
    row: Option<&OrganizerDoctrineStudy>,
) -> bool {
    let total = row.and_then(|row| row.hours_before.checked_add(row.hours_paid));
    let names = row.is_some_and(|row| {
        row.node == node.id && row.hours_paid > 0 && row.hours_paid == receipt.hours_spent
    });
    match (receipt.outcome, row) {
        (OrganizerOutcome::DoctrineStudied, Some(_)) => {
            names && total.is_some_and(|total| total < node.cost.hours)
        }
        (OrganizerOutcome::DoctrineDeclared, Some(row)) => {
            names && row.hours_before > 0 && total == Some(node.cost.hours)
        }
        (OrganizerOutcome::DoctrineDeclared, None) => receipt.hours_spent == node.cost.hours,
        (OrganizerOutcome::DoctrineStudied, None) | (_, Some(_)) => false,
        (_, None) => true,
    }
}

/// Check the period's study record against its declaration: see [`study_matches`]. A record that
/// names no declaration of the period is no evidence.
fn validate_study(entries: &OrganizerPeriodJournalEntries) -> Result<(), OrganizerError> {
    let catalog = crate::doctrine_tree_catalog();
    let mut named = false;
    for receipt in entries.receipts() {
        let OrganizerChoice::DeclareDoctrine { node } = receipt.choice else {
            continue;
        };
        let row = entries
            .doctrine_study
            .as_ref()
            .filter(|row| row.receipt_id == receipt.receipt_id);
        named |= row.is_some();
        let valid = match node_of(&catalog, node) {
            Some(node) => study_matches(receipt, node, row),
            None => {
                row.is_none()
                    && !matches!(
                        receipt.outcome,
                        OrganizerOutcome::DoctrineStudied | OrganizerOutcome::DoctrineDeclared
                    )
            }
        };
        if !valid {
            return Err(OrganizerError::InvalidState);
        }
    }
    if entries.doctrine_study.is_some() && !named {
        return Err(OrganizerError::InvalidState);
    }
    Ok(())
}

/// Check that the retained journal's study records, replayed from the first period, leave exactly
/// the hours the book keeps: each record starts from the hours the earlier records left its node,
/// an adoption uses them up, and an adoption with no record found none.
pub(super) fn validate_study_history(
    state: &OrganizerState,
    periods: &[OrganizerPeriodJournalEntries],
) -> Result<(), OrganizerError> {
    let catalog = crate::doctrine_tree_catalog();
    let mut running = BTreeMap::<TreeNodeId, u64>::new();
    for entries in periods {
        for receipt in entries.receipts() {
            let (OrganizerChoice::DeclareDoctrine { node }, OrganizerOutcome::DoctrineDeclared) =
                (receipt.choice, receipt.outcome)
            else {
                continue;
            };
            let recorded = entries
                .doctrine_study
                .as_ref()
                .is_some_and(|row| row.receipt_id == receipt.receipt_id);
            let node = node_of(&catalog, node).ok_or(OrganizerError::InvalidState)?;
            if !recorded && running.contains_key(&node.id) {
                return Err(OrganizerError::InvalidState);
            }
        }
        let Some(row) = &entries.doctrine_study else {
            continue;
        };
        let node = catalog.get(&row.node).ok_or(OrganizerError::InvalidState)?;
        if running.get(&row.node).copied().unwrap_or(0) != row.hours_before {
            return Err(OrganizerError::InvalidState);
        }
        let after = row
            .hours_before
            .checked_add(row.hours_paid)
            .ok_or(OrganizerError::Arithmetic)?;
        if after == node.cost.hours {
            running.remove(&row.node);
        } else {
            running.insert(row.node.clone(), after);
        }
    }
    let kept: BTreeMap<TreeNodeId, u64> = state
        .doctrine
        .iter()
        .flat_map(|book| &book.study)
        .map(|row| (row.node.clone(), row.hours_paid))
        .collect();
    if running == kept {
        Ok(())
    } else {
        Err(OrganizerError::InvalidState)
    }
}

/// Check the period's upkeep receipt: present only where the campaign plays the tree, its hours one
/// use of the organizer's own actor, and something paid or lapsed.
pub(super) fn validate_receipt(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
) -> Result<(), OrganizerError> {
    validate_payment(config, entries)?;
    validate_study(entries)?;
    if config.doctrine.is_none() && entries.doctrine_study.is_some() {
        return Err(OrganizerError::InvalidState);
    }
    let Some(receipt) = &entries.doctrine else {
        return Ok(());
    };
    let used = receipt.time_use.iter().try_fold(0_u64, |sum, row| {
        sum.checked_add(row.hours).ok_or(OrganizerError::Arithmetic)
    })?;
    if config.doctrine.is_none()
        || receipt.time_use.len() > 1
        || receipt
            .time_use
            .iter()
            .any(|row| row.actor_id != config.controlled_actor_id || row.hours == 0)
        || used != receipt.upkeep_hours
        || (receipt.upkeep_hours == 0 && receipt.lapsed.is_empty())
    {
        return Err(OrganizerError::InvalidState);
    }
    Ok(())
}

/// Whether a receipt reports a declaration's outcome for a choice that declared nothing.
pub(super) const fn outcome_without_declaration(receipt: &OrganizerReceipt) -> bool {
    matches!(
        receipt.outcome,
        OrganizerOutcome::DoctrineDeclared
            | OrganizerOutcome::DoctrineStudied
            | OrganizerOutcome::DoctrineNotDeclared
            | OrganizerOutcome::DoctrineFundsShort
    ) && !matches!(receipt.choice, OrganizerChoice::DeclareDoctrine { .. })
}
