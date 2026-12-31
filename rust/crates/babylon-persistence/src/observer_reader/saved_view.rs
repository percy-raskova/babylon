//! The finished full view of each closed period of the last year, kept in files beside the saves (ADR399, ADR577).
//!
//! Reading the view authenticates the founding and the period and projects the whole country's books, which takes most
//! of a minute and several gigabytes. The process that already does so for each closed period saves what it read, and
//! the client loads that. The file is a copy: it holds nothing the save does not, and a reader without one reads the
//! save itself.

use super::observer;
use super::saved_readings::{wire, Frame, FrameReadings, Index, Records, SavedReadings};
use super::view_parts::{self, PARTS};
use super::{ObserverEconomyError, ObserverEconomyReader, ObserverMaterialCursor};
use super::{ObserverEconomySnapshot, ObserverVisibility};
use crate::identity::CampaignId;
use crate::michigan_economy;
use crate::production_evidence::{ProductionEvidenceDigest, DOMAIN};
use crate::production_projection::diagnostics::{Stage, Timing};
use babylon_kernel::content_digest::{self, Sha256Stream};
use serde::{Deserialize, Serialize};
use std::fs::TryLockError;
use std::fs::{self, File, OpenOptions};
use std::io::{
    BufRead as _, BufReader, BufWriter, Error as IoError, ErrorKind, Read as _, Result as IoResult,
    Seek as _, Write,
};
use std::path::{Path, PathBuf};
use uuid::Uuid;

const MAGIC: &[u8] = b"babylon.full-view.v3\n";
/// The most bytes that stand before the packed view.
const HEADER_LIMIT: u64 = 4096;
const SUFFIX: &str = "view";
/// The file that whoever saves the views holds locked while it does. The system lets go of it with the process.
const KEEPER: &str = "keeper";
/// Follows the campaign in the name of the file that a client holds locked while it waits for its view.
const WANTED: &str = "wanted";
/// Follows the campaign in the name of the file that a game holds locked while it makes the view of the period it
/// closes.
const MAKING: &str = "making";
/// Designed: the index is small, and packs little better at a higher level.
const LEVEL: i32 = 3;
/// Designed: how many campaigns keep a saved view, about 120 MB each.
const CAMPAIGNS_KEPT: usize = 4;
/// Designed: how many of its newest periods the campaign played last keeps, a year of them. The others keep one.
const PERIODS_KEPT: usize = 13;
/// How much of a written file is read at once for its digest.
const HASHED_AT_ONCE: usize = 1024 * 1024;

/// Where the saved views stand.
#[derive(Clone, Debug)]
pub struct SavedViews {
    root: PathBuf,
    /// The game that writes and reads them. Another may project the same period otherwise.
    game: String,
}

/// Held by the process that saves a view for each closed period, for as long as it does.
#[derive(Debug)]
pub struct Keeper {
    _locked: File,
}

/// Held by a client for as long as it waits for the view of a campaign's newest period.
#[derive(Debug)]
pub struct Wanted {
    _locked: File,
    path: PathBuf,
}

/// Held by a game from before it commits a period until that period's view stands or the game has given it up.
#[derive(Debug)]
pub(crate) struct Making {
    _locked: File,
    path: PathBuf,
}

/// What names nobody any more only takes up a line in the folder.
fn forget(path: &Path) {
    let _ = fs::remove_file(path);
}

impl Drop for Wanted {
    fn drop(&mut self) {
        forget(&self.path);
    }
}

impl Drop for Making {
    fn drop(&mut self) {
        forget(&self.path);
    }
}

/// A view that is written whole and that nobody can read yet. Dropped, it leaves nothing behind.
pub(super) struct Staged {
    temporary: PathBuf,
    path: PathBuf,
}

impl Drop for Staged {
    fn drop(&mut self) {
        forget(&self.temporary);
    }
}

