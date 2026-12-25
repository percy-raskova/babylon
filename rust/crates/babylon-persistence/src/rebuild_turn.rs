//! One large rebuild at a time (ADR465). After a turn commits, the Archive's writer and the publisher of the
//! economic records each read the committed world again, in two processes, and each needs several gigabytes
//! while it does. Two session locks in the database they share keep those apart: one belongs to the rebuild that
//! runs, the other to the turn being played. The records also leave a turn to its own memory: they start none of
//! theirs while one is played, and in a running game they drop the one they are at when a turn begins.
//!
//! Waiting only spares the computer's memory. A rebuild that can't ask for the lock goes ahead without it, and so
//! does one that has waited five minutes, but for the records of a running game. Playing a turn never waits for a
//! rebuild.

use std::sync::mpsc::{self, RecvTimeoutError, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use crate::identity::CampaignId;
use postgres::error::SqlState;
use postgres::{Client, Config, Error, NoTls};

/// The lock of the rebuild that runs, next to the schema's own.
const REBUILD_KEY: i64 = 0xbab1_0538;
/// The lock of the turn being played.
const PLAYED_KEY: i64 = 0xbab1_0539;
/// How long one wait stays in a lock's queue before the caller asks whether to go on.
const PATIENCE: &str = "SET lock_timeout = '1s'; SET statement_timeout = '10s'";
/// How long a rebuild waits before it goes ahead.
const LIMIT: Duration = Duration::from_secs(300);
/// How long the records leave the Archive's writer to ask first after a commit.
pub(crate) const HEAD_START: Duration = Duration::from_secs(3);
/// How often the records look for a free moment, and for a turn that begins while they work.
const LOOK_AGAIN: Duration = Duration::from_millis(500);
/// Whether anyone holds a lock of this database. Unlike asking for the lock, looking never stands in a turn's way.
const HELD: &str = "SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_locks l
    JOIN pg_catalog.pg_database d ON d.oid=l.database AND d.datname=pg_catalog.current_database()
    WHERE l.locktype='advisory' AND l.granted AND l.objsubid=1
      AND (l.classid::bigint<<32|l.objid::bigint)=$1)";

fn connect(config: &Config) -> Option<Client> {
    let mut client = config.connect(NoTls).ok()?;
    client.batch_execute(PATIENCE).ok()?;
    Some(client)
}

/// A session lock, held while its own connection lives.
struct Held {
    client: Client,
    key: i64,
}

