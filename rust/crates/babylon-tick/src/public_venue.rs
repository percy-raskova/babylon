//! Evidence joins for the independently published public workplace desk.
//! The caller must provide evidence from an admitted committed period.
use babylon_kernel::content_digest;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AgencyObservationFundingReceipt, CircuitAccounting, HouseholdTimeAccounting,
    MaterialCircuitState, MoneyTransferReceipt, WageAccrualReceipt,
};
use babylon_practice_contract::{
    CityPdCase, CityPdConfig, CityPdIntent, OrganizerChoice, OrganizerCommitment, OrganizerConfig,
    OrganizerMeetingReceipt, OrganizerOutcome, OrganizerPartnerResponse,
    OrganizerPeriodJournalEntries, OrganizerReceipt, OrganizerState, OrganizerTimeBindingMode,
    PublicVenueHistory, PublicVenuePolicy, PublicVenueRecord, PublicVenueRecordKind,
};
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FmtResult};

use crate::material_world::AgencyPaidReceipt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicVenueEvidenceError {
    InvalidPolicy,
    InvalidOrganizerEvidence,
    MissingHouseholdDebit,
    InvalidPaidEvidence,
    InvalidPublicationAccess,
}
impl Display for PublicVenueEvidenceError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "public venue evidence: {self:?}")
    }
}
impl std::error::Error for PublicVenueEvidenceError {}

/// Publish only the minimal contact fact after the organizer and time close.
///
/// Inputs must come from the same admitted committed period, or its retained
/// authenticated evidence. This verifies their exact joins; it does not turn
/// arbitrary copied rows into evidence that a commit happened.
///
/// # Errors
/// Refuses foreign policy, absent contact, or any missing/mismatched debit.
pub fn publish_public_contact(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    commitment: &OrganizerCommitment,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    let receipt_id = committed_receipt_id(config, commitment, entries, |choice| {
        choice == OrganizerChoice::Reinforce
    })?;
    committed_contact_record(policy, config, organizer, entries, closed, receipt_id)
}

/// The receipt identity of the one receipt of `entries` that resolved `commitment`, when the
/// commitment is this campaign's own and `admits` its choice.
fn committed_receipt_id(
    config: &OrganizerConfig,
    commitment: &OrganizerCommitment,
    entries: &OrganizerPeriodJournalEntries,
    admits: impl Fn(OrganizerChoice) -> bool,
) -> Result<[u8; 32], PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::InvalidOrganizerEvidence as Invalid;
    babylon_practice_contract::validate_organizer_commitment(commitment).map_err(|_| Invalid)?;
    let command = &commitment.command;
    if command.campaign_id != config.campaign_id
        || command.actor_id != config.controlled_actor_id
        || command.authority_id != config.input_authority_id
        || command.content_digest != config.content_digest
        || command.resource_digest
            != babylon_practice_contract::organizer_resource_digest().map_err(|_| Invalid)?
        || !admits(command.choice)
        || commitment.resolves_period != entries.period
    {
        return Err(Invalid);
    }
    let receipt_id = babylon_practice_contract::organizer_receipt_id(
        config.campaign_id,
        config.controlled_actor_id,
        entries.period,
        commitment.commitment_id,
    )
    .map_err(|_| Invalid)?;
    if entries
        .receipts
        .iter()
        .filter(|receipt| {
            receipt.receipt_id == receipt_id
                && receipt.commitment_id == Some(commitment.commitment_id)
        })
        .count()
        != 1
    {
        return Err(Invalid);
    }
    Ok(receipt_id)
}

/// Check the policy, the organizer's pair and the period's entries against each other, and that
/// the entries are of the period `closed` closed.
fn committed_period(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
) -> Result<(), PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::{InvalidOrganizerEvidence as Invalid, InvalidPolicy};
    policy.validate().map_err(|_| InvalidPolicy)?;
    babylon_practice_contract::validate_organizer_pair(config, organizer).map_err(|_| Invalid)?;
    babylon_practice_contract::validate_organizer_period_entries(config, entries)
        .map_err(|_| Invalid)?;
    if policy.campaign_id != config.campaign_id
        || policy.workplace_id != config.workplace_id
        || policy.controlled_actor_id != config.controlled_actor_id
        || policy.committee_actor_id != config.workplace_partner.actor_id
        || policy.committee_authority_id != config.workplace_partner.authority_id
        || policy.organizer_content_digest != config.content_digest
    {
        return Err(InvalidPolicy);
    }
    if organizer.period != entries.period || entries.period.checked_add(1) != Some(closed.period) {
        return Err(Invalid);
    }
    Ok(())
}

/// The one receipt `receipt_id` of the committed period, after the policy, the organizer's
/// pair and the period's entries are checked against each other and the receipt against its
/// own derived identity.
fn committed_receipt<'a>(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    entries: &'a OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
    receipt_id: [u8; 32],
) -> Result<&'a OrganizerReceipt, PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::InvalidOrganizerEvidence as Invalid;
    committed_period(policy, config, organizer, entries, closed)?;
    let matches: Vec<_> = entries
        .receipts
        .iter()
        .filter(|r| r.receipt_id == receipt_id)
        .collect();
    let [receipt] = matches.as_slice() else {
        return Err(Invalid);
    };
    babylon_practice_contract::validate_organizer_receipt(receipt).map_err(|_| Invalid)?;
    let commitment_id = receipt
        .commitment_id
        .filter(|id| *id != [0; 32])
        .ok_or(Invalid)?;
    let expected_id = babylon_practice_contract::organizer_receipt_id(
        config.campaign_id,
        config.controlled_actor_id,
        entries.period,
        commitment_id,
    )
    .map_err(|_| Invalid)?;
    if receipt.receipt_id != expected_id
        || receipt.actor_id != config.controlled_actor_id
        || receipt.period != entries.period
        || receipt.standing_work
    {
        return Err(Invalid);
    }
    Ok(receipt)
}

