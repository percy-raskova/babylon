//! Leaf implementation for the parent module; public paths stay on the parent.

use crate::committed_tick_envelope::{CommittedTickRowBatch, CommittedTickRowFamilies};
use crate::identity::CampaignId;
use crate::runtime::RustPersistenceRuntimeError;

use crate::committed_tick_envelope;
use babylon_kernel::content_digest;
use babylon_tick::material_replay::IdentifiedMaterialTick;
use sha2::Sha256;

pub(crate) const DOMAIN: &[u8] = b"babylon.committed-material-tick.v4\0";

/// Derived from six row-family bounds, register, receipt, the optional history checkpoint
/// digest and exact framing.
pub const MAX_COMMITTED_MATERIAL_TICK_BYTES: usize =
    babylon_tick::material_world::MAX_MATERIAL_WORLD_REGISTER_BYTES
        + babylon_tick::material_world::MAX_MATERIAL_TICK_RECEIPT_BYTES
        + crate::committed_tick_envelope::MAX_COMMITTED_COMPONENT_BODY_BYTES
        + FIXED_FRAMING_BYTES
        + HISTORY_CHECKPOINT_FRAMING_BYTES;

pub(crate) const FIXED_FRAMING_BYTES: usize = DOMAIN.len() + 4 + 16 + 8 + 32 + 8 * 9 + 16;

/// Tag 9, its count of one, an empty key and the 32-byte SHA-256 of the observer history
/// checkpoint stored with the period. A period stored without a checkpoint omits the family, so
/// its envelope keeps the bytes it had before the family existed.
pub(crate) const HISTORY_CHECKPOINT_FRAMING_BYTES: usize = 1 + 8 + 4 + 4 + 32;

const HISTORY_CHECKPOINT_TAG: u8 = 9;

pub(crate) fn material_component_lengths(
    register: usize,
    receipts: usize,
) -> Result<(), RustPersistenceRuntimeError> {
    if register > babylon_tick::material_world::MAX_MATERIAL_WORLD_REGISTER_BYTES
        || receipts > babylon_tick::material_world::MAX_MATERIAL_TICK_RECEIPT_BYTES
    {
        return Err(RustPersistenceRuntimeError::CampaignConflict);
    }
    Ok(())
}

/// The whole envelope in one piece. The game stores and checks its digest alone; the tests measure that against this.
#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CommittedMaterialTickEnvelope {
    bytes: Vec<u8>,
    digest: [u8; 32],
}

#[cfg(test)]
impl CommittedMaterialTickEnvelope {
    /// Frame six typed component families followed by register and material receipt families.
    /// # Errors
    /// Refuses component ordering/shape, aggregate bounds, hash mismatch and allocation failure.
    /// A present `history_checkpoint` digest closes the envelope as family 9.
    pub(crate) fn compose(
        campaign: CampaignId,
        identity: &IdentifiedMaterialTick,
        families: CommittedTickRowFamilies,
        register: &[u8],
        receipts: &[u8],
        history_checkpoint: Option<[u8; 32]>,
    ) -> Result<Self, RustPersistenceRuntimeError> {
        let (components, capacity) = prepare_components(identity, families, register, receipts)?;
        let mut sink = BoundedSink::new(Vec::with_capacity(capacity), capacity);
        encode_families(
            &mut sink,
            campaign,
            identity,
            &components,
            register,
            receipts,
        )?;
        let (bytes, _) = close(sink, history_checkpoint)?;
        let digest = content_digest::sha256_of(&bytes);
        Ok(Self { bytes, digest })
    }

    pub(crate) fn canonical_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) const fn digest(&self) -> [u8; 32] {
        self.digest
    }
}

/// The SHA-256 of a period's exact closed envelope: material register and receipts are inseparable from its claim.
/// Constructed only after complete component admission and exact framing.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CommittedMaterialTickAttestation {
    digest: [u8; 32],
    encoded_bytes: usize,
}

