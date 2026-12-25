//! The running game stores the records of its own periods (ADR465 R7). The turn that closes a period works its rows
//! out while its world is at hand, and a thread of the game stores them while the next turn is played, so nobody
//! reads that world again.
use super::company_books::{ClosedPeriodBooks, CompanyPublication};
use super::{
    storage, ClosedWorld, JournalError, JournalFounding, MoneyJournalWriter, PeriodRecords,
};
use crate::company_statements::CompanyBooks;
use crate::identity::CampaignId;
use crate::material_runtime::MaterialRuntimeFoundation;
use crate::rebuild_turn::OwnRecords;
use crate::recorded_labor::RecordedLaborLedger;
use babylon_material_circuit::MaterialCatalog;
use babylon_tick::material_replay::IdentifiedMaterialTick;
use babylon_tick::material_world::MaterialWorldRegister;
use postgres::Config;
use std::sync::mpsc::{self, SyncSender};
use std::thread::{self, JoinHandle};

/// How many closed periods may wait behind the one being stored. A turn that closes one more waits for the oldest.
const WAITING: usize = 1;

/// What the records of a period go on from: the hours in every stock, and the companies' books.
pub(crate) struct RecordsCarry {
    ledger: RecordedLaborLedger,
    books: Option<CompanyBooks>,
}

impl RecordsCarry {
    pub(super) fn at_founding(
        foundation: &MaterialRuntimeFoundation,
    ) -> Result<Self, JournalError> {
        let capture = foundation
            .graph_foundation()
            .content_bundle()
            .economic_catalog()
            .ok_or(JournalError::Projection)?;
        Ok(Self {
            ledger: RecordedLaborLedger::from_foundation(
                foundation.material_catalog(),
                foundation.digest(),
                &foundation.register,
            )
            .map_err(|_| JournalError::Projection)?,
            books: capture
                .national_companies()
                .map(|_| CompanyBooks::open(capture, foundation.register.state()))
                .transpose()
                .map_err(|_| JournalError::Projection)?,
        })
    }

    /// Work out a period's rows. What it goes on from then stands at the period's end.
    fn close(
        &mut self,
        founding: &JournalFounding,
        catalog: &MaterialCatalog,
        world: &ClosedWorld<'_>,
    ) -> Result<PeriodRecords, JournalError> {
        let report = self
            .ledger
            .advance(catalog, world.opening, world.closing, world.receipts)
            .map_err(|_| JournalError::Projection)?;
        let checkpoint = self
            .ledger
            .checkpoint()
            .map_err(|_| JournalError::Projection)?;
        let company = self
            .books
            .as_mut()
            .map(|books| {
                CompanyPublication::close(
                    books,
                    &ClosedPeriodBooks {
                        period: &world.period,
                        before: world.opening.state(),
                        after: world.closing.state(),
                        receipts: world.receipts,
                    },
                )
            })
            .transpose()?;
        PeriodRecords::of(founding, world, (&report, checkpoint), company)
    }
}

/// Stores the rows of a game's periods on a thread of its own, oldest first. While it lives, the program that
/// publishes records leaves this campaign's to it.
struct RecordsWriter {
    periods: Option<SyncSender<PeriodRecords>>,
    thread: Option<JoinHandle<()>>,
}

impl RecordsWriter {
    /// None where the database refuses the claim on this campaign's records.
    fn start(config: &Config, campaign: CampaignId, founding: &JournalFounding) -> Option<Self> {
        let writer = MoneyJournalWriter::connect(config)
            .inspect_err(|cause| eprintln!("the game leaves its records to the publisher: {cause}"))
            .ok()?;
        let own = OwnRecords::claim(config, campaign)?;
        let founding = founding.clone();
        let (periods, closed) = mpsc::sync_channel::<PeriodRecords>(WAITING);
        let thread = thread::spawn(move || {
            // The claim ends with the thread, so what a refused period leaves undone goes to the publisher.
            let _own = own;
            for records in closed {
                if let Err(cause) = writer.publish_handed(&founding, &records) {
                    eprintln!(
                        "the records of period {} are left to the publisher: {cause}",
                        records.period.identity.resolve_tick()
                    );
                    return;
                }
            }
        });
        Some(Self {
            periods: Some(periods),
            thread: Some(thread),
        })
    }

    /// Whether the thread took the period. It has ended where a period before it was refused.
    fn store(&self, records: PeriodRecords) -> bool {
        self.periods
            .as_ref()
            .is_some_and(|periods| periods.send(records).is_ok())
    }
}

impl Drop for RecordsWriter {
    fn drop(&mut self) {
        // The periods already closed are stored before the game ends or opens another campaign.
        self.periods = None;
        if let Some(thread) = self.thread.take() {
            // A thread that panicked leaves its period to the publisher, as a refused one does.
            let _ = thread.join();
        }
    }
}