// This checks joins against the original committed occurrence, but the caller
// supplies the authority that these are the authenticated original records.
fn committed_contact_record(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
    receipt_id: [u8; 32],
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::InvalidOrganizerEvidence as Invalid;
    let receipt = committed_receipt(policy, config, organizer, entries, closed, receipt_id)?;
    let expected_id = receipt.receipt_id;
    let expected_product = babylon_practice_contract::organizer_contact_product_id(
        expected_id,
        config.controlled_actor_id,
        config.workplace_partner.actor_id,
        entries.period,
    )
    .map_err(|_| Invalid)?;
    if receipt.choice != OrganizerChoice::Reinforce
        || receipt.outcome != OrganizerOutcome::ContactCompleted
        || receipt.partner_actor_id != Some(config.workplace_partner.actor_id)
        || receipt.partner_response != OrganizerPartnerResponse::Participated
        || receipt.contact_product_id != Some(expected_product)
        || receipt.hours_spent != config.contact_hours
        || organizer
            .contact_products
            .iter()
            .filter(|p| {
                p.product_id == expected_product
                    && p.receipt_id == expected_id
                    && p.actor_id == config.controlled_actor_id
                    && p.partner_actor_id == config.workplace_partner.actor_id
                    && p.produced_period == entries.period
            })
            .count()
            != 1
    {
        return Err(Invalid);
    }
    validate_debits(
        config,
        organizer,
        receipt,
        closed,
        DebitedHours {
            actor: config.contact_hours,
            partner: config.partner_response_hours,
        },
    )?;
    contact_record(policy, entries.period, receipt.receipt_id, expected_product)
}

/// The venue's record of the contact of `period` that `receipt_id` completed with the product
/// `contact_product_id`. It is not occurrence proof: [`publish_public_contact`] checks that.
///
/// # Errors
/// Refuses a malformed policy or publication field.
pub(crate) fn contact_record(
    policy: &PublicVenuePolicy,
    period: u64,
    receipt_id: [u8; 32],
    contact_product_id: [u8; 32],
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    PublicVenueRecord::from_policy(
        policy,
        period,
        PublicVenueRecordKind::ContactCompleted {
            organizer_receipt_id: receipt_id,
            contact_product_id,
        },
    )
    .map_err(|_| PublicVenueEvidenceError::InvalidPolicy)
}

/// Publish the agitation the organizer held, after the organizer and time close.
///
/// Agitation addresses a class in the open, so the venue's record of it carries the
/// organizer's receipt and the hex and nothing of the organization's members. Inputs must
/// come from the same admitted committed period, as for [`publish_public_contact`].
///
/// # Errors
/// Refuses foreign policy, an act that was not held, or any missing/mismatched debit.
pub fn publish_public_agitation(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    commitment: &OrganizerCommitment,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    let receipt_id = committed_receipt_id(config, commitment, entries, |choice| {
        matches!(choice, OrganizerChoice::Agitate { .. })
    })?;
    committed_agitation_record(policy, config, organizer, entries, closed, receipt_id)
}

// As `committed_contact_record`: the caller supplies the authority that these are the
// authenticated original records.
fn committed_agitation_record(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
    receipt_id: [u8; 32],
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::InvalidOrganizerEvidence as Invalid;
    let receipt = committed_receipt(policy, config, organizer, entries, closed, receipt_id)?;
    let terms = config.agitation.as_ref().ok_or(Invalid)?;
    let OrganizerChoice::Agitate { site } = receipt.choice else {
        return Err(Invalid);
    };
    if receipt.outcome != OrganizerOutcome::AgitationHeld
        || !terms.is_legal_site(site)
        || receipt.partner_actor_id.is_some()
        || receipt.partner_response != OrganizerPartnerResponse::NotRequested
        || receipt.contact_product_id.is_some()
        || receipt.hours_spent != terms.agitation_hours
    {
        return Err(Invalid);
    }
    validate_debits(
        config,
        organizer,
        receipt,
        closed,
        DebitedHours {
            actor: terms.agitation_hours,
            partner: 0,
        },
    )?;
    agitation_record(policy, entries.period, receipt.receipt_id, site)
}

/// The venue's record of the agitation of `period` that `receipt_id` held at the hex `site`.
/// It is not occurrence proof: [`publish_public_agitation`] checks that.
///
/// # Errors
/// Refuses a malformed policy or publication field.
fn agitation_record(
    policy: &PublicVenuePolicy,
    period: u64,
    receipt_id: [u8; 32],
    site: u64,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    PublicVenueRecord::from_policy(
        policy,
        period,
        PublicVenueRecordKind::AgitationHeld {
            organizer_receipt_id: receipt_id,
            site,
        },
    )
    .map_err(|_| PublicVenueEvidenceError::InvalidPolicy)
}

/// Publish the strike the organizer called, after the organizer and time close.
///
/// A call is public from the period it is put, whatever the State holds, so the venue's record
/// of it carries the organizer's receipt and nothing else; what the call asks stays the
/// organization's own record. Inputs must come from the same admitted committed period, as for
/// [`publish_public_contact`].
///
/// # Errors
/// Refuses foreign policy, a call that was not put, or any missing/mismatched debit.
pub fn publish_public_strike_call(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    commitment: &OrganizerCommitment,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    let receipt_id = committed_receipt_id(config, commitment, entries, |choice| {
        matches!(choice, OrganizerChoice::CallStrike { .. })
    })?;
    committed_strike_call_record(policy, config, organizer, entries, closed, receipt_id)
}

// As `committed_contact_record`: the caller supplies the authority that these are the
// authenticated original records.
fn committed_strike_call_record(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
    receipt_id: [u8; 32],
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::InvalidOrganizerEvidence as Invalid;
    let receipt = committed_receipt(policy, config, organizer, entries, closed, receipt_id)?;
    if !matches!(receipt.choice, OrganizerChoice::CallStrike { .. })
        || receipt.outcome != OrganizerOutcome::StrikeCalled
        || receipt.partner_actor_id.is_some()
        || receipt.partner_response != OrganizerPartnerResponse::NotRequested
        || receipt.contact_product_id.is_some()
        || receipt.hours_spent != config.contact_hours
    {
        return Err(Invalid);
    }
    validate_debits(
        config,
        organizer,
        receipt,
        closed,
        DebitedHours {
            actor: config.contact_hours,
            partner: 0,
        },
    )?;
    strike_call_record(policy, entries.period, receipt.receipt_id)
}

/// The venue's record of the strike `receipt_id` called in `period`. It is not occurrence
/// proof: [`publish_public_strike_call`] checks that.
///
/// # Errors
/// Refuses a malformed policy or publication field.
fn strike_call_record(
    policy: &PublicVenuePolicy,
    period: u64,
    receipt_id: [u8; 32],
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    PublicVenueRecord::from_policy(
        policy,
        period,
        PublicVenueRecordKind::StrikeCalled {
            organizer_receipt_id: receipt_id,
        },
    )
    .map_err(|_| PublicVenueEvidenceError::InvalidPolicy)
}