/// A full view as it was read from the authenticated period, with the digest of its evidence.
pub struct SavedView {
    pub snapshot: ObserverEconomySnapshot,
    pub evidence: Option<ProductionEvidenceDigest>,
    pub readings: SavedReadings,
}

/// What `SavedViews` writes of a period.
pub(super) struct Reading {
    pub(super) snapshot: ObserverEconomySnapshot,
    pub(super) evidence: Option<ProductionEvidenceDigest>,
    pub(super) readings: Option<FrameReadings>,
}

/// What a saved view is of. A reader takes one only where each field matches the committed period.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Identity {
    /// The disclosure's own version and the game that wrote it.
    layout: String,
    campaign: String,
    period: u64,
    foundation: String,
    tick_content_hash: Option<String>,
    envelope: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Header {
    identity: Identity,
    evidence: Option<ProductionEvidenceDigest>,
}

fn is_held(file: &File) -> bool {
    matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock))
}

fn malformed() -> IoError {
    IoError::from(ErrorKind::InvalidData)
}

impl SavedViews {
    /// The views under `root`.
    #[must_use]
    pub const fn at(root: PathBuf) -> Self {
        Self {
            root,
            game: String::new(),
        }
    }

    /// The player's own views, in the desktop's folder for files a program can make again.
    #[must_use]
    pub fn of_player() -> Option<Self> {
        let named = |name| std::env::var_os(name).filter(|value| !value.is_empty());
        let base = named("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(named("HOME")?).join(".cache")))?;
        base.is_absolute().then(|| Self {
            root: base.join("babylon/full-view"),
            game: std::env::var("BABYLON_GAME_VERSION").unwrap_or_default(),
        })
    }

    /// The disclosure's version, the save's, and the game's.
    fn layout(&self) -> String {
        format!(
            "{} {} {}",
            String::from_utf8_lossy(DOMAIN).trim_end_matches('\0'),
            michigan_economy::digest_hex(&crate::current_schema_sha256()),
            self.game
        )
    }

    fn lock_file(&self, path: &Path) -> IoResult<File> {
        fs::create_dir_all(&self.root)?;
        OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
    }

    /// Say that this process saves the view of each period as it closes, until the keeper is dropped. `None` where
    /// another process already does.
    #[must_use]
    pub fn keep(&self) -> Option<Keeper> {
        let file = self.lock_file(&self.root.join(KEEPER)).ok()?;
        file.try_lock().ok()?;
        Some(Keeper { _locked: file })
    }

    /// Whether a running process saves the view of each period as it closes, so that one not saved yet is on its way.
    #[must_use]
    pub fn is_kept(&self) -> bool {
        self.lock_file(&self.root.join(KEEPER))
            .is_ok_and(|file| is_held(&file))
    }

    /// Ask whoever saves the views for the campaign's newest one before the rest of its work, until the answer is
    /// dropped. `None` where another client already asks for it.
    #[must_use]
    pub fn want(&self, campaign: CampaignId) -> Option<Wanted> {
        let path = self.root.join(format!("{}.{WANTED}", campaign.as_uuid()));
        let locked = self.lock_file(&path).ok()?;
        locked.try_lock().ok()?;
        Some(Wanted {
            _locked: locked,
            path,
        })
    }

    fn making_path(&self, campaign: CampaignId) -> PathBuf {
        self.root.join(format!("{}.{MAKING}", campaign.as_uuid()))
    }

    /// Say that this game makes the view of the period it is about to close, until the answer is dropped. `None`
    /// where another game already does.
    pub(crate) fn make(&self, campaign: CampaignId) -> Option<Making> {
        let path = self.making_path(campaign);
        let locked = self.lock_file(&path).ok()?;
        locked.try_lock().ok()?;
        Some(Making {
            _locked: locked,
            path,
        })
    }

    /// Whether a running game is making the view of the campaign's newest period, or of the one that it is closing.
    #[must_use]
    pub fn is_made(&self, campaign: CampaignId) -> bool {
        File::open(self.making_path(campaign)).is_ok_and(|file| is_held(&file))
    }

    /// A campaign whose newest view a client waits for.
    #[must_use]
    pub fn wanted(&self) -> Option<CampaignId> {
        fs::read_dir(&self.root).ok()?.flatten().find_map(|entry| {
            let path = entry.path();
            if path.extension()? != WANTED || !is_held(&File::open(&path).ok()?) {
                return None;
            }
            let id = Uuid::parse_str(path.file_stem()?.to_str()?).ok()?;
            Some(CampaignId::from_uuid(id))
        })
    }

    fn folder(&self, campaign: CampaignId) -> PathBuf {
        self.root.join(campaign.as_uuid().to_string())
    }

    fn path(&self, campaign: CampaignId, period: u64) -> PathBuf {
        self.folder(campaign).join(format!("{period}.{SUFFIX}"))
    }

    /// Whether a file stands for the period, whatever it is of.
    fn holds(&self, campaign: CampaignId, period: u64) -> bool {
        self.path(campaign, period).is_file()
    }

    /// Save the view beside the campaign's earlier ones.
    fn save(&self, campaign: CampaignId, view: Reading) -> IoResult<()> {
        self.stand(&self.stage(campaign, view)?)
    }

    /// Write the view beside the ones that stand.
    pub(super) fn stage(&self, campaign: CampaignId, view: Reading) -> IoResult<Staged> {
        let snapshot = &view.snapshot;
        let header = serde_json::to_vec(&Header {
            identity: Identity {
                layout: self.layout(),
                campaign: snapshot.campaign_id.clone(),
                period: snapshot.resolve_tick,
                foundation: snapshot.foundation_digest.clone(),
                tick_content_hash: snapshot.tick_content_hash.clone(),
                envelope: snapshot.envelope_digest.clone(),
            },
            evidence: view.evidence,
        })?;
        let folder = self.folder(campaign);
        fs::create_dir_all(&folder)?;
        let staged = Staged {
            temporary: folder.join(format!(".{}.tmp", std::process::id())),
            path: self.path(campaign, snapshot.resolve_tick),
        };
        // A process of the same number may have stopped halfway through its own.
        forget(&staged.temporary);
        write(&staged.temporary, &header, view)?;
        seal(&staged.temporary)?;
        Ok(staged)
    }

    /// The view that stands for the period, whatever its file says it is of.
    #[cfg(test)]
    pub(crate) fn standing(&self, campaign: CampaignId, period: u64) -> IoResult<SavedView> {
        let mut file = BufReader::new(File::open(self.path(campaign, period))?);
        let mut start = Vec::new();
        file.read_until(b'\n', &mut start)?;
        start.clear();
        file.read_until(b'\n', &mut start)?;
        let header: Header = serde_json::from_slice(&start)?;
        self.load(campaign, &header.identity)?.ok_or_else(malformed)
    }

    /// Put a written view with the campaign's earlier ones, and let go of what is no longer kept.
    pub(super) fn stand(&self, staged: &Staged) -> IoResult<()> {
        fs::rename(&staged.temporary, &staged.path)?;
        self.keep_newest()
    }

    fn keep_newest(&self) -> IoResult<()> {
        let mut folders = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let ours = Uuid::parse_str(&entry.file_name().to_string_lossy()).is_ok();
            if ours && entry.file_type()?.is_dir() {
                folders.push((entry.metadata()?.modified()?, entry.path()));
            }
        }
        folders.sort_unstable_by(|left, right| right.cmp(left));
        for (place, (_, folder)) in folders.into_iter().enumerate() {
            if place < CAMPAIGNS_KEPT {
                keep_periods(&folder, if place == 0 { PERIODS_KEPT } else { 1 })?;
            } else {
                keep_periods(&folder, 0)?;
                fs::remove_dir(&folder)?;
            }
        }
        Ok(())
    }

