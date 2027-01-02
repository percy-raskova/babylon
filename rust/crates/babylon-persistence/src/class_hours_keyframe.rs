//! Class memory at the committed tail (`committed_material_tick_v4`, PER-412, ADR425).
//!
//! A version 11 register ends with the class-hours v2 frame of household group and workplace memory.
//! Every period stores the frame by reference in state storage section 80. The length and SHA-256
//! cover the frame and its eight-byte length prefix. Only the tail and the period before it keep
//! those bytes in a zstd keyframe. Committing period T deletes the keyframes before T-1.
//! Reopening restores the tail's canonical register from its keyframe. Older periods can be read
//! from the stored form without the frame.
use babylon_tick::material_world::{MaterialWorldRegister, MAX_MATERIAL_WORLD_REGISTER_BYTES};

use crate::state_storage::{self, StorageError};
use crate::storage_compression::{self, StorageCompressionError};

/// A single zstd frame holds the canonical class-hours frame with its eight-byte length first.
pub(crate) const CLASS_HOURS_KEYFRAME_CODEC_ZSTD: i16 = 1;

/// Designed (Amendment AO): the graph keyframe's level, for the same trade of time against bytes.
const KEYFRAME_LEVEL: i32 = 3;

/// Committing period T keeps the class-hours keyframes of T and T-1 and deletes every older one.
pub(crate) const PRUNE_CLASS_HOURS_KEYFRAMES: &str =
    "DELETE FROM babylon_state.class_hours_keyframe_v1 \
     WHERE campaign_id = $1::uuid AND resolve_tick < $2::bigint - 1";

/// One period's class-hours frame, compressed for storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClassHoursKeyframe {
    pub(crate) decoded_length: i64,
    pub(crate) decoded_sha256: [u8; 32],
    pub(crate) frame: Vec<u8>,
}

/// Why a stored class-hours keyframe was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClassHoursKeyframeRefusal {
    /// The register has an invalid class-hours frame.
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
    /// Compress the class-hours frame, returning `None` for a register without class memory.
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

    /// Recover the framed class memory. The register package then checks its length and SHA-256.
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