/// Publish the fight the organization had with the State's forces in the street (ADR504 R3), after the organizer
/// and time close.
///
/// A fight happens in the open, so the venue's record of it carries the organizer's receipt and nothing else; who
/// fought and how it ended stay the organization's own record. Inputs must come from the same admitted committed
/// period, as for [`publish_public_contact`].
///
/// # Errors
/// Refuses foreign policy, a fight that was refused or called off, or any missing/mismatched debit.
pub fn publish_public_street_fight(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    commitment: &OrganizerCommitment,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    let receipt_id = committed_receipt_id(config, commitment, entries, |choice| {
        matches!(choice, OrganizerChoice::Engage(_))
    })?;
    committed_street_fight_record(policy, config, organizer, entries, closed, receipt_id)
}

// As `committed_contact_record`: the caller supplies the authority that these are the
// authenticated original records.
fn committed_street_fight_record(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
    receipt_id: [u8; 32],
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::InvalidOrganizerEvidence as Invalid;
    let receipt = committed_receipt(policy, config, organizer, entries, closed, receipt_id)?;
    let terms = config.agitation.as_ref().ok_or(Invalid)?;
    if !matches!(receipt.choice, OrganizerChoice::Engage(_))
        || receipt.outcome != OrganizerOutcome::Engaged
        || !entries.fought_in_the_street()
        || receipt.partner_actor_id.is_some()
        || receipt.partner_response != OrganizerPartnerResponse::NotRequested
        || receipt.contact_product_id.is_some()
        || receipt.hours_spent != terms.agitation_hours
    {
        return Err(Invalid);
    }
    validate_debits(
        config,
        organizer,
        receipt,
        closed,
        DebitedHours {
            actor: terms.agitation_hours,
            partner: 0,
        },
    )?;
    PublicVenueRecord::from_policy(
        policy,
        entries.period,
        PublicVenueRecordKind::StreetFight {
            organizer_receipt_id: receipt.receipt_id,
        },
    )
    .map_err(|_| PublicVenueEvidenceError::InvalidPolicy)
}

/// Publish the contact the organizer made at another workplace of its county (ADR360 R8), after
/// the organizer and time close.
///
/// A contact made at a workplace is public as the workplace contact is, so the venue's record of
/// it carries the organizer's receipt and nothing else; which workplace stays the organization's
/// own record. Inputs must come from the same admitted committed period, as for
/// [`publish_public_contact`].
///
/// # Errors
/// Refuses foreign policy, a contact that was not made, or any missing/mismatched debit.
pub fn publish_public_workplace_contact(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    commitment: &OrganizerCommitment,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    let receipt_id = committed_receipt_id(config, commitment, entries, |choice| {
        matches!(choice, OrganizerChoice::OrganizeAt { .. })
    })?;
    committed_workplace_contact_record(policy, config, organizer, entries, closed, receipt_id)
}

// As `committed_contact_record`: the caller supplies the authority that these are the
// authenticated original records.
fn committed_workplace_contact_record(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
    receipt_id: [u8; 32],
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::InvalidOrganizerEvidence as Invalid;
    let receipt = committed_receipt(policy, config, organizer, entries, closed, receipt_id)?;
    if !matches!(receipt.choice, OrganizerChoice::OrganizeAt { .. })
        || receipt.outcome != OrganizerOutcome::WorkplaceContactMade
        || receipt.partner_actor_id.is_some()
        || receipt.partner_response != OrganizerPartnerResponse::NotRequested
        || receipt.contact_product_id.is_some()
        || receipt.hours_spent != config.contact_hours
    {
        return Err(Invalid);
    }
    validate_debits(
        config,
        organizer,
        receipt,
        closed,
        DebitedHours {
            actor: config.contact_hours,
            partner: 0,
        },
    )?;
    PublicVenueRecord::from_policy(
        policy,
        entries.period,
        PublicVenueRecordKind::WorkplaceContactMade {
            organizer_receipt_id: receipt.receipt_id,
        },
    )
    .map_err(|_| PublicVenueEvidenceError::InvalidPolicy)
}

/// Publish the candidacy the organization filed for a seat of the county's body (elections and
/// government design C.2, C.3), after the organizer and time close.
///
/// A filing is a public record of the county clerk, so the venue's record of it carries the
/// organizer's receipt and nothing else; which member stands, for which seat, stays the
/// organization's own record. Inputs must come from the same admitted committed period, as for
/// [`publish_public_contact`].
///
/// # Errors
/// Refuses foreign policy, a candidacy that was not filed, or any missing/mismatched debit.
pub fn publish_public_candidacy(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    commitment: &OrganizerCommitment,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    let receipt_id = committed_receipt_id(config, commitment, entries, |choice| {
        matches!(choice, OrganizerChoice::FileCandidacy { .. })
    })?;
    committed_campaign_record(policy, config, organizer, entries, closed, receipt_id)
}

/// Publish the canvass the organizer made at the neighbourhood's doors (elections and government
/// design C.2), after the organizer and time close.
///
/// A canvass knocks in the open, so the venue's record of it carries the organizer's receipt and
/// nothing else. Inputs must come from the same admitted committed period, as for
/// [`publish_public_contact`].
///
/// # Errors
/// Refuses foreign policy, a canvass that was not made, or any missing/mismatched debit.
pub fn publish_public_canvass(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    commitment: &OrganizerCommitment,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    let receipt_id = committed_receipt_id(config, commitment, entries, |choice| {
        matches!(choice, OrganizerChoice::Canvass { .. })
    })?;
    committed_campaign_record(policy, config, organizer, entries, closed, receipt_id)
}

// As `committed_contact_record`: the caller supplies the authority that these are the
// authenticated original records. A filed candidacy and a made canvass are the campaign's two
// public acts; each is the organizer's alone, on the contact hours.
fn committed_campaign_record(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
    receipt_id: [u8; 32],
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::InvalidOrganizerEvidence as Invalid;
    let receipt = committed_receipt(policy, config, organizer, entries, closed, receipt_id)?;
    let kind = match (receipt.choice, receipt.outcome) {
        (OrganizerChoice::FileCandidacy { .. }, OrganizerOutcome::CandidacyFiled) => {
            PublicVenueRecordKind::CandidacyFiled {
                organizer_receipt_id: receipt.receipt_id,
            }
        }
        (OrganizerChoice::Canvass { .. }, OrganizerOutcome::CanvassMade) => {
            PublicVenueRecordKind::CanvassMade {
                organizer_receipt_id: receipt.receipt_id,
            }
        }
        _ => return Err(Invalid),
    };
    if config.election.is_none()
        || receipt.partner_actor_id.is_some()
        || receipt.partner_response != OrganizerPartnerResponse::NotRequested
        || receipt.contact_product_id.is_some()
        || receipt.hours_spent != config.contact_hours
    {
        return Err(Invalid);
    }
    validate_debits(
        config,
        organizer,
        receipt,
        closed,
        DebitedHours {
            actor: config.contact_hours,
            partner: 0,
        },
    )?;
    PublicVenueRecord::from_policy(policy, entries.period, kind)
        .map_err(|_| PublicVenueEvidenceError::InvalidPolicy)
}