impl CommittedMaterialTickAttestation {
    /// Frame six typed component families followed by register and material receipt families, and hash them as they
    /// are framed. The envelope of the whole country is hundreds of megabytes, so nobody holds it in one piece.
    /// `history_checkpoint` is asked once the other families are hashed: the digest it answers closes the envelope as
    /// family 9.
    /// # Errors
    /// Refuses component ordering/shape, aggregate bounds, hash mismatch and allocation failure.
    pub(crate) fn of(
        campaign: CampaignId,
        identity: &IdentifiedMaterialTick,
        families: CommittedTickRowFamilies,
        register: &[u8],
        receipts: &[u8],
        history_checkpoint: impl FnOnce() -> Option<[u8; 32]>,
    ) -> Result<Self, RustPersistenceRuntimeError> {
        let (components, capacity) = prepare_components(identity, families, register, receipts)?;
        let mut sink = BoundedSink::new(BufferedDigest::new()?, capacity);
        encode_families(
            &mut sink,
            campaign,
            identity,
            &components,
            register,
            receipts,
        )?;
        let (digest, encoded_bytes) = close(sink, history_checkpoint())?;
        Ok(Self {
            digest,
            encoded_bytes,
        })
    }

    #[must_use]
    pub(crate) const fn digest(&self) -> [u8; 32] {
        self.digest
    }

    #[must_use]
    pub(crate) const fn encoded_bytes(&self) -> usize {
        self.encoded_bytes
    }
}

/// The six component families, and how many bytes the envelope takes without a history checkpoint.
pub(crate) fn prepare_components(
    identity: &IdentifiedMaterialTick,
    families: CommittedTickRowFamilies,
    register: &[u8],
    receipts: &[u8],
) -> Result<([CommittedTickRowBatch; 6], usize), RustPersistenceRuntimeError> {
    material_component_lengths(register.len(), receipts.len())?;
    if content_digest::sha256_of(receipts) != identity.receipt_digest() {
        return Err(RustPersistenceRuntimeError::CampaignConflict);
    }
    let components = committed_tick_envelope::compose_row_families(families)
        .map_err(RustPersistenceRuntimeError::SemanticEnvelope)?;
    let body_bytes = committed_tick_envelope::validate_committed_tick_envelope_bounds(
        components.each_ref().map(|batch| batch.rows().len()),
        components.each_ref().map(CommittedTickRowBatch::body_bytes),
    )
    .map_err(RustPersistenceRuntimeError::SemanticEnvelope)?;
    let capacity = FIXED_FRAMING_BYTES
        .checked_add(body_bytes)
        .and_then(|bytes| bytes.checked_add(register.len()))
        .and_then(|bytes| bytes.checked_add(receipts.len()))
        .ok_or(RustPersistenceRuntimeError::CampaignConflict)?;
    if capacity > MAX_COMMITTED_MATERIAL_TICK_BYTES {
        return Err(RustPersistenceRuntimeError::CampaignConflict);
    }
    Ok((components, capacity))
}

/// Both consumers receive exactly the same ordered chunks. The digest consumer
/// updates one SHA state over their concatenation; it does not combine hashes.
pub(crate) fn encode_families<S: ByteSink>(
    sink: &mut BoundedSink<S>,
    campaign: CampaignId,
    identity: &IdentifiedMaterialTick,
    components: &[CommittedTickRowBatch; 6],
    register: &[u8],
    receipts: &[u8],
) -> Result<(), RustPersistenceRuntimeError> {
    sink.append(DOMAIN)?;
    sink.append(&4_u32.to_be_bytes())?;
    sink.append(campaign.canonical_bytes())?;
    sink.append(&identity.resolve_tick().to_be_bytes())?;
    sink.append(identity.tick_content_hash().as_bytes())?;
    for (index, batch) in components.iter().enumerate() {
        let tag =
            u8::try_from(index + 1).map_err(|_| RustPersistenceRuntimeError::CampaignConflict)?;
        sink.append(&[tag])?;
        append_u64(sink, batch.rows().len())?;
        for row in batch.rows() {
            append_row(sink, row.key(), row.payload())?;
        }
    }
    for (tag, payload) in [(7, register), (8, receipts)] {
        sink.append(&[tag])?;
        sink.append(&1_u64.to_be_bytes())?;
        append_row(sink, &[], payload)?;
    }
    Ok(())
}

