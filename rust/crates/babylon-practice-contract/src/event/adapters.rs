//! Events written from the existing actors' receipts: the organizer and City PD.
//!
//! Each adapter fills only the fields its receipt carries. A field the receipt
//! does not carry (draws, written effects) stays empty. Only an act
//! of agitation and a canvass carry a site: the hex its receipt's choice names.

use super::{
    CausalEvent, EventActor, EventCause, EventCost, EventError, EventKind, EventPractice,
    EventTarget, GridCell, OrganizerActParties,
};
use crate::{
    CityPdDecision, CityPdDecisionReceipt, CityPdReceipt, OrganizerChoice, OrganizerOutcome,
    OrganizerPeriodJournalEntries, OrganizerReceipt, PracticeId,
};

/// One act and the outcome it caused, if the engine has written it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActEvents {
    pub act: CausalEvent,
    /// Caused by `act`. Absent when the act resolved nothing.
    pub outcome: Option<CausalEvent>,
}

/// The practice and 3x3 cell an organizer choice files into (reference
/// section 3.4). Standing-work controls are not practices and file nowhere.
#[must_use]
pub const fn organizer_choice_practice(choice: OrganizerChoice) -> Option<(PracticeId, GridCell)> {
    match choice {
        OrganizerChoice::Inquiry(_) => Some((
            PracticeId::Investigate,
            GridCell {
                row: GridCell::ROW_MANAGE_RESOURCES,
                column: GridCell::COLUMN_OTHER_ACTORS,
            },
        )),
        // A contact at another workplace of the county is the same verb as the workplace contact
        // (ADR360 R1). A canvass is the organizer's contact at a door: Organize, a base practice,
        // so every doctrine line may run a campaign (elections and government design C.1, C.4).
        OrganizerChoice::Reinforce
        | OrganizerChoice::OrganizeAt { .. }
        | OrganizerChoice::MeetTenants { .. }
        | OrganizerChoice::MeetOwners { .. }
        | OrganizerChoice::StandAtDoors { .. }
        | OrganizerChoice::TakeIn
        | OrganizerChoice::Canvass { .. }
        | OrganizerChoice::ReviewContact(_)
        | OrganizerChoice::InviteToHearing(_) => Some((
            PracticeId::Organize,
            GridCell {
                row: GridCell::ROW_PROJECT_POWER,
                column: GridCell::COLUMN_POPULATION,
            },
        )),
        // Agitation projects power at the population (reference section 3.4).
        OrganizerChoice::Agitate { .. } => Some((
            PracticeId::Agitate,
            GridCell {
                row: GridCell::ROW_PROJECT_POWER,
                column: GridCell::COLUMN_POPULATION,
            },
        )),
        // An engagement aims force at the State's forces, another actor: the Damage verb, the
        // design's armed struggle (reference section 3.4).
        OrganizerChoice::Engage(_) => Some((
            PracticeId::Damage,
            GridCell {
                row: GridCell::ROW_PROJECT_POWER,
                column: GridCell::COLUMN_OTHER_ACTORS,
            },
        )),
        // Collect gathers contributions for aid; the organizer's own intent files it as mutual aid.
        OrganizerChoice::Collect | OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid => {
            Some((
                PracticeId::MutualAid,
                GridCell {
                    row: GridCell::ROW_MANAGE_RESOURCES,
                    column: GridCell::COLUMN_POPULATION,
                },
            ))
        }
        // The tenants' strike aims power at the landlord and is Organize, as its intent files it (ADR430).
        OrganizerChoice::CallRentStrike { .. } => Some((
            PracticeId::Organize,
            GridCell {
                row: GridCell::ROW_PROJECT_POWER,
                column: GridCell::COLUMN_OTHER_ACTORS,
            },
        )),
        // A strike aims power at the employer, another actor; no ruling places it more exactly (ADR340 D2).
        OrganizerChoice::CallStrike { .. } => Some((
            PracticeId::Strike,
            GridCell {
                row: GridCell::ROW_PROJECT_POWER,
                column: GridCell::COLUMN_OTHER_ACTORS,
            },
        )),
        // Withdrawing a call is the organization pausing what it keeps standing, as PauseStanding is.
        // A declaration files as its node, not as a practice: `organizer_choice_tree_node` names it.
        // The campaign's other acts file in their cells with no practice, because the practice
        // list is closed and pinned: `organizer_choice_cell` names their cells.
        OrganizerChoice::Hold
        | OrganizerChoice::PauseStanding
        | OrganizerChoice::ResumeStanding
        | OrganizerChoice::WithdrawStrike
        | OrganizerChoice::EndRentStrike { .. }
        | OrganizerChoice::DeclareDoctrine { .. }
        | OrganizerChoice::DeclareCampaign { .. }
        | OrganizerChoice::FileCandidacy { .. }
        | OrganizerChoice::SendMembers { .. }
        | OrganizerChoice::SendToPrison { .. }
        | OrganizerChoice::MoveBill { .. } => None,
    }
}