/// Publish the contacts the organization's member households made with their fellow workers at
/// their own workplaces in the period just closed (ADR363 R2, the Director's ruling of
/// 2026-12-15), after the organizer and time close.
///
/// Members who talk to the people they work beside organize in the open, as the organizer's own
/// workplace contact does, so the venue's record carries the receipt of the meeting that reports
/// the contacts and nothing else; who gave the hours and where stays the organization's own
/// record. Inputs must come from the same admitted committed period, as for
/// [`publish_public_contact`].
///
/// # Errors
/// Refuses foreign policy, a period whose meeting reports no member contact, or any
/// missing/mismatched debit of the hours the members gave.
pub fn publish_member_contacts(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    let receipt_id = entries
        .meeting
        .as_ref()
        .map(|meeting| meeting.receipt_id)
        .ok_or(PublicVenueEvidenceError::InvalidOrganizerEvidence)?;
    committed_member_contacts_record(policy, config, organizer, entries, closed, receipt_id)
}

// As `committed_contact_record`: the caller supplies the authority that these are the
// authenticated original records.
fn committed_member_contacts_record(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
    receipt_id: [u8; 32],
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::InvalidOrganizerEvidence as Invalid;
    committed_period(policy, config, organizer, entries, closed)?;
    let meeting = entries
        .meeting
        .as_ref()
        .filter(|meeting| {
            meeting.receipt_id == receipt_id
                && meeting.period == entries.period
                && !meeting.member_contacts.is_empty()
        })
        .ok_or(Invalid)?;
    validate_member_contact_debits(config, organizer, meeting, closed)?;
    PublicVenueRecord::from_policy(
        policy,
        entries.period,
        PublicVenueRecordKind::MemberContactsMade {
            organizer_receipt_id: receipt_id,
        },
    )
    .map_err(|_| PublicVenueEvidenceError::InvalidPolicy)
}

/// Check that the hours each member slice gave to the contacts `meeting` reports are one debit of
/// its group's household hours in the closed period.
fn validate_member_contact_debits(
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    meeting: &OrganizerMeetingReceipt,
    closed: &MaterialCircuitState,
) -> Result<(), PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::MissingHouseholdDebit as Debit;
    let CircuitAccounting::Monetary(economy) = &closed.accounting else {
        return Err(Debit);
    };
    let HouseholdTimeAccounting::Modeled(book) = &economy.household_time else {
        return Err(Debit);
    };
    let witness = organizer
        .last_period_time_witness
        .as_ref()
        .filter(|witness| witness.period == meeting.period)
        .ok_or(Debit)?;
    let mut ids = BTreeSet::new();
    for made in &meeting.member_contacts {
        for given in &made.hours {
            let use_id =
                babylon_practice_contract::member_contact_use_id(&made.receipt_id, given.member);
            let charged = witness
                .contribution_use_ids
                .iter()
                .filter(|id| **id == use_id)
                .count();
            let debited = book
                .contributions
                .iter()
                .filter(|row| {
                    row.period == meeting.period
                        && row.contribution.use_id == use_id
                        && row.contribution.principal_id.as_bytes() == given.household
                        && row.contribution.actor_id == config.controlled_actor_id
                        && row.contribution.hours == given.hours
                })
                .count();
            if !ids.insert(use_id) || charged != 1 || debited != 1 {
                return Err(Debit);
            }
        }
    }
    Ok(())
}

/// The hours an act debits from the households of the organizer's and the partner's bodies.
#[derive(Clone, Copy)]
struct DebitedHours {
    actor: u64,
    partner: u64,
}

/// Check that each hour `receipt` spent is one household debit of the closed period, and that
/// the organizer's and the partner's bodies gave exactly `expected`.
fn validate_debits(
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    receipt: &OrganizerReceipt,
    closed: &MaterialCircuitState,
    expected: DebitedHours,
) -> Result<(), PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::MissingHouseholdDebit as Debit;
    let period = receipt.period;
    let OrganizerTimeBindingMode::Household { bindings } = &config.time_binding else {
        return Err(Debit);
    };
    let CircuitAccounting::Monetary(economy) = &closed.accounting else {
        return Err(Debit);
    };
    let HouseholdTimeAccounting::Modeled(book) = &economy.household_time else {
        return Err(Debit);
    };
    let witness = organizer.last_period_time_witness.as_ref().ok_or(Debit)?;
    if witness.period != period {
        return Err(Debit);
    }
    let mut ids = BTreeSet::new();
    let mut actor_hours = 0_u64;
    let mut partner_hours = 0_u64;
    for usage in &receipt.time_use {
        if usage.actor_id == config.controlled_actor_id {
            actor_hours = actor_hours.checked_add(usage.hours).ok_or(Debit)?;
        } else if usage.actor_id == config.workplace_partner.actor_id {
            partner_hours = partner_hours.checked_add(usage.hours).ok_or(Debit)?;
        } else {
            return Err(Debit);
        }
        let matching: Vec<_> = bindings
            .iter()
            .filter(|b| b.contributor_id == usage.contributor_id)
            .collect();
        let [binding] = matching.as_slice() else {
            return Err(Debit);
        };
        let use_id = babylon_practice_contract::household_contribution_use_id(
            &receipt.receipt_id,
            usage.actor_id,
            usage.contributor_id,
        );
        if !ids.insert(use_id)
            || witness
                .contribution_use_ids
                .iter()
                .filter(|id| **id == use_id)
                .count()
                != 1
            || book
                .contributions
                .iter()
                .filter(|row| {
                    row.period == period
                        && row.contribution.use_id == use_id
                        && row.contribution.principal_id.as_bytes() == binding.principal_id
                        && row.contribution.actor_id == usage.actor_id
                        && row.contribution.contributor_id == usage.contributor_id
                        && row.contribution.hours == usage.hours
                })
                .count()
                != 1
        {
            return Err(Debit);
        }
    }
    if actor_hours != expected.actor || partner_hours != expected.partner {
        return Err(Debit);
    }
    Ok(())
}

/// The rows of one period's receipts that speak of its agency visits: what [`publish_paid_visit`] reads of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgencyVisitRows {
    period: u64,
    paid: Vec<AgencyPaidReceipt>,
    wages: Vec<WageAccrualReceipt>,
    payments: Vec<MoneyTransferReceipt>,
}

