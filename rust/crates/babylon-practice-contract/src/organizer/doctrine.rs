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
//! the payer, the price and the declaration receipt: the tick moves that money. Until the tick moves
//! it, the live tick supplies no money, so no live declaration of a money node succeeds.
//!
//! What the line changes: agitation and the strike are not in the base loop, so an organization that
//! plays the tree may take them only once a held node opens them. A node never writes a number.

use serde::{Deserialize, Serialize};

use super::nonnegative_decimal_i128;
use super::time_resources::OrganizerPeriodTimeResources;
use super::{
    OrganizerChoice, OrganizerConfig, OrganizerError, OrganizerOutcome, OrganizerParticipant,
    OrganizerPeriodJournalEntries, OrganizerReceipt, OrganizerRefusal, OrganizerState,
    OrganizerTimeUse,
};
use crate::{
    AdoptionRefusal, EventCost, PracticeId, PracticeTargetTag, TreeCatalog, TreeHolding, TreeNode,
    TreeNodeId,
};

/// The campaign plays the doctrine tree (PER-403). The tree's nodes, costs and upkeep are the authored
/// catalog, so the terms carry no number.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerDoctrineTerms {}

/// One held node and the period the organization declared it: a row of its chronology.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoctrineAdoption {
    pub node: TreeNodeId,
    pub adopted_period: u64,
}

/// The organization's doctrine holding: the nodes it holds, in the order it declared them. One node is
/// declared a period, so the periods strictly increase and every node follows its requirements.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoctrineBook {
    adoptions: Vec<DoctrineAdoption>,
}

impl DoctrineBook {
    /// The held nodes with their adoption periods, in adoption order.
    #[must_use]
    pub fn adoptions(&self) -> &[DoctrineAdoption] {
        &self.adoptions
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
        }
        .holding(catalog)
        .ok()
    }

    /// Why the organization cannot declare the node `identity` names now, as admission will refuse
    /// it, or `None` when it can: an unknown node, one already held, a missing requirement, an
    /// excluding node, a money price with no account to pay it, or more hours than the upkeep leaves
    /// of the standing hours. Whether the account holds the price is known only when the period
    /// resolves.
    #[must_use]
    pub fn declaration_refusal(&self, identity: [u8; 32]) -> Option<OrganizerRefusal> {
        let catalog = crate::doctrine_tree_catalog();
        let Some(holding) = self.holding(&catalog) else {
            return Some(OrganizerRefusal::InvalidCommand);
        };
        declaration_refusal(&catalog, &holding, identity, self.organization_account_id).or_else(
            || {
                let cost = node_of(&catalog, identity).map_or(0, |node| node.cost.hours);
                (cost > self.hours_available.saturating_sub(self.upkeep_hours))
                    .then_some(OrganizerRefusal::InsufficientCommittedTime)
            },
        )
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

/// The hours the body's household still has in `resources`, within the body's standing hours.
fn free_hours(
    config: &OrganizerConfig,
    resources: &OrganizerPeriodTimeResources,
) -> Result<u64, OrganizerError> {
    let body = body(config)?;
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
    Ok(capacity.available.min(body.available_hours))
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
    book.holding(&catalog).map(|_| ())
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
        upkeep_hours: upkeep_hours(&crate::doctrine_tree_catalog(), book)?,
        hours_available: body(config)?.available_hours,
        organization_account_id: organization_account(config),
    }))
}

/// The organizer hours a declaration costs: the node's adoption hours. An identity that names no node
/// costs nothing and is refused as no command.
pub(super) fn declaration_hours(choice: OrganizerChoice) -> u64 {
    let OrganizerChoice::DeclareDoctrine { node } = choice else {
        return 0;
    };
    node_of(&crate::doctrine_tree_catalog(), node).map_or(0, |node| node.cost.hours)
}

/// The body's standing hours a declaration may use: what the held nodes' upkeep leaves.
pub(super) fn hours_after_upkeep(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<u64, OrganizerError> {
    let upkeep = match &state.doctrine {
        Some(book) => upkeep_hours(&crate::doctrine_tree_catalog(), book)?,
        None => 0,
    };
    Ok(body(config)?.available_hours.saturating_sub(upkeep))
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
    identity: [u8; 32],
    account: Option<[u8; 32]>,
) -> Option<OrganizerRefusal> {
    let Some(node) = node_of(catalog, identity) else {
        return Some(OrganizerRefusal::InvalidCommand);
    };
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
        return declaration_refusal(&catalog, &holding, node, organization_account(config));
    }
    let (practice, target) = gated_pair(config, choice)?;
    (!crate::doctrine_opens(&catalog, &holding, practice, target))
        .then_some(OrganizerRefusal::DoctrineLineMissing)
}

/// Pay the held nodes' upkeep for `period` from the body's hours in `resources`, before the period's
/// act. A node that cannot be paid lapses with every node that needs it. A book that holds nothing
/// writes no receipt.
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
    let catalog = crate::doctrine_tree_catalog();
    let holding = book.holding(&catalog)?;
    let available = EventCost {
        hours: free_hours(config, resources)?,
        money_micros: 0,
    };
    let settlement = crate::settle_upkeep(&catalog, &holding, available);
    book.adoptions
        .retain(|row| settlement.holding.contains(&row.node));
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

/// Resolve the declaration of the node `identity` names: adopt it, spend its hours from what the
/// body has left and owe its money price from the organization's account, or write why not and
/// spend nothing. The hours are judged before the money.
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
    let holding = book.holding(&catalog)?;
    let account = organization_account(config);
    let price = node.cost.money_micros;
    let unlimited = EventCost {
        hours: u64::MAX,
        money_micros: price,
    };
    receipt.outcome = match crate::check_adoption(&catalog, &holding, &node.id, unlimited) {
        // The upkeep of this period let a requirement lapse after the order was admitted.
        Err(_) => OrganizerOutcome::DoctrineNotDeclared,
        Ok(()) if node.cost.hours > free_hours(config, supply.resources)? => {
            OrganizerOutcome::InsufficientTime
        }
        Ok(()) if price > 0 && (account.is_none() || supply.funds_micros < price) => {
            OrganizerOutcome::DoctrineFundsShort
        }
        Ok(()) => {
            book.adoptions.push(DoctrineAdoption {
                node: node.id.clone(),
                adopted_period: supply.period,
            });
            receipt.hours_spent = node.cost.hours;
            receipt.time_use = draw(config, supply.resources, node.cost.hours)?;
            if price > 0 {
                entries.doctrine_payment = Some(OrganizerDoctrinePayment {
                    receipt_id: receipt.receipt_id,
                    payer_account_id: account.ok_or(OrganizerError::InvalidState)?,
                    node: node.id.clone(),
                    amount_micros: price,
                });
            }
            OrganizerOutcome::DoctrineDeclared
        }
    };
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

/// Check the period's upkeep receipt: present only where the campaign plays the tree, its hours one
/// use of the organizer's own actor, and something paid or lapsed.
pub(super) fn validate_receipt(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
) -> Result<(), OrganizerError> {
    validate_payment(config, entries)?;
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
            | OrganizerOutcome::DoctrineNotDeclared
            | OrganizerOutcome::DoctrineFundsShort
    ) && !matches!(receipt.choice, OrganizerChoice::DeclareDoctrine { .. })
}
