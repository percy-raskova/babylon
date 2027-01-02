//! Optional local transport for prose. No engine, observer or game-state capability.

mod protocol;
mod server;
mod worker;

pub(crate) use protocol::Patterns;
pub(crate) use server::{progress, SHA256 as MODEL_SHA256};
pub(crate) use worker::{Failure, Narrator};