impl Held {
    /// The lock in the order it was asked for: none after one round of patience, or where the database refuses.
    fn queued(client: &mut Client, key: i64) -> Result<bool, Error> {
        match client.execute("SELECT pg_catalog.pg_advisory_lock($1)", &[&key]) {
            Ok(_) => Ok(true),
            Err(error) if error.code() == Some(&SqlState::LOCK_NOT_AVAILABLE) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// The lock at once, or not.
    fn at_once(client: &mut Client, key: i64) -> Result<bool, Error> {
        client
            .query_one("SELECT pg_catalog.pg_try_advisory_lock($1)", &[&key])?
            .try_get(0)
    }

    fn give_back(client: &mut Client, key: i64) -> Result<u64, Error> {
        client.execute("SELECT pg_catalog.pg_advisory_unlock($1)", &[&key])
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // Closing the connection would release the lock too, but only once the server has seen it close.
        let _ = Self::give_back(&mut self.client, self.key);
    }
}

/// The claim of a running game on the records of the campaign it plays: it stores them itself, from the turn that
/// closed each period, so the publisher leaves them alone (ADR465 R7).
pub(crate) struct OwnRecords {
    _held: Held,
}

impl OwnRecords {
    /// The lock of one campaign's records, apart from the other two by its first bits.
    fn key(campaign: CampaignId) -> i64 {
        let mut key = [0; 8];
        key.copy_from_slice(&campaign.canonical_bytes()[8..]);
        key[..2].copy_from_slice(b"OR");
        i64::from_be_bytes(key)
    }

    /// None where the database refuses the claim or another game holds it.
    pub(crate) fn claim(config: &Config, campaign: CampaignId) -> Option<Self> {
        let mut client = connect(config)?;
        let key = Self::key(campaign);
        Held::queued(&mut client, key).ok()?.then_some(Self {
            _held: Held { client, key },
        })
    }

    /// Whether a running game stores this campaign's records.
    pub(crate) fn claimed(client: &mut Client, campaign: CampaignId) -> Result<bool, Error> {
        client.query_one(HELD, &[&Self::key(campaign)])?.try_get(0)
    }
}

/// The turn being played, from the player's order to its commit.
pub(crate) struct PlayedTurn {
    _held: Held,
}

impl PlayedTurn {
    /// Mark a turn as being played; none where the database refuses the mark, and the turn goes on without it.
    pub(crate) fn begin(config: &Config) -> Option<Self> {
        let mut client = connect(config)?;
        // Only the instant in which the records look for a played turn can stand in its way.
        let key = PLAYED_KEY;
        if !Held::queued(&mut client, key).ok()? {
            return None;
        }
        Some(Self {
            _held: Held { client, key },
        })
    }
}

/// The right to rebuild.
pub(crate) struct RebuildTurn {
    _held: Held,
    /// Ends the lookout for a played turn with the rebuild.
    _lookout: Option<Sender<()>>,
}

/// Call `drop_everything` once a turn is played before the sender is dropped.
fn look_out(config: &Config, drop_everything: fn()) -> Option<Sender<()>> {
    let mut client = connect(config)?;
    let (working, ended) = mpsc::channel::<()>();
    thread::spawn(move || {
        while ended.recv_timeout(LOOK_AGAIN) == Err(RecvTimeoutError::Timeout) {
            let Ok(row) = client.query_one(HELD, &[&PLAYED_KEY]) else {
                return;
            };
            let played: bool = row.try_get(0).unwrap_or(false);
            if played && ended.try_recv() == Err(TryRecvError::Empty) {
                return drop_everything();
            }
        }
    });
    Some(working)
}

impl RebuildTurn {
    /// Wait for the rebuild that runs, in the order the rebuilds asked, while `wanted` holds.
    pub(crate) fn wait(config: &Config, wanted: impl Fn() -> bool) -> Option<Self> {
        let started = Instant::now();
        let mut client = connect(config)?;
        let key = REBUILD_KEY;
        while wanted() && started.elapsed() < LIMIT {
            if Held::queued(&mut client, key).ok()? {
                return Some(Self {
                    _held: Held { client, key },
                    _lookout: None,
                });
            }
        }
        None
    }

    /// The right once no other rebuild runs and no turn is being played. `before_waiting` runs once if it isn't
    /// free at once. After a wait the way has to stay free for a moment, so that the Archive's writer, which the
    /// same commit woke, goes first.
    ///
    /// With `give_way` it waits as long as turns follow each other, and calls that once a turn begins before the
    /// rebuild has ended. Without, it is asked for in order after five minutes, beside the turn.
    pub(crate) fn at_rest(
        config: &Config,
        give_way: Option<fn()>,
        before_waiting: impl FnOnce(),
    ) -> Option<Self> {
        let started = Instant::now();
        let mut client = connect(config)?;
        let taken = |client: Client| Self {
            _held: Held {
                client,
                key: REBUILD_KEY,
            },
            _lookout: give_way.and_then(|give_way| look_out(config, give_way)),
        };
        if Self::free(&mut client).ok()? {
            return Some(taken(client));
        }
        before_waiting();
        while give_way.is_some() || started.elapsed() < LIMIT {
            thread::sleep(LOOK_AGAIN);
            if Self::free(&mut client).ok()? {
                Held::give_back(&mut client, REBUILD_KEY).ok()?;
                thread::sleep(HEAD_START);
                if Self::free(&mut client).ok()? {
                    return Some(taken(client));
                }
            }
        }
        Self::wait(config, || true)
    }

    /// Take the rebuild's lock if it is free and no turn is being played.
    fn free(client: &mut Client) -> Result<bool, Error> {
        if !Held::at_once(client, REBUILD_KEY)? {
            return Ok(false);
        }
        if Held::at_once(client, PLAYED_KEY)? {
            Held::give_back(client, PLAYED_KEY)?;
            return Ok(true);
        }
        Held::give_back(client, REBUILD_KEY)?;
        Ok(false)
    }
}