/// Close the envelope, with the history checkpoint's digest where the period has one. Answers how long it is too.
fn close<S: ByteSink>(
    mut sink: BoundedSink<S>,
    history_checkpoint: Option<[u8; 32]>,
) -> Result<(S::Output, usize), RustPersistenceRuntimeError> {
    if let Some(digest) = history_checkpoint {
        sink.extend(HISTORY_CHECKPOINT_FRAMING_BYTES)?;
        sink.append(&[HISTORY_CHECKPOINT_TAG])?;
        sink.append(&1_u64.to_be_bytes())?;
        append_row(&mut sink, &[], &digest)?;
    }
    let encoded_bytes = sink.expected;
    Ok((sink.finish()?, encoded_bytes))
}

pub(crate) fn append_u64<S: ByteSink>(
    sink: &mut BoundedSink<S>,
    value: usize,
) -> Result<(), RustPersistenceRuntimeError> {
    sink.append(
        &u64::try_from(value)
            .map_err(|_| RustPersistenceRuntimeError::CampaignConflict)?
            .to_be_bytes(),
    )
}

pub(crate) fn append_row<S: ByteSink>(
    sink: &mut BoundedSink<S>,
    key: &[u8],
    payload: &[u8],
) -> Result<(), RustPersistenceRuntimeError> {
    for value in [key, payload] {
        sink.append(
            &u32::try_from(value.len())
                .map_err(|_| RustPersistenceRuntimeError::CampaignConflict)?
                .to_be_bytes(),
        )?;
        sink.append(value)?;
    }
    Ok(())
}

pub(crate) trait ByteSink {
    type Output;
    fn append(&mut self, bytes: &[u8]);
    fn finish(self) -> Self::Output;
}

impl ByteSink for Vec<u8> {
    type Output = Self;
    fn append(&mut self, bytes: &[u8]) {
        self.extend_from_slice(bytes);
    }
    fn finish(self) -> Self::Output {
        self
    }
}

/// Admission's exact length is checked before each write and before exposing
/// either output. A failed frame cannot return a partial envelope or digest.
pub(crate) struct BoundedSink<S> {
    pub(super) inner: S,
    expected: usize,
    written: usize,
    failed: bool,
}

impl<S: ByteSink> BoundedSink<S> {
    pub(super) const fn new(inner: S, expected: usize) -> Self {
        Self {
            inner,
            expected,
            written: 0,
            failed: false,
        }
    }
    /// Admit `bytes` more, as far as an envelope may be long.
    fn extend(&mut self, bytes: usize) -> Result<(), RustPersistenceRuntimeError> {
        self.expected = self
            .expected
            .checked_add(bytes)
            .filter(|&total| total <= MAX_COMMITTED_MATERIAL_TICK_BYTES)
            .ok_or(RustPersistenceRuntimeError::CampaignConflict)?;
        Ok(())
    }
    pub(super) fn append(&mut self, bytes: &[u8]) -> Result<(), RustPersistenceRuntimeError> {
        if self.failed {
            return Err(RustPersistenceRuntimeError::CampaignConflict);
        }
        let Some(total) = self
            .written
            .checked_add(bytes.len())
            .filter(|&total| total <= self.expected)
        else {
            self.failed = true;
            return Err(RustPersistenceRuntimeError::CampaignConflict);
        };
        self.inner.append(bytes);
        self.written = total;
        Ok(())
    }
    pub(super) fn finish(self) -> Result<S::Output, RustPersistenceRuntimeError> {
        if self.failed || self.written != self.expected {
            return Err(RustPersistenceRuntimeError::CampaignConflict);
        }
        Ok(self.inner.finish())
    }
}

