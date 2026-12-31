//! Leaf implementation for the parent module; public paths stay on the parent.

use super::super::MaterialRuntimeError;
use babylon_practice_contract::{
    OffTheJob, OrganizationMemberId, OrganizerAllocation, OrganizerDetentionAnswerBasis,
    OrganizerMeetingChoiceBasis, OrganizerMeetingOrder, OrganizerPeriodJournalEntries,
    OrganizerReceipt,
};
use std::collections::BTreeSet;

use babylon_kernel::replay::ReplaySessionId;

use babylon_kernel::content_digest;
use babylon_practice_contract::{
    OrderedPracticeActionBatch, OrganizerChoice, OrganizerCommand, OrganizerConfig,
    OrganizerPeriodJournal, OrganizerState, PracticeIntent, MAX_PRACTICE_INTENT_CANONICAL_BYTES,
    MAX_RESOLVED_PRACTICE_BATCH_ITEMS, ORDERED_PRACTICE_ACTION_BATCH_DOMAIN_BYTES,
};
use std::result::Result as StdResult;

pub(in crate::material_runtime) type Result<T> = StdResult<T, MaterialRuntimeError>;

pub(in crate::material_runtime) fn reconstruct(
    config: &OrganizerConfig,
    prior: &OrganizerState,
    current: &OrganizerState,
    journal: &OrganizerPeriodJournal,
    session: &ReplaySessionId,
    tick: u64,
    bytes: &[u8],
) -> Result<OrderedPracticeActionBatch> {
    babylon_practice_contract::validate_organizer_pair(config, prior)
        .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?;
    babylon_practice_contract::validate_organizer_pair(config, current)
        .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?;
    if current.period != tick {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    let entries = journal
        .latest()
        .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
    let mut receipts = entries
        .receipts
        .iter()
        .filter(|row| row.actor_id == config.controlled_actor_id && row.period == tick);
    let receipt = receipts
        .next()
        .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
    if receipts.next().is_some() || prior.period.checked_add(1) != Some(tick) {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    if receipt.commitment_id.is_none() && receipt.choice != OrganizerChoice::Hold {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    let allocation = retained_allocation(config, entries, receipt, tick)?;
    let meeting = ordered_meeting(entries, current, tick);
    let mut accepted = None;
    for intent in parse(session, tick, bytes)? {
        if intent.actor_org_id.to_bytes() != config.controlled_actor_id.to_be_bytes() {
            continue;
        }
        let command = OrganizerCommand {
            meeting: meeting.clone(),
            allocation,
            campaign_id: config.campaign_id,
            actor_id: config.controlled_actor_id,
            authority_id: intent.input_authority_id.as_bytes(),
            expected_period: intent.submit_after_tick,
            content_digest: intent.quoted_content_digest,
            resource_digest: intent.quoted_resource_contract_digest,
            nonce: intent.proposal_nonce.as_bytes(),
            choice: receipt.choice,
        };
        // Only the original admitted command can reconstruct this consumed input.
        if let Ok(commitment) = babylon_practice_contract::admit_accepted(config, prior, &command) {
            if Some(commitment.commitment_id) == receipt.commitment_id
                && accepted.replace(commitment).is_some()
            {
                return Err(MaterialRuntimeError::InvalidCheckpoint);
            }
        }
    }
    if accepted.as_ref().map(|row| row.commitment_id) != receipt.commitment_id {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    let expected = babylon_practice_contract::organizer_action_batch(
        config,
        prior,
        accepted.as_ref(),
        session.clone(),
    )
    .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?;
    if expected.canonical_bytes() != bytes {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    Ok(expected)
}

/// What the accepted command ordered for the period's meeting, which is part of the commitment's identity: read back
/// from the meeting's own receipt and from the roster it left. The commitment proves it, so an order that left no trace,
/// such as one for a member who then left, is refused and never guessed.
fn ordered_meeting(
    entries: &OrganizerPeriodJournalEntries,
    current: &OrganizerState,
    tick: u64,
) -> OrganizerMeetingOrder {
    let Some(receipt) = &entries.meeting else {
        return OrganizerMeetingOrder::default();
    };
    let next = tick.saturating_add(1);
    let off_the_job = |now: OffTheJob| -> BTreeSet<OrganizationMemberId> {
        current
            .organization
            .iter()
            .flat_map(|book| book.roster.members())
            .filter(|member| member.off_the_job == Some(now))
            .map(|member| member.id)
            .collect()
    };
    OrganizerMeetingOrder {
        struggle: receipt
            .choices
            .iter()
            .filter(|row| row.basis != OrganizerMeetingChoiceBasis::NotOrdered)
            .map(|row| row.item)
            .collect(),
        support: receipt
            .detentions
            .iter()
            .filter(|row| row.basis != OrganizerDetentionAnswerBasis::NotOrdered)
            .map(|row| OrganizationMemberId::from_bytes(row.item.detention.participant_id))
            .collect(),
        // Someone named out of a crew learns as a member of their own, and the order named the crew.
        train: current
            .organization
            .iter()
            .flat_map(|book| book.roster.members())
            .find(|member| member.training.is_some_and(|year| year.began == tick))
            .map(|member| {
                receipt
                    .learners
                    .iter()
                    .find(|row| row.member == member.id)
                    .and_then(|row| row.came_out_of)
                    .unwrap_or(member.id)
            }),
        full_time: off_the_job(OffTheJob::FullTime { since: next }),
        back_to_work: off_the_job(OffTheJob::Looking { since: next }),
        members_give: receipt.members_give.clone(),
    }
}

fn retained_allocation(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
    receipt: &OrganizerReceipt,
    tick: u64,
) -> Result<OrganizerAllocation> {
    Ok(if receipt.choice == OrganizerChoice::Collect {
        let mut matches = entries
            .collection_receipts
            .iter()
            .filter(|row| Some(row.commitment.commitment_id) == receipt.commitment_id);
        let original = matches
            .next()
            .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
        if matches.next().is_some() || original.practice != *receipt {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        babylon_practice_contract::validate_organizer_collection_fact(
            config,
            &original.commitment,
            &original.fact,
        )
        .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?;
        original.commitment.command.allocation
    } else if matches!(
        receipt.choice,
        OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
    ) {
        let mut matches = entries.aid_receipts.iter().filter(|row| {
            Some(row.authorization.gift.commitment.commitment_id) == receipt.commitment_id
        });
        let original = matches
            .next()
            .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
        if matches.next().is_some() || original.authorization.dispatch_period != tick {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        babylon_practice_contract::validate_organizer_aid_commitment(
            config,
            &original.authorization.gift,
        )
        .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?;
        original.authorization.gift.commitment.command.allocation
    } else {
        OrganizerAllocation::None
    })
}

pub(in crate::material_runtime) fn parse(
    session: &ReplaySessionId,
    tick: u64,
    bytes: &[u8],
) -> Result<Vec<PracticeIntent>> {
    let session_bytes = session
        .canonical_bytes()
        .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?;
    let maximum = ORDERED_PRACTICE_ACTION_BATCH_DOMAIN_BYTES.len()
        + 1
        + 2
        + session_bytes.len()
        + 8
        + 2
        + MAX_RESOLVED_PRACTICE_BATCH_ITEMS * (36 + MAX_PRACTICE_INTENT_CANONICAL_BYTES);
    if bytes.len() > maximum {
        return Err(MaterialRuntimeError::Bounds);
    }
    let mut input = Cursor(bytes);
    input.equal(ORDERED_PRACTICE_ACTION_BATCH_DOMAIN_BYTES)?;
    input.equal(&[0])?;
    input.equal(&1_u16.to_be_bytes())?;
    input.equal(&session_bytes)?;
    input.equal(&tick.to_be_bytes())?;
    let count = usize::from(input.u16()?);
    if count > MAX_RESOLVED_PRACTICE_BATCH_ITEMS {
        return Err(MaterialRuntimeError::Bounds);
    }
    let mut intents = Vec::new();
    intents
        .try_reserve(count)
        .map_err(|_| MaterialRuntimeError::Bounds)?;
    for ordinal in 0..count {
        if usize::from(input.u16()?) != ordinal {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        let action_id = input.take(32)?;
        let length = usize::from(input.u16()?);
        if length > MAX_PRACTICE_INTENT_CANONICAL_BYTES {
            return Err(MaterialRuntimeError::Bounds);
        }
        let encoded = input.take(length)?;
        let intent = babylon_practice_contract::decode_practice_intent(encoded)
            .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?;
        if intent.resolve_tick != tick
            || babylon_practice_contract::encode_practice_intent(&intent)
                .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?
                != encoded
        {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        let preimage =
            babylon_practice_contract::encode_practice_action_id_preimage(session, &intent)
                .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?;
        if action_id != content_digest::sha256_of(&preimage) {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        intents.push(intent);
    }
    if !input.0.is_empty() {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    Ok(intents)
}

pub(in crate::material_runtime) struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8]> {
        let value = self
            .0
            .get(..length)
            .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
        self.0 = &self.0[length..];
        Ok(value)
    }
    fn equal(&mut self, expected: &[u8]) -> Result<()> {
        if self.take(expected.len())? != expected {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        Ok(())
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(
            self.take(2)?
                .try_into()
                .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?,
        ))
    }
}