impl AgencyVisitRows {
    pub(crate) fn of(
        period: u64,
        paid: Vec<AgencyPaidReceipt>,
        wages: &[WageAccrualReceipt],
        transfers: &[MoneyTransferReceipt],
    ) -> Self {
        use babylon_material_circuit::MoneyTransferPurpose::WagePayment;
        let of_a_visit = |shift| paid.iter().any(|visit| visit.shift_id == shift);
        Self {
            period,
            wages: wages
                .iter()
                .filter(|wage| of_a_visit(wage.shift))
                .cloned()
                .collect(),
            payments: transfers
                .iter()
                .filter(
                    |transfer| matches!(transfer.purpose, WagePayment(shift) if of_a_visit(shift)),
                )
                .cloned()
                .collect(),
            paid,
        }
    }
}

/// A public check-in and acyclic identities of its matched material evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaidVisitPublication {
    record: PublicVenueRecord,
    visit_core_id: [u8; 32],
    shift_evidence_id: [u8; 32],
    payment_evidence_id: [u8; 32],
}

impl PaidVisitPublication {
    #[must_use]
    pub const fn record(&self) -> &PublicVenueRecord {
        &self.record
    }
    #[must_use]
    pub const fn visit_core_id(&self) -> [u8; 32] {
        self.visit_core_id
    }
    #[must_use]
    pub const fn shift_evidence_id(&self) -> [u8; 32] {
        self.shift_evidence_id
    }
    #[must_use]
    pub const fn payment_evidence_id(&self) -> [u8; 32] {
        self.payment_evidence_id
    }
}

fn field_hash(domain: &[u8], fields: &[&[u8]]) -> [u8; 32] {
    let mut bytes = domain.to_vec();
    bytes.push(0);
    for field in fields {
        bytes.extend_from_slice(field);
    }
    content_digest::sha256_of(&bytes)
}

/// Publish a check-in only from a paid, admitted original intent and case.
///
/// The caller supplies a case already authenticated against its actual source,
/// an admitted original decision and committed-period funding/receipt bytes.
/// The material decoder validates the family-37, time, wage and cash joins.
/// Identity derivation uses the matched typed fields; these are not database IDs.
///
/// # Errors
/// Refuses a foreign intent, case or policy, nonpayment, or mismatched evidence.
pub fn publish_paid_visit(
    policy: &PublicVenuePolicy,
    config: &CityPdConfig,
    intent: &CityPdIntent,
    case: &CityPdCase,
    funding: &AgencyObservationFundingReceipt,
    receipt_bytes: &[u8],
) -> Result<PaidVisitPublication, PublicVenueEvidenceError> {
    validate_paid_selection(policy, config, intent, case, funding)?;
    let decoded = crate::material_world::decode_material_receipts(receipt_bytes)
        .map_err(|_| PublicVenueEvidenceError::InvalidPaidEvidence)?;
    let rows = AgencyVisitRows::of(
        decoded.resolve_tick,
        decoded.agency_paid,
        &decoded.wage_accruals,
        &decoded.money_transfers,
    );
    publish_visit_of_rows(policy, config, intent, case, funding, &rows)
}

/// [`publish_paid_visit`] in the period that wrote the receipts: it has the rows at hand and has checked their joins.
pub(crate) fn publish_visit_of_rows(
    policy: &PublicVenuePolicy,
    config: &CityPdConfig,
    intent: &CityPdIntent,
    case: &CityPdCase,
    funding: &AgencyObservationFundingReceipt,
    rows: &AgencyVisitRows,
) -> Result<PaidVisitPublication, PublicVenueEvidenceError> {
    use babylon_material_circuit::{AccountId, MoneyLocation, MoneyTransferPurpose};
    use PublicVenueEvidenceError::{InvalidPaidEvidence as Invalid, InvalidPolicy};
    validate_paid_selection(policy, config, intent, case, funding)?;
    let input = &funding.input;
    if rows.period != intent.resolve_period {
        return Err(Invalid);
    }
    let paid: Vec<_> = rows
        .paid
        .iter()
        .filter(|r| r.intent_id == intent.intent_id)
        .collect();
    let [paid] = paid.as_slice() else {
        return Err(Invalid);
    };
    if paid.shift_id != input.shift_id
        || paid.agency != input.agency
        || paid.principal_id != input.principal_id
        || paid.labor_unit_id != input.labor_unit_id
        || paid.period != input.due_period
        || paid.hours != input.hours
        || paid.wage != funding.paid
    {
        return Err(Invalid);
    }
    let wages: Vec<_> = rows
        .wages
        .iter()
        .filter(|w| w.shift == input.shift_id)
        .collect();
    let payments: Vec<_> = rows
        .payments
        .iter()
        .filter(|t| t.purpose == MoneyTransferPurpose::WagePayment(input.shift_id))
        .collect();
    let ([wage], [payment]) = (wages.as_slice(), payments.as_slice()) else {
        return Err(Invalid);
    };
    if wage.employer != AccountId::Organization(input.agency)
        || wage.payee != AccountId::Household(input.principal_id)
        || wage.period != input.due_period
        || wage.obligated_hours != input.hours
        || wage.amount != funding.paid
        || payment.debit.location != MoneyLocation::PayrollReserve(input.shift_id)
        || payment.credit.location != MoneyLocation::Cash(AccountId::Household(input.principal_id))
        || payment.credit.delta != funding.paid
        || payment.debit.delta.micro_units().checked_neg() != Some(funding.paid.micro_units())
    {
        return Err(Invalid);
    }
    let shift_bytes = input.shift_id.as_bytes();
    let agency_bytes = input.agency.as_bytes();
    let principal_bytes = input.principal_id.as_bytes();
    let unit_bytes = input.labor_unit_id.as_bytes();
    let period_bytes = wage.period.to_be_bytes();
    let hours_bytes = wage.obligated_hours.to_be_bytes();
    let amount_bytes = wage.amount.micro_units().to_be_bytes();
    let shift_evidence_id = field_hash(
        b"babylon.public-venue.shift-evidence.v1",
        &[
            &paid.intent_id,
            &shift_bytes,
            &agency_bytes,
            &principal_bytes,
            &unit_bytes,
            &period_bytes,
            &hours_bytes,
            &amount_bytes,
        ],
    );
    let debit_bytes = payment.debit.delta.micro_units().to_be_bytes();
    let credit_bytes = payment.credit.delta.micro_units().to_be_bytes();
    let payment_evidence_id = field_hash(
        b"babylon.public-venue.payment-evidence.v1",
        &[&shift_bytes, &principal_bytes, &debit_bytes, &credit_bytes],
    );
    let visit_core_id = visit_core_identity(
        policy,
        config,
        intent,
        case,
        period_bytes,
        &shift_evidence_id,
        &payment_evidence_id,
    );
    let record = PublicVenueRecord::from_policy(
        policy,
        intent.resolve_period,
        PublicVenueRecordKind::PaidVisit { visit_core_id },
    )
    .map_err(|_| InvalidPolicy)?;
    Ok(PaidVisitPublication {
        record,
        visit_core_id,
        shift_evidence_id,
        payment_evidence_id,
    })
}