    /// Whether the view of `identity` stands.
    fn stands(&self, campaign: CampaignId, identity: &Identity) -> IoResult<bool> {
        let file = match File::open(self.path(campaign, identity.period)) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error),
        };
        let mut start = Vec::new();
        let mut file = BufReader::new(file.take(HEADER_LIMIT));
        file.read_until(b'\n', &mut start)?;
        if start != MAGIC {
            return Ok(false);
        }
        start.clear();
        file.read_until(b'\n', &mut start)?;
        Ok(serde_json::from_slice::<Header>(&start)
            .is_ok_and(|header| header.identity == *identity))
    }

    /// The saved view of `identity`; `None` where none stands or the one that stands is of something else.
    fn load(&self, campaign: CampaignId, identity: &Identity) -> IoResult<Option<SavedView>> {
        let Some(open) = self.open(campaign, identity)? else {
            return Ok(None);
        };
        Ok(Some(SavedView {
            snapshot: open.snapshot()?,
            evidence: open.evidence,
            readings: open.readings,
        }))
    }

    /// The file of the view of `identity`, once its digest is checked, with nothing of the view itself unpacked.
    fn open(&self, campaign: CampaignId, identity: &Identity) -> IoResult<Option<OpenView>> {
        if !self.stands(campaign, identity)? {
            return Ok(None);
        }
        // The open file outlives the folder's next view, which replaces this one.
        let mut file = File::open(self.path(campaign, identity.period))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let (sealed, seal) = bytes.split_last_chunk::<32>().ok_or_else(malformed)?;
        // Nothing that the file says is used before its digest is checked.
        if content_digest::sha256_of(sealed) != *seal {
            return Err(malformed());
        }
        let body = sealed.strip_prefix(MAGIC).ok_or_else(malformed)?;
        let end = body
            .iter()
            .position(|byte| *byte == b'\n')
            .ok_or_else(malformed)?;
        let header: Header = serde_json::from_slice(&body[..end])?;
        if header.identity != *identity {
            return Ok(None);
        }
        let (sealed_before_foot, foot) = sealed.split_last_chunk::<FOOT>().ok_or_else(malformed)?;
        let mut places = [0; PLACES];
        for (place, bytes) in places.iter_mut().zip(foot.as_chunks::<8>().0) {
            *place = usize::try_from(u64::from_be_bytes(*bytes)).map_err(|_| malformed())?;
        }
        let [.., index, close] = places;
        let index = sealed_before_foot.get(index..close).ok_or_else(malformed)?;
        let index: Index = serde_json::from_slice(&zstd::decode_all(index)?)?;
        let frame = frame(
            campaign,
            identity.period,
            &identity.foundation,
            identity.tick_content_hash.as_deref(),
        )
        .ok_or_else(malformed)?;
        Ok(Some(OpenView {
            evidence: header.evidence,
            readings: SavedReadings::over(file, index, frame),
            bytes,
            places,
        }))
    }
}

