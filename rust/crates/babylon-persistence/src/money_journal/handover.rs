//! The running game stores the records of its own periods (ADR465 R7). Once a period is committed, a thread of the game
//! works its rows out from the worlds that play goes on from, and another stores them, so nobody reads those worlds
//! again and the player waits for neither.
use super::company_books::{ClosedPeriodBooks, CompanyPublication};
use super::{
    storage, ClosedWorld, JournalError, JournalFounding, MoneyJournalWriter, PeriodRecords,
    RecordedPeriod,
};
use crate::company_statements::CompanyBooks;
use crate::identity::CampaignId;
use crate::material_runtime::MaterialRuntimeFoundation;
use crate::production_projection::diagnostics::{Stage, Timing};
use crate::rebuild_turn::OwnRecords;
use crate::recorded_labor::RecordedLaborLedger;
use babylon_material_circuit::MaterialCatalog;
use babylon_tick::material_replay::{CommittedPeriod, IdentifiedMaterialTick};
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};
use babylon_tick::shared::Shared;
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
    pub(crate) fn at_founding(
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
}

impl Drop for RecordsWriter {
    fn drop(&mut self) {
        // The periods already closed are stored before the game ends or opens another campaign: whoever still works one
        // out holds a sender too, and the thread ends with the last of them.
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
    founding: Option<Shared<JournalFounding>>,
    /// None while the period before the next one hasn't been stored, as after a crash.
    carry: Option<RecordsCarry>,
    /// Works out the rows of the last committed period, and answers what the next one goes on from.
    working: Option<JoinHandle<Option<RecordsCarry>>>,
    writer: Option<RecordsWriter>,
    /// Where this process stores the campaign's records; none where it only plays periods.
    storage: Option<Config>,
}

/// A committed period and the worlds on both sides of it.
pub(crate) struct ClosedPeriodWorld {
    period: RecordedPeriod,
    opening: Shared<MaterialWorldRegister>,
    closing: Shared<MaterialWorldRegister>,
    catalog: Shared<MaterialCatalog>,
    receipts: Shared<MaterialTickReceipts>,
}

impl ClosedPeriodWorld {
    /// None without the period's receipts: they can't be read, or nobody keeps records.
    pub(crate) fn of(
        campaign_id: CampaignId,
        period: &CommittedPeriod,
        receipts: Option<Shared<MaterialTickReceipts>>,
    ) -> Option<Self> {
        Some(Self {
            period: RecordedPeriod {
                campaign_id,
                identity: period.identity,
            },
            opening: period.opening.clone(),
            closing: period.closing.clone(),
            catalog: period.catalog.clone(),
            receipts: receipts?,
        })
    }

    /// The period's rows. Records that can't be worked out here are left to their publisher, and never stop play.
    pub(crate) fn records(
        &self,
        founding: &JournalFounding,
        carry: &mut RecordsCarry,
    ) -> Option<PeriodRecords> {
        let _timing = Timing::start(Stage::JournalSource, self.period.identity.resolve_tick());
        let world = ClosedWorld {
            period: RecordedPeriod {
                campaign_id: self.period.campaign_id,
                identity: self.period.identity,
            },
            opening: &self.opening,
            closing: &self.closing,
            receipts: &self.receipts,
        };
        carry
            .close(founding, &self.catalog, &world)
            .inspect_err(|cause| eprintln!("the records of a period: {cause}"))
            .ok()
    }
}

impl GameRecords {
    /// Keep what the records need of a founding that is about to be played from, at its opening or later.
    pub(crate) fn of(foundation: &MaterialRuntimeFoundation, at_opening: bool) -> Self {
        Self {
            founding: JournalFounding::before_play(foundation)
                .ok()
                .map(Shared::of),
            carry: at_opening
                .then(|| RecordsCarry::at_founding(foundation).ok())
                .flatten(),
            working: None,
            writer: None,
            storage: None,
        }
    }

    /// Store the records of every period played from here on.
    pub(crate) fn play(&mut self, storage: &Config) {
        self.storage = Some(storage.clone());
    }

    /// Get ready for the next period: wait until the last one is worked out. Where the game doesn't know what the next
    /// goes on from, that is read from the records of the last period, once they are stored.
    pub(crate) fn ready(
        &mut self,
        campaign: CampaignId,
        catalog: &MaterialCatalog,
        opening: (&MaterialWorldRegister, Option<&IdentifiedMaterialTick>),
    ) {
        if let Some(working) = self.working.take() {
            // A thread that panicked leaves its period to the publisher, as a refused one does.
            self.carry = working.join().ok().flatten();
        }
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

    /// Whether the rows of the next period will be worked out here.
    pub(crate) fn are_kept(&self) -> bool {
        self.founding.is_some() && self.carry.is_some() && self.writer.is_some()
    }

    /// Work out and store the rows of a period that is now committed, beside play. A period without a world, or whose
    /// rows can't be worked out or stored, leaves nothing to go on from.
    pub(crate) fn committed(&mut self, closed: Option<ClosedPeriodWorld>) {
        let carry = self.carry.take();
        let periods = self
            .writer
            .as_ref()
            .and_then(|writer| writer.periods.clone());
        let (Some(mut carry), Some(periods), Some(founding), Some(closed)) =
            (carry, periods, self.founding.clone(), closed)
        else {
            return;
        };
        self.working = Some(thread::spawn(move || {
            let rows = closed.records(&founding, &mut carry)?;
            // The worlds go before the rows wait for their turn.
            drop(closed);
            // The writer has ended where a period before this one was refused.
            periods.send(rows).is_ok().then_some(carry)
        }));
    }

    /// Forget what the next period would go on from.
    pub(crate) fn let_go(&mut self) {
        self.carry = None;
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
