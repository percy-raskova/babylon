//! Organizer news and the optional local wire service.
mod report;
#[cfg(feature = "local-narration")]
mod wire;

pub(crate) use report::{account, refresh, Dispatch};
#[cfg(feature = "local-narration")]
pub(crate) use report::{enabled, narration_status, Reprint, Source};