fn visit_core_identity(
    policy: &PublicVenuePolicy,
    config: &CityPdConfig,
    intent: &CityPdIntent,
    case: &CityPdCase,
    period: [u8; 8],
    shift: &[u8; 32],
    payment: &[u8; 32],
) -> [u8; 32] {
    field_hash(
        b"babylon.public-venue.paid-visit-core.v1",
        &[
            &config.campaign_id,
            &config.actor_id.to_be_bytes(),
            &case.case_id,
            &intent.intent_id,
            &policy.venue_id,
            &case.subject_id.to_be_bytes(),
            &period,
            shift,
            payment,
        ],
    )
}

fn validate_paid_selection(
    policy: &PublicVenuePolicy,
    config: &CityPdConfig,
    intent: &CityPdIntent,
    case: &CityPdCase,
    funding: &AgencyObservationFundingReceipt,
) -> Result<(), PublicVenueEvidenceError> {
    use babylon_material_circuit::AgencyAttendanceOutcome;
    use babylon_practice_contract::CityPdCaseStatus;
    use PublicVenueEvidenceError::{InvalidPaidEvidence as Invalid, InvalidPolicy};
    policy.validate().map_err(|_| InvalidPolicy)?;
    babylon_practice_contract::validate_city_pd_config(config).map_err(|_| Invalid)?;
    babylon_practice_contract::validate_city_pd_case(case).map_err(|_| Invalid)?;
    babylon_practice_contract::validate_city_pd_intent(intent).map_err(|_| Invalid)?;
    if policy.campaign_id != config.campaign_id
        || policy.agency_reader_actor_id != config.actor_id
        || policy.source_terms_digest != config.policy_source_digest
        || case.actor_id != config.actor_id
        || case.subject_id != policy.workplace_id
        || case.public_venue_id != policy.venue_id
        || case.county != config.county
        || case.status != CityPdCaseStatus::Open
        || case.acquired_period > intent.source_period
        || intent.campaign_id != config.campaign_id
        || intent.actor_id != config.actor_id
        || intent.authority_id != config.authority_id
        || intent.config_digest
            != babylon_practice_contract::city_pd_config_digest(config).map_err(|_| Invalid)?
        || intent.case_id != case.case_id
        || intent.subject_id != case.subject_id
        || intent.cost_micros != config.visit_cost_micros
    {
        return Err(Invalid);
    }
    let input = &funding.input;
    let county = std::str::from_utf8(&config.county).map_err(|_| Invalid)?;
    let location: EconomicLocation = format!("county:{county}").parse().map_err(|_| Invalid)?;
    let attendance = funding.attendance.as_ref().ok_or(Invalid)?;
    if funding.outcome != AgencyAttendanceOutcome::Paid
        || input.intent_id != intent.intent_id
        || input.shift_id
            != babylon_material_circuit::agency_shift_id(intent.resolve_period, intent.intent_id)
        || input.agency.as_bytes() != config.agency_account_id
        || input.principal_id.as_bytes() != config.investigator_household_account_id
        || input.labor_unit_id.as_bytes() != config.labor_unit_id
        || input.residence != location
        || input.due_period != intent.resolve_period
        || input.hours != config.visit_hours
        || input.hourly_rate.micro_units() != config.hourly_wage_micros
        || funding.requested.micro_units() != config.visit_cost_micros
        || funding.reserved != funding.requested
        || funding.paid != funding.requested
        || funding.cancelled.micro_units() != 0
        || funding.shortfall.micro_units() != 0
        || funding.attended_hours != input.hours
        || funding.shortfall_hours != 0
        || attendance.intent_id != input.intent_id
        || attendance.shift_id != input.shift_id
        || attendance.principal_id != input.principal_id
        || attendance.labor_unit_id != input.labor_unit_id
        || attendance.period != input.due_period
        || attendance.hours != input.hours
    {
        return Err(Invalid);
    }
    Ok(())
}

