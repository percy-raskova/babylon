//! One large rebuild at a time (ADR465). After a turn commits, the Archive's writer and the publisher of the
//! economic records each read the committed world again, in two processes, and each needs several gigabytes
//! while it does. Two session locks in the database they share keep those apart: one belongs to the rebuild that
//! runs, the other to the turn being played. The records also leave a turn to its own memory: they start none of
//! theirs while one is played.
//!
//! Waiting only spares the computer's memory. A rebuild that can't ask for the lock, or has waited five minutes,
//! goes ahead without it, and playing a turn never waits for a rebuild.

use std::thread;
use std::time::{Duration, Instant};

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
/// How often the records look for a free moment.
const LOOK_AGAIN: Duration = Duration::from_millis(500);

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
                });
            }
        }
        None
    }

    /// The right once no other rebuild runs and no turn is being played. `before_waiting` runs once if it isn't
    /// free at once. After a wait the way has to stay free for a moment, so that the Archive's writer, which the
    /// same commit woke, goes first. Where turns follow each other without a rest for five minutes, it is asked for
    /// in order, beside the turn.
    pub(crate) fn at_rest(config: &Config, before_waiting: impl FnOnce()) -> Option<Self> {
        let started = Instant::now();
        let mut client = connect(config)?;
        let key = REBUILD_KEY;
        if Self::free(&mut client).ok()? {
            return Some(Self {
                _held: Held { client, key },
            });
        }
        before_waiting();
        while started.elapsed() < LIMIT {
            thread::sleep(LOOK_AGAIN);
            if Self::free(&mut client).ok()? {
                Held::give_back(&mut client, key).ok()?;
                thread::sleep(HEAD_START);
                if Self::free(&mut client).ok()? {
                    return Some(Self {
                        _held: Held { client, key },
                    });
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
