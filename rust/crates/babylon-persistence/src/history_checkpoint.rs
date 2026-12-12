//! The observer's order history after one committed period, stored beside that period.
//!
//! A cold observer read folds every committed period from the founding, because the current
//! projection reads an order history that accumulates over all of them. The runtime stores the
//! result of that same fold with each period it commits. The period's committed material envelope
//! binds the SHA-256 of these exact bytes (its optional tag 9), so a reader that authenticates the
//! period's envelope against its marker also authenticates the checkpoint. The bytes are
//! presentation evidence for observer reads; no simulation step reads them.

#[path = "history_checkpoint/checkpoint.rs"]
mod checkpoint;

#[cfg(test)]
#[path = "history_checkpoint/tests.rs"]
mod tests;

pub(crate) use checkpoint::{
    digest, next_checkpoint, HistoryCheckpoint, LookupChains, NextCheckpoint,
};
#[cfg(test)]
pub(crate) use checkpoint::{
    HistoryCheckpointError, DELIVERY_BYTES, DOMAIN, MAX_HISTORY_CHECKPOINT_BYTES,
};