/// Original evidence supplied by the committed-period owner, not a public claim.
#[derive(Clone, Copy)]
pub enum PublicVenueSourceProof<'a> {
    InitialNotice,
    Contact {
        config: &'a OrganizerConfig,
        commitment: &'a OrganizerCommitment,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
    },
    /// Original committed contact: the host must authenticate the original
    /// envelope, marker and foundation before supplying these exact records.
    CommittedContact {
        config: &'a OrganizerConfig,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
        record: &'a PublicVenueRecord,
    },
    /// The agitation the organizer's accepted commitment held in the period just closed.
    Agitation {
        config: &'a OrganizerConfig,
        commitment: &'a OrganizerCommitment,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
    },
    /// Original committed agitation, under the same host duty as `CommittedContact`.
    CommittedAgitation {
        config: &'a OrganizerConfig,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
        record: &'a PublicVenueRecord,
    },
    /// The strike the organizer's accepted commitment called in the period just closed.
    StrikeCall {
        config: &'a OrganizerConfig,
        commitment: &'a OrganizerCommitment,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
    },
    /// Original committed strike call, under the same host duty as `CommittedContact`.
    CommittedStrikeCall {
        config: &'a OrganizerConfig,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
        record: &'a PublicVenueRecord,
    },
    /// The contact the organizer's accepted commitment made at another workplace of its county in
    /// the period just closed (ADR360 R8).
    WorkplaceContact {
        config: &'a OrganizerConfig,
        commitment: &'a OrganizerCommitment,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
    },
    /// Original committed contact at another workplace, under the same host duty as
    /// `CommittedContact`.
    CommittedWorkplaceContact {
        config: &'a OrganizerConfig,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
        record: &'a PublicVenueRecord,
    },
    /// The candidacy the organizer's accepted commitment filed in the period just closed.
    Candidacy {
        config: &'a OrganizerConfig,
        commitment: &'a OrganizerCommitment,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
    },
    /// Original committed candidacy, under the same host duty as `CommittedContact`.
    CommittedCandidacy {
        config: &'a OrganizerConfig,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
        record: &'a PublicVenueRecord,
    },
    /// The canvass the organizer's accepted commitment made in the period just closed.
    Canvass {
        config: &'a OrganizerConfig,
        commitment: &'a OrganizerCommitment,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
    },
    /// Original committed canvass, under the same host duty as `CommittedContact`.
    CommittedCanvass {
        config: &'a OrganizerConfig,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
        record: &'a PublicVenueRecord,
    },
    /// The fight the organizer's accepted commitment opened in the period just closed (ADR504 R3).
    StreetFight {
        config: &'a OrganizerConfig,
        commitment: &'a OrganizerCommitment,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
    },
    /// Original committed fight, under the same host duty as `CommittedContact`.
    CommittedStreetFight {
        config: &'a OrganizerConfig,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
        record: &'a PublicVenueRecord,
    },
    /// The contacts the organization's members made at their own workplaces (ADR363 R2), from the
    /// period's own committed evidence: no command orders them, so the proof of the period just
    /// closed and of an original committed period is the same, under the same host duty as
    /// `CommittedContact`.
    CommittedMemberContacts {
        config: &'a OrganizerConfig,
        organizer: &'a OrganizerState,
        entries: &'a OrganizerPeriodJournalEntries,
        closed: &'a MaterialCircuitState,
        record: &'a PublicVenueRecord,
    },
    /// A record of a period before the last, as the last period's register holds it. The host must have
    /// authenticated that register against the world hash of the committed identity, and that identity's chain
    /// back to the foundation (ADR388).
    CommittedRegister {
        record: &'a PublicVenueRecord,
    },
}
/// Verified source token. Only reconstruction from original proof can make one.
/// The host publishes tokens only with the corresponding committed history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedPublicVenueSource {
    record: PublicVenueRecord,
}
impl AdmittedPublicVenueSource {
    #[must_use]
    pub const fn record(&self) -> &PublicVenueRecord {
        &self.record
    }
}
/// Reconstruct an opaque source token from committed original period evidence.
///
/// The caller must authenticate the original committed envelope, marker and
/// foundation; these joins alone cannot establish durable authority. The cold
/// `CommittedContact`, `CommittedAgitation`, `CommittedStrikeCall`, `CommittedWorkplaceContact`,
/// `CommittedCandidacy`, `CommittedCanvass` and `CommittedStreetFight` proofs do not re-admit or reconstruct a private
/// command.
///
/// # Errors
/// Refuses a foreign policy, missing publication, or mismatched original proof.
pub fn admit_public_venue_source(
    history: &PublicVenueHistory,
    proof: PublicVenueSourceProof<'_>,
) -> Result<AdmittedPublicVenueSource, PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::{InvalidPolicy, InvalidPublicationAccess as Invalid};
    history.validate().map_err(|_| InvalidPolicy)?;
    let record = proven_record(&history.policy, proof)?;
    if history
        .records
        .iter()
        .filter(|published| **published == record)
        .count()
        != 1
    {
        return Err(Invalid);
    }
    Ok(AdmittedPublicVenueSource { record })
}
/// The record `proof` makes under `policy`, which the venue must have published exactly once.
#[allow(
    clippy::too_many_lines,
    reason = "one arm for each proof kind, each naming the record it rebuilds"
)]
fn proven_record(
    policy: &PublicVenuePolicy,
    proof: PublicVenueSourceProof<'_>,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::InvalidPolicy;
    Ok(match proof {
        PublicVenueSourceProof::InitialNotice => {
            babylon_practice_contract::initial_public_venue_notice(policy)
                .map_err(|_| InvalidPolicy)?
        }
        PublicVenueSourceProof::Contact {
            config,
            commitment,
            organizer,
            entries,
            closed,
        } => publish_public_contact(policy, config, commitment, organizer, entries, closed)?,
        PublicVenueSourceProof::CommittedContact {
            config,
            organizer,
            entries,
            closed,
            record,
        } => reconstructed(
            record,
            |kind| matches!(kind, PublicVenueRecordKind::ContactCompleted { .. }),
            |receipt_id| {
                committed_contact_record(policy, config, organizer, entries, closed, receipt_id)
            },
        )?,
        PublicVenueSourceProof::Agitation {
            config,
            commitment,
            organizer,
            entries,
            closed,
        } => publish_public_agitation(policy, config, commitment, organizer, entries, closed)?,
        PublicVenueSourceProof::CommittedAgitation {
            config,
            organizer,
            entries,
            closed,
            record,
        } => reconstructed(
            record,
            |kind| matches!(kind, PublicVenueRecordKind::AgitationHeld { .. }),
            |receipt_id| {
                committed_agitation_record(policy, config, organizer, entries, closed, receipt_id)
            },
        )?,
        PublicVenueSourceProof::StrikeCall {
            config,
            commitment,
            organizer,
            entries,
            closed,
        } => publish_public_strike_call(policy, config, commitment, organizer, entries, closed)?,
        PublicVenueSourceProof::CommittedStrikeCall {
            config,
            organizer,
            entries,
            closed,
            record,
        } => reconstructed(
            record,
            |kind| matches!(kind, PublicVenueRecordKind::StrikeCalled { .. }),
            |receipt_id| {
                committed_strike_call_record(policy, config, organizer, entries, closed, receipt_id)
            },
        )?,
        PublicVenueSourceProof::WorkplaceContact {
            config,
            commitment,
            organizer,
            entries,
            closed,
        } => publish_public_workplace_contact(
            policy, config, commitment, organizer, entries, closed,
        )?,
        PublicVenueSourceProof::CommittedWorkplaceContact {
            config,
            organizer,
            entries,
            closed,
            record,
        } => reconstructed(
            record,
            |kind| matches!(kind, PublicVenueRecordKind::WorkplaceContactMade { .. }),
            |receipt_id| {
                committed_workplace_contact_record(
                    policy, config, organizer, entries, closed, receipt_id,
                )
            },
        )?,
        PublicVenueSourceProof::StreetFight {
            config,
            commitment,
            organizer,
            entries,
            closed,
        } => publish_public_street_fight(policy, config, commitment, organizer, entries, closed)?,
        PublicVenueSourceProof::CommittedStreetFight {
            config,
            organizer,
            entries,
            closed,
            record,
        } => reconstructed(
            record,
            |kind| matches!(kind, PublicVenueRecordKind::StreetFight { .. }),
            |receipt_id| {
                committed_street_fight_record(
                    policy, config, organizer, entries, closed, receipt_id,
                )
            },
        )?,
        PublicVenueSourceProof::Candidacy { .. }
        | PublicVenueSourceProof::CommittedCandidacy { .. }
        | PublicVenueSourceProof::Canvass { .. }
        | PublicVenueSourceProof::CommittedCanvass { .. } => proven_campaign_record(policy, proof)?,
        PublicVenueSourceProof::CommittedMemberContacts {
            config,
            organizer,
            entries,
            closed,
            record,
        } => reconstructed_member_contacts(policy, config, organizer, entries, closed, record)?,
        // The notice has its own proof and City PD's visits are no source, so neither stands on the register.
        PublicVenueSourceProof::CommittedRegister { record }
            if record.kind.organizer_receipt_id().is_some() =>
        {
            record.clone()
        }
        PublicVenueSourceProof::CommittedRegister { .. } => {
            return Err(PublicVenueEvidenceError::InvalidPublicationAccess)
        }
    })
}
/// The record of the campaign's public act `proof` proves, by the live proof or the cold one.
fn proven_campaign_record(
    policy: &PublicVenuePolicy,
    proof: PublicVenueSourceProof<'_>,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    match proof {
        PublicVenueSourceProof::Candidacy {
            config,
            commitment,
            organizer,
            entries,
            closed,
        } => publish_public_candidacy(policy, config, commitment, organizer, entries, closed),
        PublicVenueSourceProof::CommittedCandidacy {
            config,
            organizer,
            entries,
            closed,
            record,
        } => reconstructed(
            record,
            |kind| matches!(kind, PublicVenueRecordKind::CandidacyFiled { .. }),
            |receipt_id| {
                committed_campaign_record(policy, config, organizer, entries, closed, receipt_id)
            },
        ),
        PublicVenueSourceProof::Canvass {
            config,
            commitment,
            organizer,
            entries,
            closed,
        } => publish_public_canvass(policy, config, commitment, organizer, entries, closed),
        PublicVenueSourceProof::CommittedCanvass {
            config,
            organizer,
            entries,
            closed,
            record,
        } => reconstructed(
            record,
            |kind| matches!(kind, PublicVenueRecordKind::CanvassMade { .. }),
            |receipt_id| {
                committed_campaign_record(policy, config, organizer, entries, closed, receipt_id)
            },
        ),
        _ => Err(PublicVenueEvidenceError::InvalidPublicationAccess),
    }
}
/// The record of the members' contacts (ADR363 R2) rebuilt from the evidence of its period.
fn reconstructed_member_contacts(
    policy: &PublicVenuePolicy,
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    closed: &MaterialCircuitState,
    record: &PublicVenueRecord,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    reconstructed(
        record,
        |kind| matches!(kind, PublicVenueRecordKind::MemberContactsMade { .. }),
        |receipt_id| {
            committed_member_contacts_record(policy, config, organizer, entries, closed, receipt_id)
        },
    )
}
/// `record` rebuilt by `rebuild` from the original evidence of its committed period, when it is
/// of the kind the proof names (`proof_kind`) and rebuilds to exactly itself.
fn reconstructed(
    record: &PublicVenueRecord,
    proof_kind: impl FnOnce(&PublicVenueRecordKind) -> bool,
    rebuild: impl FnOnce([u8; 32]) -> Result<PublicVenueRecord, PublicVenueEvidenceError>,
) -> Result<PublicVenueRecord, PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::InvalidPublicationAccess as Invalid;
    let receipt_id = record
        .kind
        .organizer_receipt_id()
        .filter(|_| proof_kind(&record.kind))
        .ok_or(Invalid)?;
    let original = rebuild(receipt_id)?;
    if original != *record {
        return Err(Invalid);
    }
    Ok(original)
}
/// A public source read during an actually paid visit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicVenueAcquisition {
    pub record: PublicVenueRecord,
    pub witness_id: [u8; 32],
}
/// Read admitted, earlier publications during an authenticated paid visit.
///
/// Tokens come from the original committed-period proof and must be published
/// atomically with the corresponding history. No same-period ordering is inferred.
///
/// # Errors
/// Refuses wrong reader, foreign venue, missing publication, duplicates or bounds.
pub fn read_public_venue_sources(
    history: &PublicVenueHistory,
    reader_actor_id: u64,
    visit: &PaidVisitPublication,
    tokens: &[AdmittedPublicVenueSource],
) -> Result<Vec<PublicVenueAcquisition>, PublicVenueEvidenceError> {
    use PublicVenueEvidenceError::{InvalidPolicy, InvalidPublicationAccess as Invalid};
    history.validate().map_err(|_| InvalidPolicy)?;
    let policy = &history.policy;
    visit.record.validate(policy).map_err(|_| InvalidPolicy)?;
    if reader_actor_id != policy.agency_reader_actor_id
        || tokens.len() > babylon_practice_contract::PUBLIC_VENUE_MAX_RECORDS
    {
        return Err(Invalid);
    }
    let mut ids = BTreeSet::new();
    let mut sources = Vec::new();
    for token in tokens {
        let record = &token.record;
        record.validate(policy).map_err(|_| InvalidPolicy)?;
        if !history.records.contains(record) || !ids.insert(record.source_id) {
            return Err(Invalid);
        }
        if record.period >= visit.record.period {
            continue;
        }
        let witness_id = field_hash(
            b"babylon.public-venue.acquisition.v1",
            &[
                &visit.visit_core_id,
                &record.source_id,
                &visit.record.period.to_be_bytes(),
                &reader_actor_id.to_be_bytes(),
            ],
        );
        sources.push(PublicVenueAcquisition {
            record: record.clone(),
            witness_id,
        });
    }
    sources.sort_unstable_by_key(|row| row.record.source_id);
    Ok(sources)
}

