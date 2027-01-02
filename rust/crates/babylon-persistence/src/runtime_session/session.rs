//! Leaf implementation for the parent module; public paths stay on the parent.

use super::{
    OrganizerCommand, OrganizerCommitment, OrganizerPreview, OrganizerSnapshot,
    RuntimeAdvanceStage, RuntimeSessionResponse, RuntimeSessionTail,
    RUNTIME_SESSION_MAX_LINE_BYTES,
};

use super::{backend, coordinator};

use postgres::Config;

use serde::{Deserialize, Serialize};

use crate::archive_driver::ArchiveDriver;
use crate::organizer_archive::ClosedPeriodPages;
use babylon_kernel::clock::CampaignDuration;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::io::BufReader;
use std::io::{BufRead, Write};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeSessionErrorCode {
    InvalidRequest,
    UnsupportedVersion,
    SessionMismatch,
    StaleExpectedTail,
    CampaignAbsent,
    CampaignAlreadyExists,
    CommitRefused,
    ArchiveRefused,
    StorageRefused,
    StorageBusy,
    StorageCanceled,
    ScenarioMismatch,
    DefinesMissing,
    DefinesTooLarge,
    DefinesMalformed,
    DefinesInvalid,
    PipeFailure,
    HorizonComplete,
    OrganizerUnavailable,
    OrganizerRefused,
    OrganizerNonceConflict,
    OrganizerAlreadyCommitted,
    /// No accepted, unconsumed ruling with the named commitment waits for the next period.
    OrganizerNotPending,
}

impl std::fmt::Display for RuntimeSessionErrorCode {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "runtime session refused: {self:?}")
    }
}

impl std::error::Error for RuntimeSessionErrorCode {}

pub(crate) trait SessionBackend {
    fn duration(&self) -> CampaignDuration;
    /// Whether the player chose to keep playing past the final period (ADR370).
    fn continued(&self) -> bool {
        false
    }
    fn tail(&self) -> RuntimeSessionTail;
    /// The number the game's dice are rolled from.
    fn seed(&self) -> i64;
    fn has_organizer(&self) -> bool {
        false
    }
    fn organizer_status(&self) -> Result<OrganizerSnapshot, RuntimeSessionErrorCode> {
        Err(RuntimeSessionErrorCode::OrganizerUnavailable)
    }
    fn organizer_preview(
        &self,
        _command: &OrganizerCommand,
    ) -> Result<OrganizerPreview, RuntimeSessionErrorCode> {
        Err(RuntimeSessionErrorCode::OrganizerUnavailable)
    }
    fn organizer_submit(
        &self,
        _command: &OrganizerCommand,
    ) -> Result<OrganizerCommitment, RuntimeSessionErrorCode> {
        Err(RuntimeSessionErrorCode::OrganizerUnavailable)
    }
    fn organizer_withdraw(
        &self,
        _commitment_id: &[u8; 32],
    ) -> Result<OrganizerCommitment, RuntimeSessionErrorCode> {
        Err(RuntimeSessionErrorCode::OrganizerUnavailable)
    }
    fn advance(
        &mut self,
        expected: &RuntimeSessionTail,
        progress: &mut dyn FnMut(RuntimeAdvanceStage),
    ) -> Result<RuntimeSessionTail, RuntimeSessionErrorCode>;
    /// What the pages of the period just closed are written from, once, for the Archive's writer.
    fn closed_period(&mut self) -> Option<ClosedPeriodPages> {
        None
    }
    /// Record durably that play goes on past the final period, whose tail is `expected`.
    fn continue_campaign(
        &mut self,
        _expected: &RuntimeSessionTail,
    ) -> Result<RuntimeSessionTail, RuntimeSessionErrorCode> {
        Err(RuntimeSessionErrorCode::InvalidRequest)
    }
}

pub(crate) fn emit(
    output: &mut impl Write,
    response: &RuntimeSessionResponse,
) -> Result<(), RuntimeSessionErrorCode> {
    let mut bytes =
        serde_json::to_vec(response).map_err(|_| RuntimeSessionErrorCode::PipeFailure)?;
    if bytes.len() >= RUNTIME_SESSION_MAX_LINE_BYTES {
        return Err(RuntimeSessionErrorCode::PipeFailure);
    }
    bytes.push(b'\n');
    output
        .write_all(&bytes)
        .and_then(|()| output.flush())
        .map_err(|_| RuntimeSessionErrorCode::PipeFailure)
}

/// Run one lifecycle service; no campaign is admitted before the first Switch. A new national game
/// adds the rules of `mods_path`'s `.bsl` files after the shipped rules; Open runs the captured pack.
/// # Errors
/// Refuses broken framing/pipes and fatal worker teardown. Target admission
/// failures are scoped protocol responses and permit another explicit Switch.
pub fn run_runtime_session(
    config: &Config,
    defines_path: &Path,
    mods_path: Option<&Path>,
    input: impl BufRead + Send + 'static,
    output: &mut impl Write,
) -> Result<(), RuntimeSessionErrorCode> {
    coordinator::serve(
        input,
        output,
        |target| backend::open(config, target, defines_path, mods_path),
        |campaign, events| {
            ArchiveDriver::start(config, campaign, events)
                .map_err(|_| RuntimeSessionErrorCode::ArchiveRefused)
        },
    )
}

/// Bind the lifecycle service to the inherited standard streams.
/// # Errors
/// See [`run_runtime_session`].
pub fn run_runtime_session_stdio(
    config: &Config,
    defines_path: &Path,
    mods_path: Option<&Path>,
) -> Result<(), RuntimeSessionErrorCode> {
    run_runtime_session(
        config,
        defines_path,
        mods_path,
        BufReader::new(std::io::stdin()),
        &mut std::io::stdout().lock(),
    )
}