/// The 3x3 cell an organizer choice files into: its practice's cell, the doctrine cell for a
/// declaration, and for the campaign's acts with no practice their own cells (elections and
/// government design C.1). Standing-work controls file nowhere.
#[must_use]
pub const fn organizer_choice_cell(choice: OrganizerChoice) -> Option<GridCell> {
    if let Some((_, cell)) = organizer_choice_practice(choice) {
        return Some(cell);
    }
    let (row, column) = match choice {
        OrganizerChoice::DeclareDoctrine { .. } => return Some(crate::DOCTRINE_ADOPTION_CELL),
        // The organization builds itself as a party: its programme.
        OrganizerChoice::DeclareCampaign { .. } => (
            GridCell::ROW_BUILD_ORGANIZATION,
            GridCell::COLUMN_ORGANIZATION,
        ),
        // A filing builds the organization's standing before the county's body, another actor.
        OrganizerChoice::FileCandidacy { .. } => (
            GridCell::ROW_BUILD_ORGANIZATION,
            GridCell::COLUMN_OTHER_ACTORS,
        ),
        // The members' orders manage the organization's own hours.
        OrganizerChoice::SendMembers { .. } | OrganizerChoice::SendToPrison { .. } => (
            GridCell::ROW_MANAGE_RESOURCES,
            GridCell::COLUMN_ORGANIZATION,
        ),
        // A motion projects power through the county's body.
        OrganizerChoice::MoveBill { .. } => {
            (GridCell::ROW_PROJECT_POWER, GridCell::COLUMN_OTHER_ACTORS)
        }
        _ => return None,
    };
    Some(GridCell { row, column })
}

/// The hex an organizer choice happens at. Only agitation and a canvass name one; no other choice
/// carries a hex.
#[must_use]
pub const fn organizer_choice_site(choice: OrganizerChoice) -> Option<u64> {
    match choice {
        OrganizerChoice::Agitate { site } | OrganizerChoice::Canvass { site } => Some(site),
        OrganizerChoice::Engage(engagement) => Some(engagement.site),
        OrganizerChoice::Inquiry(_)
        | OrganizerChoice::Collect
        | OrganizerChoice::LocalAid
        | OrganizerChoice::RemoteAid
        | OrganizerChoice::Reinforce
        | OrganizerChoice::Hold
        | OrganizerChoice::PauseStanding
        | OrganizerChoice::ResumeStanding
        | OrganizerChoice::InviteToHearing(_)
        | OrganizerChoice::ReviewContact(_)
        | OrganizerChoice::CallStrike { .. }
        | OrganizerChoice::WithdrawStrike
        | OrganizerChoice::OrganizeAt { .. }
        | OrganizerChoice::MeetTenants { .. }
        | OrganizerChoice::MeetOwners { .. }
        | OrganizerChoice::StandAtDoors { .. }
        | OrganizerChoice::TakeIn
        | OrganizerChoice::CallRentStrike { .. }
        | OrganizerChoice::EndRentStrike { .. }
        | OrganizerChoice::DeclareDoctrine { .. }
        | OrganizerChoice::DeclareCampaign { .. }
        | OrganizerChoice::FileCandidacy { .. }
        | OrganizerChoice::SendMembers { .. }
        | OrganizerChoice::SendToPrison { .. }
        | OrganizerChoice::MoveBill { .. } => None,
    }
}

/// The doctrine node an organizer choice declares, by the identity its adoption act carries. Only a
/// declaration names one.
#[must_use]
pub const fn organizer_choice_tree_node(choice: OrganizerChoice) -> Option<[u8; 32]> {
    match choice {
        OrganizerChoice::DeclareDoctrine { node } => Some(node),
        _ => None,
    }
}

/// The whole hour cost of the node a receipt adopted, or `None` for a receipt that adopted nothing.
/// A node studied over several periods is adopted in the last of them, and its adoption costs every
/// hour the periods paid, not only the last period's (the Director's ruling of 2026-12-12).
fn adopted_hours(receipt: &OrganizerReceipt) -> Option<u64> {
    if receipt.outcome != OrganizerOutcome::DoctrineDeclared {
        return None;
    }
    let node = organizer_choice_tree_node(receipt.choice)?;
    crate::doctrine_tree_catalog()
        .nodes()
        .find(|candidate| candidate.identity() == node)
        .map(|candidate| candidate.cost.hours)
}