/// Read the actual published paid check-in for the authorized player actor.
/// This proves access to a publication, not presence at the visit.
///
/// # Errors
/// Refuses foreign or malformed public history or visit.
pub fn read_public_visit(
    history: &PublicVenueHistory,
    reader_actor_id: u64,
    visit: &PaidVisitPublication,
) -> Result<Option<[u8; 32]>, PublicVenueEvidenceError> {
    history
        .validate()
        .map_err(|_| PublicVenueEvidenceError::InvalidPolicy)?;
    visit
        .record
        .validate(&history.policy)
        .map_err(|_| PublicVenueEvidenceError::InvalidPolicy)?;
    if reader_actor_id != history.policy.player_reader_actor_id
        || !history.records.contains(&visit.record)
    {
        return Ok(None);
    }
    Ok(Some(public_visit_access_identity(
        visit.visit_core_id,
        visit.record.source_id,
        reader_actor_id,
    )))
}

/// Compute the access identity for a public check-in and reader.
/// This pure identity alone does not prove occurrence or lawful access.
#[must_use]
pub fn public_visit_access_identity(
    visit_core_id: [u8; 32],
    source_id: [u8; 32],
    reader_actor_id: u64,
) -> [u8; 32] {
    field_hash(
        b"babylon.public-venue.player-access.v1",
        &[&visit_core_id, &source_id, &reader_actor_id.to_be_bytes()],
    )
}
