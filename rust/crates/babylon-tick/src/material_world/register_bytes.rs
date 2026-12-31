//! The canonical bytes of a register, which a register can give back while it is played from.
use super::register::{MaterialWorldError, SharedCanonicalBytes};
use babylon_material_circuit::MaterialCircuitState;
use std::sync::OnceLock;

/// The domain, the version and the period that every register's bytes open with come before its state's length.
const STATE_LENGTH_BYTES: usize = 8;

/// The bytes of one register. Its state stands in them whole, so where they were given back they can be written again
/// from the state and from what stands around it.
#[derive(Clone, Debug)]
pub(super) struct RegisterBytes {
    whole: OnceLock<SharedCanonicalBytes>,
    /// What stands before the state and behind it, once the whole has been given back.
    around: Option<Around>,
}

#[derive(Clone, Debug)]
struct Around {
    before: Vec<u8>,
    behind: Vec<u8>,
}

/// Registers are told apart by their digest, which is of these bytes, so whether one still holds them is no difference
/// between two.
impl PartialEq for RegisterBytes {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for RegisterBytes {}

impl RegisterBytes {
    /// Those of a register that a period is still writing.
    pub(super) fn unwritten() -> Self {
        Self {
            whole: OnceLock::new(),
            around: None,
        }
    }

    pub(super) fn of(bytes: SharedCanonicalBytes) -> Self {
        Self {
            whole: OnceLock::from(bytes),
            around: None,
        }
    }

    /// The bytes as they were given, or written again from the register's own `state`, which was admitted under the
    /// catalog of `catalog_digest`. A state that no longer encodes would leave them empty, and an empty register is
    /// refused by whoever reads it.
    pub(super) fn get(
        &self,
        catalog_digest: [u8; 32],
        state: &MaterialCircuitState,
    ) -> &SharedCanonicalBytes {
        self.whole.get_or_init(|| {
            SharedCanonicalBytes::from_vec(
                self.write_again(catalog_digest, state).unwrap_or_default(),
            )
        })
    }

    fn write_again(
        &self,
        catalog_digest: [u8; 32],
        state: &MaterialCircuitState,
    ) -> Option<Vec<u8>> {
        let Around { before, behind } = self.around.as_ref()?;
        let state =
            babylon_material_circuit::encode_admitted_circuit_state(catalog_digest, state).ok()?;
        let mut bytes = Vec::with_capacity(before.len() + state.len() + behind.len());
        bytes.extend_from_slice(before);
        bytes.extend_from_slice(&state);
        bytes.extend_from_slice(behind);
        Some(bytes)
    }

    /// Give the bytes back. `heading` is how long the domain, the version and the period before the state are.
    ///
    /// # Errors
    /// Refuses bytes that hold no state behind their heading.
    pub(super) fn let_go(&mut self, heading: usize) -> Result<(), MaterialWorldError> {
        let Some(bytes) = self.whole.take() else {
            return Ok(());
        };
        if self.around.is_some() {
            return Ok(());
        }
        let bytes = bytes.as_slice();
        let opens = heading + STATE_LENGTH_BYTES;
        let length = bytes
            .get(heading..opens)
            .and_then(|length| length.try_into().ok())
            .map(u64::from_be_bytes)
            .and_then(|length| usize::try_from(length).ok())
            .ok_or(MaterialWorldError::Wire)?;
        let closes = opens
            .checked_add(length)
            .ok_or(MaterialWorldError::Arithmetic)?;
        self.around = Some(Around {
            before: bytes[..opens].to_vec(),
            behind: bytes
                .get(closes..)
                .ok_or(MaterialWorldError::Wire)?
                .to_vec(),
        });
        Ok(())
    }
}