/// A file of a view whose digest was checked.
struct OpenView {
    evidence: Option<ProductionEvidenceDigest>,
    readings: SavedReadings,
    bytes: Vec<u8>,
    places: [usize; PLACES],
}

impl OpenView {
    fn snapshot(&self) -> IoResult<ObserverEconomySnapshot> {
        let [rest, shipments, events, readings, ..] = self.places;
        let between = |from, to| self.bytes.get(from..to).ok_or_else(malformed);
        view_parts::read([
            between(rest, shipments)?,
            between(shipments, events)?,
            between(events, readings)?,
        ])
    }
}

fn frame(
    campaign: CampaignId,
    period: u64,
    foundation: &str,
    tick_hash: Option<&str>,
) -> Option<Frame> {
    Some(Frame {
        campaign,
        period,
        foundation: wire::digest(foundation)?,
        tick_hash: wire::digest(tick_hash?)?,
    })
}

/// What a file says at its end: where each part of the view starts, then the readings and their index, and where the
/// index ends.
const PLACES: usize = PARTS + 3;
const FOOT: usize = PLACES * 8;

/// The file: the header, the packed parts of the view, the packed readings, their index, the places of all these, and
/// last the digest of it all, which `seal` adds.
fn write(path: &Path, header: &[u8], view: Reading) -> IoResult<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = BufWriter::new(options.open(path)?);
    file.write_all(MAGIC)?;
    file.write_all(header)?;
    file.write_all(b"\n")?;
    let mut places = Vec::with_capacity(PLACES);
    for part in view_parts::write(view.snapshot)? {
        places.push(file.stream_position()?);
        file.write_all(&part)?;
    }
    let readings = file.stream_position()?;
    let mut records = Records::after(file, readings)?;
    if let Some(rows) = &view.readings {
        rows.write(&mut records)?;
    }
    let (mut file, index_at, index) = records.finish();
    file.write_all(&zstd::bulk::compress(&serde_json::to_vec(&index)?, LEVEL)?)?;
    let close = file.stream_position()?;
    places.extend([readings, index_at, close]);
    for place in places {
        file.write_all(&place.to_be_bytes())?;
    }
    file.flush()
}