/// The game's own part in the records of its campaign.
pub(crate) struct GameRecords {
    /// None where the campaign keeps no records.
    founding: Option<JournalFounding>,
    /// None while the period before the next one hasn't been stored, as after a crash.
    carry: Option<RecordsCarry>,
    writer: Option<RecordsWriter>,
    /// Where this process stores the campaign's records; none where it only plays periods.
    storage: Option<Config>,
}

/// A period's rows and what the next period goes on from, until the period is committed.
pub(crate) struct ClosedRecords {
    carry: RecordsCarry,
    rows: PeriodRecords,
}

impl GameRecords {
    /// Keep what the records need of a founding that is about to be played from, at its opening or later.
    pub(crate) fn of(foundation: &MaterialRuntimeFoundation, at_opening: bool) -> Self {
        Self {
            founding: JournalFounding::before_play(foundation).ok(),
            carry: at_opening
                .then(|| RecordsCarry::at_founding(foundation).ok())
                .flatten(),
            writer: None,
            storage: None,
        }
    }

    /// Store the records of every period played from here on.
    pub(crate) fn play(&mut self, storage: &Config) {
        self.storage = Some(storage.clone());
    }

    /// Get ready for the next period. Where the game doesn't know what it goes on from, that is read from the records
    /// of the last period, once they are stored.
    pub(crate) fn ready(
        &mut self,
        campaign: CampaignId,
        catalog: &MaterialCatalog,
        opening: (&MaterialWorldRegister, Option<&IdentifiedMaterialTick>),
    ) {
        let (Some(founding), Some(config)) = (self.founding.as_ref(), self.storage.as_ref()) else {
            return;
        };
        if self.carry.is_none() {
            // A writer without anything to go on from has refused a period. Its claim ends here.
            self.writer = None;
            let (register, tail) = opening;
            self.carry = tail.and_then(|tail| {
                storage::stored_carry(config, campaign, tail)
                    .ok()
                    .flatten()
                    .and_then(|stored| stored.restore(founding, catalog, register, campaign, tail))
            });
        }
        if self.carry.is_some() && self.writer.is_none() {
            self.writer = RecordsWriter::start(config, campaign, founding);
        }
    }

    /// What the closing period's rows are worked out with; none where nobody stores them. A period that then isn't
    /// committed, or whose rows can't be worked out, leaves nothing to go on from.
    pub(crate) fn closing(&mut self) -> Option<(&JournalFounding, RecordsCarry)> {
        // A period that closes without a writer leaves nothing to go on from either, so it is taken first.
        let carry = self.carry.take()?;
        self.writer.as_ref()?;
        Some((self.founding.as_ref()?, carry))
    }

    /// Take the rows of a period that is now committed.
    pub(crate) fn committed(&mut self, closed: Option<ClosedRecords>) {
        let Some(ClosedRecords { carry, rows }) = closed else {
            return;
        };
        if self
            .writer
            .as_ref()
            .is_some_and(|writer| writer.store(rows))
        {
            self.carry = Some(carry);
        }
    }
}

impl ClosedRecords {
    /// Work out the rows of the period that is closing.
    pub(crate) fn of(
        founding: &JournalFounding,
        mut carry: RecordsCarry,
        catalog: &MaterialCatalog,
        world: &ClosedWorld<'_>,
    ) -> Result<Self, JournalError> {
        let rows = carry.close(founding, catalog, world)?;
        Ok(Self { carry, rows })
    }
}

/// What the records of the last stored period leave to go on from.
pub(super) struct StoredCarry {
    pub(super) labor: (Vec<u8>, [u8; 32]),
    pub(super) company: Option<(Vec<u8>, [u8; 32])>,
}

impl StoredCarry {
    /// None where it doesn't belong to this register.
    fn restore(
        self,
        founding: &JournalFounding,
        catalog: &MaterialCatalog,
        register: &MaterialWorldRegister,
        campaign: CampaignId,
        tail: &IdentifiedMaterialTick,
    ) -> Option<RecordsCarry> {
        let (bytes, sha256) = self.labor;
        let ledger = RecordedLaborLedger::restore_checkpoint(
            catalog,
            founding.digest,
            register,
            &bytes,
            sha256,
        )
        .ok()?;
        let books = match (&founding.companies, self.company) {
            (Some(companies), Some((bytes, sha256))) => {
                let mut books = CompanyBooks::for_checkpoint(&companies.roster).ok()?;
                books
                    .restore(
                        campaign,
                        founding.digest,
                        tail.result_world_hash(),
                        tail.resolve_tick().checked_add(1)?,
                        &bytes,
                        sha256,
                    )
                    .ok()?;
                Some(books)
            }
            (None, None) => None,
            _ => return None,
        };
        Some(RecordsCarry { ledger, books })
    }
}
