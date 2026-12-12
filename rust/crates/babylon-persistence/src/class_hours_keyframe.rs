//! The class layer's ledger beside the tail (`committed_material_tick_v4`, PER-412).
//!
//! A register with the class layer's ledger ends with the ledger's frame: the hours book, the households'
//! purses and their windows, which grow with the state. Every committed period stores its register with that
//! frame by reference (state storage section 79: the frame's length and SHA-256), so the period's register
//! still authenticates. Only the tail and the period before it keep the frame itself, as one zstd keyframe;
//! committing period T deletes the keyframes before T-1. A reopening rebuilds the tail's canonical register
//! from its keyframe; an older period is read from its stored form, without the ledger.
use babylon_tick::material_world::{MaterialWorldRegister, MAX_MATERIAL_WORLD_REGISTER_BYTES};

use crate::state_storage::{self, StorageError};
use crate::storage_compression::{self, StorageCompressionError};

/// The one codec: a single zstd frame of the ledger's frame as the canonical register ends with it, its
/// eight-byte length first.
pub(crate) const CLASS_HOURS_KEYFRAME_CODEC_ZSTD: i16 = 1;

/// Designed (Amendment AO): the graph keyframe's level, for the same trade of time against bytes.
const KEYFRAME_LEVEL: i32 = 3;

/// Committing period T keeps the ledger keyframes of T and T-1 and deletes every older one.
pub(crate) const PRUNE_CLASS_HOURS_KEYFRAMES: &str =
    "DELETE FROM babylon_state.class_hours_keyframe_v1 \
     WHERE campaign_id = $1::uuid AND resolve_tick < $2::bigint - 1";

/// One period's ledger frame, compressed for storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClassHoursKeyframe {
    pub(crate) decoded_length: i64,
    pub(crate) decoded_sha256: [u8; 32],
    pub(crate) frame: Vec<u8>,
}

/// Why a stored ledger keyframe was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClassHoursKeyframeRefusal {
    /// The register's ledger frame does not walk.
    Register,
    /// The codec is not the one codec.
    Codec,
    /// The decoded length is not positive or past the register's bound.
    Length,
    /// The frame does not decompress to the stored length and SHA-256.
    Frame,
    /// The frame would not compress within the bound.
    Compression,
}

impl ClassHoursKeyframe {
    /// The keyframe of a register's ledger frame; `None` for a register without the ledger.
    pub(crate) fn compose(
        register: &MaterialWorldRegister,
    ) -> Result<Option<Self>, ClassHoursKeyframeRefusal> {
        let Some(bytes) = state_storage::class_hours_frame(register)
            .map_err(|_: StorageError| ClassHoursKeyframeRefusal::Register)?
        else {
            return Ok(None);
        };
        let frame = storage_compression::compress_exact_at(
            bytes,
            MAX_MATERIAL_WORLD_REGISTER_BYTES,
            KEYFRAME_LEVEL,
        )
        .map_err(|_: StorageCompressionError| ClassHoursKeyframeRefusal::Compression)?;
        Ok(Some(Self {
            decoded_length: i64::try_from(bytes.len())
                .map_err(|_| ClassHoursKeyframeRefusal::Length)?,
            decoded_sha256: babylon_kernel::content_digest::sha256_of(bytes),
            frame,
        }))
    }

    /// Decompress the stored columns to the ledger's frame. The register's package then checks the frame
    /// against the length and SHA-256 it stores for it.
    pub(crate) fn decode(
        codec: i16,
        decoded_length: i64,
        decoded_sha256: &[u8],
        frame: &[u8],
    ) -> Result<Vec<u8>, ClassHoursKeyframeRefusal> {
        if codec != CLASS_HOURS_KEYFRAME_CODEC_ZSTD {
            return Err(ClassHoursKeyframeRefusal::Codec);
        }
        let length = usize::try_from(decoded_length)
            .ok()
            .filter(|length| (1..=MAX_MATERIAL_WORLD_REGISTER_BYTES).contains(length))
            .ok_or(ClassHoursKeyframeRefusal::Length)?;
        let digest: [u8; 32] = decoded_sha256
            .try_into()
            .map_err(|_| ClassHoursKeyframeRefusal::Frame)?;
        storage_compression::decompress_exact(
            frame,
            length,
            digest,
            MAX_MATERIAL_WORLD_REGISTER_BYTES,
        )
        .map_err(|_| ClassHoursKeyframeRefusal::Frame)
    }
}

#[cfg(test)]
#[path = "class_hours_keyframe_tests.rs"]
mod tests;