/// Close the file with the digest of all that stands before it.
fn seal(path: &Path) -> IoResult<()> {
    let mut digest = Sha256Stream::new();
    let mut written = BufReader::with_capacity(HASHED_AT_ONCE, File::open(path)?);
    loop {
        let bytes = written.fill_buf()?;
        if bytes.is_empty() {
            break;
        }
        digest.update(bytes);
        let length = bytes.len();
        written.consume(length);
    }
    let mut file: File = OpenOptions::new().append(true).open(path)?;
    file.write_all(&digest.finish())?;
    file.sync_all()
}

/// Keep the views of this many of the newest periods in `folder`. What an interrupted save left there goes too.
fn keep_periods(folder: &Path, count: usize) -> IoResult<()> {
    let mut views = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let extension = path.extension().and_then(|extension| extension.to_str());
        match extension {
            Some(SUFFIX) => {
                let period = path
                    .file_stem()
                    .and_then(|name| name.to_str()?.parse().ok());
                views.push((period.unwrap_or(0_u64), path));
            }
            Some("tmp") => fs::remove_file(path)?,
            _ => {}
        }
    }
    views.sort_unstable_by(|left, right| right.cmp(left));
    for (_, path) in views.into_iter().skip(count) {
        fs::remove_file(path)?;
    }
    Ok(())
}

impl ObserverEconomyReader {
    /// Read the full view of a closed period and save it for the client.
    /// # Errors
    /// Refuses the same authority, clock and evidence failures as `snapshot`, and a folder that cannot be written.
    pub fn save_view(
        &self,
        views: &SavedViews,
        campaign: CampaignId,
        period: u64,
        cursor: &mut Option<ObserverMaterialCursor>,
    ) -> Result<(), ObserverEconomyError> {
        if self.visibility != ObserverVisibility::FullObserver {
            return Err(ObserverEconomyError::Authority);
        }
        let mut snapshot = self.snapshot_with_cursor(campaign, period, cursor)?;
        let digest_timing = Timing::start(Stage::SavedViewDigest, period);
        let evidence = snapshot
            .production_evidence_digest()
            .map_err(|_| ObserverEconomyError::InvalidProjection)?;
        drop(digest_timing);
        let frame = frame(
            campaign,
            period,
            &snapshot.foundation_digest,
            snapshot.tick_content_hash.as_deref(),
        )
        .ok_or(ObserverEconomyError::InvalidProjection)?;
        let readings_timing = Timing::start(Stage::SavedViewReadings, period);
        let readings = cursor
            .as_ref()
            .ok_or(ObserverEconomyError::ProductionHistoryUnavailable)?
            .readings_for_frame(frame)?;
        drop(readings_timing);
        let _file_timing = Timing::start(Stage::SavedViewFile, period);
        views
            .save(
                campaign,
                Reading {
                    snapshot,
                    evidence,
                    readings: Some(readings),
                },
            )
            .map_err(|_| ObserverEconomyError::SavedView)
    }

