//! A single organizer reply includes all the forecasts, meetings and public accounts
//! the player can read. Wayne crossed the line limit with 1,065,502 bytes on turn 57.
//! Pack only this projection. The register, recorded actions and saved views stay unchanged.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::OrganizerSnapshot;
use crate::storage_compression::{self, StorageCompressionError};
use babylon_kernel::content_digest;

// Bound the expanded JSON independently of the one MiB line, before decompression.
const MAX_SNAPSHOT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PackedStatus {
    json_bytes: usize,
    sha256: [u8; 32],
    zstd: Vec<u8>,
}

impl PackedStatus {
    pub(super) fn pack(json: &[u8]) -> Result<Self, StorageCompressionError> {
        let zstd = storage_compression::compress_exact_at(json, MAX_SNAPSHOT_BYTES, 3)?;
        Ok(Self {
            json_bytes: json.len(),
            sha256: content_digest::sha256_of(json),
            zstd,
        })
    }

    pub(super) fn unpack(&self) -> Result<Vec<u8>, StorageCompressionError> {
        storage_compression::decompress_exact(
            &self.zstd,
            self.json_bytes,
            self.sha256,
            MAX_SNAPSHOT_BYTES,
        )
    }
}

pub(super) fn serialize<S: Serializer>(
    snapshot: &OrganizerSnapshot,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let json = serde_json::to_vec(snapshot).map_err(serde::ser::Error::custom)?;
    let frame = PackedStatus::pack(&json).map_err(|error| {
        serde::ser::Error::custom(format_args!("cannot pack organizer status: {error:?}"))
    })?;
    frame.serialize(serializer)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Box<OrganizerSnapshot>, D::Error> {
    let frame = PackedStatus::deserialize(deserializer)?;
    let json = frame.unpack().map_err(|error| {
        serde::de::Error::custom(format_args!("invalid organizer status: {error:?}"))
    })?;
    serde_json::from_slice(&json).map_err(serde::de::Error::custom)
}

#[test]
fn status_rejects_oversized_and_corrupt_claims_before_reading_the_snapshot() {
    let mut status = PackedStatus::pack(b"{}").expect("small frame");
    status.json_bytes = MAX_SNAPSHOT_BYTES + 1;
    assert_eq!(status.unpack(), Err(StorageCompressionError::LengthLimit));
    status.json_bytes = 2;
    status.sha256[0] ^= 1;
    assert_eq!(
        status.unpack(),
        Err(StorageCompressionError::DigestMismatch)
    );
    status.zstd.extend_from_within(..);
    assert_eq!(status.unpack(), Err(StorageCompressionError::TrailingFrame));
}