/// The act an organizer receipt records and the outcome it caused.
///
/// `order_digest` is the digest of the order that produced the receipt; it is
/// the act's one cause. The act takes `ordinal` in the receipt's period and the
/// outcome the next ordinal. The cost holds the hours spent, or for an adoption
/// the node's whole hour cost however many periods of study paid it, and the money the
/// act paid: from `entries`, the period's evidence, the price of its doctrine
/// payment (PER-409) or the fee of its filing, where it names this receipt, so a
/// declaration of a node with a money price and a filing show what they cost.
/// Every other act moves no money of the organization. `parties` names to whom or
/// what each choice is done.
///
/// # Errors
///
/// Returns [`EventError::Arithmetic`] when `ordinal` is the last one.
pub fn organizer_receipt_events(
    receipt: &OrganizerReceipt,
    entries: Option<&OrganizerPeriodJournalEntries>,
    parties: &OrganizerActParties<'_>,
    order_digest: [u8; 32],
    ordinal: u32,
) -> Result<ActEvents, EventError> {
    let filed = organizer_choice_practice(receipt.choice);
    let declared = organizer_choice_tree_node(receipt.choice);
    let doctrine = entries
        .and_then(|entries| entries.doctrine_payment.as_ref())
        .filter(|payment| payment.receipt_id == receipt.receipt_id)
        .map(|payment| payment.amount_micros);
    let fee = entries
        .and_then(|entries| entries.campaign_payment.as_ref())
        .filter(|payment| payment.receipt_id == receipt.receipt_id)
        .map(|payment| payment.amount_micros);
    let act = CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::Organization(receipt.actor_id)),
        // A declaration is the adoption act of its node: it files in the doctrine cell of the 3x3.
        cell: organizer_choice_cell(receipt.choice),
        practice: filed
            .map(|(practice, _)| EventPractice::Practice(practice))
            .or(declared.map(EventPractice::TreeNode)),
        target: Some(parties.target(receipt)),
        site: organizer_choice_site(receipt.choice),
        causes: vec![EventCause::Decision(order_digest)],
        draws: vec![],
        writes: vec![],
        cost: EventCost {
            hours: adopted_hours(receipt).unwrap_or(receipt.hours_spent),
            money_micros: doctrine.or(fee).unwrap_or(0),
        },
        period: receipt.period,
        ordinal,
    };
    let outcome = outcome_of(
        &act,
        receipt.period,
        next_ordinal(ordinal)?,
        format!("organizer/{:?}", receipt.outcome),
    );
    Ok(ActEvents {
        act,
        outcome: Some(outcome),
    })
}

/// The act a City PD decision receipt records and, when it selected a case,
/// the outcome its resolution receipt records.
///
/// The decision receipt's own identity is the act's one cause. Repression has
/// no `PracticeId` and sits outside the player's grid, so practice and cell
/// stay empty. The cost is the attendance hours and wage the resolution paid;
/// without a resolution it is zero.
///
/// With a resolution, the act takes `act_ordinal` and the outcome
/// `outcome_ordinal`, both in the resolve period, so `outcome_ordinal` must
/// come after `act_ordinal`. The event store commits per period and City PD
/// decides in the period before, so the act is filed where it resolves; its
/// cause still points back at that earlier decision. Without a resolution the
/// act stays in the decision's period.
///
/// A visit is done to `visited`, the workplace the intent names by its subject.
/// A decision that selected no case is an act on the agency itself.
///
/// # Errors
///
/// Returns [`EventError::InputMismatch`] when a resolution is given for a
/// decision that selected no case, or names a different intent, actor or
/// campaign.
pub fn city_pd_events(
    decision: &CityPdDecisionReceipt,
    resolution: Option<&CityPdReceipt>,
    visited: EventTarget,
    act_ordinal: u32,
    outcome_ordinal: u32,
) -> Result<ActEvents, EventError> {
    if let Some(receipt) = resolution {
        let CityPdDecision::Selected(intent) = &decision.decision else {
            return Err(EventError::InputMismatch);
        };
        if receipt.intent_id != intent.intent_id
            || receipt.actor_id != decision.actor_id
            || receipt.campaign_id != decision.campaign_id
        {
            return Err(EventError::InputMismatch);
        }
    }
    let act = CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::StateApparatus(decision.actor_id)),
        cell: None,
        practice: None,
        target: Some(match decision.decision {
            CityPdDecision::Selected(_) => visited,
            _ => EventTarget::Actor(EventActor::StateApparatus(decision.actor_id)),
        }),
        site: None,
        causes: vec![EventCause::Decision(decision.decision_id)],
        draws: vec![],
        writes: vec![],
        cost: resolution.map_or_else(EventCost::default, |receipt| EventCost {
            hours: receipt.attendance_hours,
            money_micros: receipt.wage_micros,
        }),
        period: resolution.map_or(decision.period, |receipt| receipt.resolve_period),
        ordinal: act_ordinal,
    };
    let outcome = resolution.map(|receipt| {
        outcome_of(
            &act,
            receipt.resolve_period,
            outcome_ordinal,
            format!("city-pd/{:?}", receipt.outcome),
        )
    });
    Ok(ActEvents { act, outcome })
}

/// An outcome caused by `act`, naming what the engine wrote as `written`.
fn outcome_of(act: &CausalEvent, period: u64, ordinal: u32, written: String) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes: vec![EventCause::Event(act.event_id())],
        draws: vec![],
        writes: vec![written],
        cost: EventCost::default(),
        period,
        ordinal,
    }
}

fn next_ordinal(ordinal: u32) -> Result<u32, EventError> {
    ordinal.checked_add(1).ok_or(EventError::Arithmetic)
}