    /// The campaign's newest closed period, where its view is not saved and no running game is making it.
    /// # Errors
    /// Refuses a restricted reader and an absent campaign.
    pub fn newest_unsaved(
        &self,
        views: &SavedViews,
        campaign: CampaignId,
    ) -> Result<Option<u64>, ObserverEconomyError> {
        let newest: Option<i64> = self.with_catalog(|transaction| {
            transaction
                .query_one(
                    "SELECT max(resolve_tick) FROM public.v_committed_tick_status_v1 WHERE campaign_id=$1",
                    &[campaign.as_uuid()],
                )
                .and_then(|row| row.try_get(0))
                .map_err(|_| ObserverEconomyError::Database)
        })?;
        let Some(period) = newest
            .and_then(|tick| u64::try_from(tick).ok())
            .filter(|period| *period > 0)
        else {
            return Ok(None);
        };
        let identity = self.view_identity(views, campaign, period)?;
        let stands = || views.stands(campaign, &identity).unwrap_or(false);
        // A game starts to make a view before it commits the period, and says so until the view stands. So a period
        // that nobody makes and that has no view after that never gets one from the game.
        Ok((!stands() && !views.is_made(campaign) && !stands()).then_some(period))
    }

    /// The saved full view of a committed period, checked against the period's own identity in the save. `None`
    /// where none is saved of this period by this version of the game.
    /// # Errors
    /// Refuses a restricted reader, an absent period and a damaged file.
    pub fn saved_view(
        &self,
        views: &SavedViews,
        campaign: CampaignId,
        period: u64,
    ) -> Result<Option<SavedView>, ObserverEconomyError> {
        if self.visibility != ObserverVisibility::FullObserver {
            return Err(ObserverEconomyError::Authority);
        }
        if period == 0 || !views.holds(campaign, period) {
            return Ok(None);
        }
        views
            .load(campaign, &self.view_identity(views, campaign, period)?)
            .map_err(|_| ObserverEconomyError::SavedView)
    }

    /// What was saved beside the full view of a committed period, without the view itself. `None` where none is saved
    /// of this period by this version of the game.
    /// # Errors
    /// As [`Self::saved_view`].
    pub fn saved_readings(
        &self,
        views: &SavedViews,
        campaign: CampaignId,
        period: u64,
    ) -> Result<Option<SavedReadings>, ObserverEconomyError> {
        if self.visibility != ObserverVisibility::FullObserver {
            return Err(ObserverEconomyError::Authority);
        }
        if period == 0 || !views.holds(campaign, period) {
            return Ok(None);
        }
        views
            .open(campaign, &self.view_identity(views, campaign, period)?)
            .map(|open| open.map(|open| open.readings))
            .map_err(|_| ObserverEconomyError::SavedView)
    }