pub(crate) const HASH_BUFFER_BYTES: usize = 65_536;

pub(crate) struct BufferedDigest {
    hash: Sha256,
    pub(super) buffer: Vec<u8>,
}

impl BufferedDigest {
    pub(super) fn new() -> Result<Self, RustPersistenceRuntimeError> {
        use sha2::Digest as _;
        let mut buffer = Vec::new();
        buffer.try_reserve_exact(HASH_BUFFER_BYTES).map_err(|_| {
            RustPersistenceRuntimeError::Allocation {
                field: "material envelope hash buffer",
                requested: HASH_BUFFER_BYTES,
            }
        })?;
        Ok(Self {
            hash: Sha256::new(),
            buffer,
        })
    }
    fn flush(&mut self) {
        use sha2::Digest as _;
        self.hash.update(&self.buffer);
        self.buffer.clear();
    }
}

impl ByteSink for BufferedDigest {
    type Output = [u8; 32];
    fn append(&mut self, bytes: &[u8]) {
        use sha2::Digest as _;
        if bytes.len() >= HASH_BUFFER_BYTES {
            self.flush();
            self.hash.update(bytes);
        } else {
            if bytes.len() > HASH_BUFFER_BYTES - self.buffer.len() {
                self.flush();
            }
            self.buffer.extend_from_slice(bytes);
        }
    }
    fn finish(mut self) -> Self::Output {
        use sha2::Digest as _;
        self.flush();
        self.hash.finalize().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_components_and_exact_derived_framing() {
        assert_eq!(FIXED_FRAMING_BYTES, 183);
        // Independent Aid legs need at most five fresh rows per mandate plus
        // two arrival/loss rows per due lot: seven times 65,536 at 387 bytes.
        // Other family counts, widths and the register ceiling remain exact.
        assert_eq!(
            741_605_729 + 48 * 131_072 + 387 * 458_752 + 9 + 317 + 9 + 192 + 9,
            925_434_745
        );
        // A wear receipt for every installed cohort adds 458,752 rows of 176 bytes to the receipt maximum.
        assert_eq!(947_585_922 + 458_752 * 176, 1_028_326_274);
        // Since committed_material_tick_v4 the graph family holds nine digest rows and the full
        // checkpoint names the graph by digest, so all six families keep 64 MiB each.
        // The optional observer history checkpoint digest (family 9) adds 49 framed bytes.
        assert_eq!(HISTORY_CHECKPOINT_FRAMING_BYTES, 49);
        assert_eq!(MAX_COMMITTED_MATERIAL_TICK_BYTES, 2_430_979_690);
        assert_eq!(
            MAX_COMMITTED_MATERIAL_TICK_BYTES,
            1_000_000_000
                + 6 * 67_108_864
                + 1_028_326_274
                + FIXED_FRAMING_BYTES
                + HISTORY_CHECKPOINT_FRAMING_BYTES
        );
        assert!(material_component_lengths(1_000_000_000, 1_028_326_274).is_ok());
        assert!(material_component_lengths(1_000_000_001, 0).is_err());
        assert!(material_component_lengths(0, 1_028_326_275).is_err());
        for index in 0..6 {
            let mut counts = [0; 6];
            let mut bodies = [0; 6];
            counts[5] = 1;
            bodies[5] = 9;
            counts[index] = 1;
            bodies[index] = crate::committed_tick_envelope::ALL_COMMITTED_TICK_ROW_FAMILIES[index]
                .maximum_body_bytes()
                + 1;
            assert!(
                committed_tick_envelope::validate_committed_tick_envelope_bounds(counts, bodies)
                    .is_err()
            );
        }
    }
}