    /// What a view of the committed period has to be of, by the save.
    fn view_identity(
        &self,
        views: &SavedViews,
        campaign: CampaignId,
        period: u64,
    ) -> Result<Identity, ObserverEconomyError> {
        let tick = i64::try_from(period).map_err(|_| ObserverEconomyError::TickAbsent)?;
        self.with_catalog(|transaction| {
            let foundation: Vec<u8> = transaction
                .query_opt(
                    "SELECT foundation_sha256 FROM public.v_material_campaign_identity_v2 WHERE campaign_id=$1",
                    &[campaign.as_uuid()],
                )
                .map_err(|_| ObserverEconomyError::Database)?
                .ok_or(ObserverEconomyError::CampaignAbsent)?
                .try_get(0)
                .map_err(|_| ObserverEconomyError::InvalidProjection)?;
            let (tick_content_hash, envelope) =
                observer::read_commit_identity(transaction, campaign, tick, true)?;
            Ok(Identity {
                layout: views.layout(),
                campaign: campaign.as_uuid().to_string(),
                period,
                foundation: michigan_economy::digest_hex(&foundation),
                tick_content_hash,
                envelope,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn views() -> SavedViews {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "babylon-views-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        SavedViews::at(std::env::temp_dir().join(name))
    }

    fn view(campaign: CampaignId, period: u64) -> ObserverEconomySnapshot {
        ObserverEconomySnapshot {
            campaign_id: campaign.as_uuid().to_string(),
            resolve_tick: period,
            foundation_digest: "ab".repeat(32),
            nominal_world_hash: None,
            tick_content_hash: Some("cd".repeat(32)),
            envelope_digest: Some("ef".repeat(32)),
            visibility: ObserverVisibility::FullObserver,
            counties: Vec::new(),
            production: None,
        }
    }

    fn save(views: &SavedViews, campaign: CampaignId, snapshot: &ObserverEconomySnapshot) {
        let reading = Reading {
            snapshot: snapshot.clone(),
            evidence: None,
            readings: None,
        };
        views.save(campaign, reading).expect("a view saves");
    }

    fn identity(snapshot: &ObserverEconomySnapshot) -> Identity {
        Identity {
            layout: SavedViews::at(PathBuf::new()).layout(),
            campaign: snapshot.campaign_id.clone(),
            period: snapshot.resolve_tick,
            foundation: snapshot.foundation_digest.clone(),
            tick_content_hash: snapshot.tick_content_hash.clone(),
            envelope: snapshot.envelope_digest.clone(),
        }
    }

    #[test]
    fn a_saved_view_reads_back_as_it_was_and_only_for_its_own_period() {
        let (views, campaign) = (views(), CampaignId::from_uuid(Uuid::from_u128(7)));
        let saved = view(campaign, 3);
        save(&views, campaign, &saved);
        let own = identity(&saved);
        let read = views.load(campaign, &own).expect("a sound file");
        assert_eq!(read.expect("a view").snapshot, saved);
        let mut other = identity(&saved);
        other.tick_content_hash = Some("00".repeat(32));
        assert!(views.load(campaign, &other).expect("read").is_none());
        other = identity(&saved);
        other.layout.push('2');
        assert!(views.load(campaign, &other).expect("read").is_none());
        other = identity(&saved);
        other.period = 4;
        assert!(views.load(campaign, &other).expect("read").is_none());

        let path = views.path(campaign, 3);
        let mut bytes = fs::read(&path).expect("the file");
        let middle = bytes.len() - 40;
        bytes[middle] ^= 1;
        fs::write(&path, bytes).expect("a damaged file");
        assert!(views.load(campaign, &own).is_err());
        fs::remove_dir_all(&views.root).expect("the folder goes");
    }

    #[test]
    fn a_newer_game_throws_away_the_view_of_an_older_one() {
        let (old, campaign) = (views(), CampaignId::from_uuid(Uuid::from_u128(7)));
        let new = SavedViews {
            root: old.root.clone(),
            game: "0.6.1".into(),
        };
        let saved = view(campaign, 3);
        save(&old, campaign, &saved);
        let own = Identity {
            layout: new.layout(),
            ..identity(&saved)
        };
        assert!(!new.stands(campaign, &own).expect("a sound file"));
        assert!(new.load(campaign, &own).expect("a sound file").is_none());
        save(&new, campaign, &saved);
        assert!(new.stands(campaign, &own).expect("a sound file"));
        assert!(!old
            .stands(campaign, &identity(&saved))
            .expect("a sound file"));
        fs::remove_dir_all(&old.root).expect("the folder goes");
    }

    #[test]
    fn a_client_waits_for_a_view_only_while_somebody_saves_them() {
        let views = views();
        assert!(!views.is_kept());
        let keeper = views.keep().expect("nobody else saves them");
        assert!(views.is_kept());
        assert!(views.keep().is_none(), "one process saves them");
        drop(keeper);
        assert!(!views.is_kept());
        fs::remove_dir_all(&views.root).expect("the folder goes");
    }

    #[test]
    fn a_client_that_waits_is_seen_until_it_stops() {
        let (views, campaign) = (views(), CampaignId::from_uuid(Uuid::from_u128(7)));
        assert_eq!(views.wanted(), None);
        let waits = views.want(campaign).expect("nobody else asks");
        assert_eq!(views.wanted(), Some(campaign));
        drop(waits);
        assert_eq!(views.wanted(), None);
        fs::remove_dir_all(&views.root).expect("the folder goes");
    }

    #[test]
    fn a_view_that_a_game_makes_is_seen_until_it_stands_or_is_given_up() {
        let (views, campaign) = (views(), CampaignId::from_uuid(Uuid::from_u128(7)));
        let other = CampaignId::from_uuid(Uuid::from_u128(8));
        assert!(!views.is_made(campaign));
        let making = views.make(campaign).expect("nobody else makes it");
        assert!(views.is_made(campaign) && !views.is_made(other));
        assert!(views.make(campaign).is_none(), "one game makes it");
        drop(making);
        assert!(!views.is_made(campaign));
        fs::remove_dir_all(&views.root).expect("the folder goes");
    }

    #[test]
    fn a_view_joins_the_others_only_once_its_period_is_committed() {
        let (views, campaign) = (views(), CampaignId::from_uuid(Uuid::from_u128(7)));
        save(&views, campaign, &view(campaign, 3));
        let next = view(campaign, 4);
        let stage = || {
            let reading = Reading {
                snapshot: next.clone(),
                evidence: None,
                readings: None,
            };
            views.stage(campaign, reading).expect("a view is written")
        };
        drop(stage());
        assert!(views.holds(campaign, 3) && !views.holds(campaign, 4));
        let files = || fs::read_dir(views.folder(campaign)).expect("the folder");
        assert_eq!(files().count(), 1, "a refused period leaves nothing");
        let staged = stage();
        assert!(views.holds(campaign, 3) && !views.holds(campaign, 4));
        views.stand(&staged).expect("the view stands");
        assert!(views.holds(campaign, 3) && views.holds(campaign, 4));
        assert_eq!(files().count(), 2);
        fs::remove_dir_all(&views.root).expect("the folder goes");
    }

    #[test]
    fn a_save_that_stopped_halfway_does_not_stop_the_next() {
        let (views, campaign) = (views(), CampaignId::from_uuid(Uuid::from_u128(7)));
        let folder = views.folder(campaign);
        fs::create_dir_all(&folder).expect("the folder");
        fs::write(folder.join(format!(".{}.tmp", std::process::id())), b"half").expect("a rest");
        save(&views, campaign, &view(campaign, 3));
        assert!(views.holds(campaign, 3));
        fs::remove_dir_all(&views.root).expect("the folder goes");
    }

    #[test]
    fn the_campaign_played_last_keeps_a_year_and_a_few_others_their_newest_view() {
        let views = views();
        let campaigns: Vec<_> = (1..=6_u128)
            .map(|id| CampaignId::from_uuid(Uuid::from_u128(id)))
            .collect();
        for campaign in &campaigns {
            for period in 1..=15 {
                save(&views, *campaign, &view(*campaign, period));
            }
        }
        let kept = |campaign| {
            (1..=15)
                .filter(|period| views.holds(campaign, *period))
                .collect::<Vec<_>>()
        };
        assert_eq!(kept(campaigns[5]), (3..=15).collect::<Vec<_>>());
        for campaign in &campaigns[2..5] {
            assert_eq!(kept(*campaign), [15]);
        }
        let folders = fs::read_dir(&views.root).expect("the folder").count();
        assert_eq!(folders, CAMPAIGNS_KEPT);
        fs::remove_dir_all(&views.root).expect("the folder goes");
    }
}
