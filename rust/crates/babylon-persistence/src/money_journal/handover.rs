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
use crate::material_runtime::{MaterialRuntimeError, MaterialRuntimeFoundation, StoredPeriods};
use crate::production_projection::diagnostics::{Stage, Timing};
use crate::rebuild_turn::{OwnRecords, RebuildTurn};
use crate::recorded_labor::RecordedLaborLedger;
use babylon_material_circuit::MaterialCatalog;
use babylon_tick::material_replay::{CommittedPeriod, IdentifiedMaterialTick};
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};
use babylon_tick::shared::Shared;
use postgres::Config;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TryRecvError};
use std::thread::{self, JoinHandle};

/// How many closed periods may wait behind the one being stored. A turn that closes one more waits for the oldest.
const WAITING: usize = 1;

/// The most periods whose records a game that is stopped dead can still owe: one that waited, the one being stored
/// before it, and the one being worked out.
const OWED: u64 = 3;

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

    /// The same. Records that can't be worked out here are left to their publisher, and never stop play.
    fn rows(
        &mut self,
        founding: &JournalFounding,
        catalog: &MaterialCatalog,
        world: &ClosedWorld<'_>,
    ) -> Option<PeriodRecords> {
        let _timing = Timing::start(Stage::JournalSource, world.period.identity.resolve_tick());
        self.close(founding, catalog, world)
            .inspect_err(|cause| eprintln!("the records of a period: {cause}"))
            .ok()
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
    /// None while the period before the next one hasn't been stored.
    carry: Option<RecordsCarry>,
    /// What a game that was stopped dead left undone.
    owed: Option<OwedRecords>,
    /// Works out the rows of the last committed period, and answers what the next one goes on from.
    working: Option<JoinHandle<Option<RecordsCarry>>>,
    /// Calls off what is owed once the game ends, before `writer` waits for the rows that are worked out already. The
    /// next opening makes the rest.
    ending: Option<Sender<()>>,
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

    /// The period's rows.
    pub(crate) fn records(
        &self,
        founding: &JournalFounding,
        carry: &mut RecordsCarry,
    ) -> Option<PeriodRecords> {
        let world = ClosedWorld {
            period: RecordedPeriod {
                campaign_id: self.period.campaign_id,
                identity: self.period.identity,
            },
            opening: &self.opening,
            closing: &self.closing,
            receipts: &self.receipts,
        };
        carry.rows(founding, &self.catalog, &world)
    }
}

/// The periods whose records a game still owed when it was stopped dead, made again from its save.
struct OwedRecords {
    save: StoredPeriods,
    /// The last recorded period; zero where none is.
    recorded: u64,
    /// The last period played.
    played: u64,
}

/// Where the owed rows go, and what they are worked out from beside the save.
struct OwedTo {
    storage: Config,
    founding: Shared<JournalFounding>,
    catalog: Shared<MaterialCatalog>,
    periods: SyncSender<PeriodRecords>,
    /// Closed once the game ends.
    ending: Receiver<()>,
}

impl OwedRecords {
    /// What the first owed period goes on from, and the world it began from. `at_founding` where nothing is recorded.
    fn start(
        &self,
        to: &OwedTo,
        at_founding: Option<RecordsCarry>,
    ) -> Result<Option<(RecordsCarry, MaterialWorldRegister)>, MaterialRuntimeError> {
        if self.recorded == 0 {
            let opening = self.save.opening(&to.catalog)?;
            return Ok(at_founding.map(|carry| (carry, opening)));
        }
        let last = self.save.period(&to.catalog, self.recorded)?;
        let campaign = self.save.campaign();
        Ok(storage::stored_carry(&to.storage, campaign, &last.identity)
            .ok()
            .flatten()
            .and_then(|stored| {
                stored.restore(
                    &to.founding,
                    &to.catalog,
                    &last.register,
                    campaign,
                    &last.identity,
                )
            })
            .map(|carry| (carry, last.register)))
    }

    /// Work the owed rows out, oldest first, and answer what the next period goes on from. None where the game ends
    /// before, or where one of them can't be made: its publisher then says so.
    fn make(self, to: &OwedTo, at_founding: Option<RecordsCarry>) -> Option<RecordsCarry> {
        let said =
            |cause: &MaterialRuntimeError| eprintln!("the records a game still owed: {cause}");
        let playing = || to.ending.try_recv() == Err(TryRecvError::Empty);
        let mut at_founding = at_founding;
        let mut goes_on = None;
        for tick in self.recorded.checked_add(1)?..=self.played {
            // A turn that begins has the publisher drop its own rebuild, so the player waits for this one alone.
            let turn = RebuildTurn::wait(&to.storage, playing);
            if !playing() {
                return None;
            }
            let (mut carry, opening) = match goes_on.take() {
                Some(goes_on) => goes_on,
                None => self
                    .start(to, at_founding.take())
                    .inspect_err(said)
                    .ok()
                    .flatten()?,
            };
            let period = self.save.period(&to.catalog, tick).inspect_err(said).ok()?;
            let world = ClosedWorld {
                period: RecordedPeriod {
                    campaign_id: self.save.campaign(),
                    identity: period.identity,
                },
                opening: &opening,
                closing: &period.register,
                receipts: &period.receipts,
            };
            let rows = carry.rows(&to.founding, &to.catalog, &world)?;
            // The world before it, its receipts and the right to rebuild go before the rows wait for their turn.
            drop((opening, period.receipts, turn));
            to.periods.send(rows).ok()?;
            goes_on = Some((carry, period.register));
        }
        goes_on.map(|(carry, _)| carry)
    }
}

impl GameRecords {
    /// For a campaign that begins from `foundation`.
    pub(crate) fn at_opening(foundation: &MaterialRuntimeFoundation) -> Self {
        Self::of(foundation, true)
    }

    /// For a campaign that goes on from its save. `recorded` is the last of its periods that has records, and `played`
    /// the last of them all; zero where there is none. `save` reads the periods between them.
    pub(crate) fn opened_again(
        foundation: &MaterialRuntimeFoundation,
        (recorded, played): (u64, u64),
        save: impl FnOnce() -> StoredPeriods,
    ) -> Self {
        // More than a game can owe was played without records, or by a version that left them to the publisher.
        let owes = (1..=OWED).contains(&played.saturating_sub(recorded));
        let mut records = Self::of(foundation, played == 0 || (owes && recorded == 0));
        records.owed = (owes && records.founding.is_some()).then(|| OwedRecords {
            save: save(),
            recorded,
            played,
        });
        records
    }

    /// Keep what the records need of a founding that is about to be played from, before its first record or later.
    fn of(foundation: &MaterialRuntimeFoundation, unrecorded: bool) -> Self {
        Self {
            founding: JournalFounding::before_play(foundation)
                .ok()
                .map(Shared::of),
            carry: unrecorded
                .then(|| RecordsCarry::at_founding(foundation).ok())
                .flatten(),
            owed: None,
            working: None,
            ending: None,
            writer: None,
            storage: None,
        }
    }

    /// Store the records of every period played from here on.
    pub(crate) fn play(&mut self, storage: &Config) {
        self.storage = Some(storage.clone());
    }

    /// Make the records that the game still owed when it was stopped, beside whatever follows. The next period waits
    /// until they are worked out, so a game never owes more than it did. Answers whether it owed any.
    pub(crate) fn catch_up(&mut self, catalog: &Shared<MaterialCatalog>) -> bool {
        let Some(owed) = self.owed.take() else {
            return false;
        };
        let at_founding = self.carry.take();
        let (Some(founding), Some(storage)) = (self.founding.clone(), self.storage.clone()) else {
            return true;
        };
        self.writer = RecordsWriter::start(&storage, owed.save.campaign(), &founding);
        let Some(periods) = self
            .writer
            .as_ref()
            .and_then(|writer| writer.periods.clone())
        else {
            return true;
        };
        let (ending, ended) = mpsc::channel();
        self.ending = Some(ending);
        let to = OwedTo {
            storage,
            founding,
            catalog: catalog.clone(),
            periods,
            ending: ended,
        };
        self.working = Some(thread::spawn(move || owed.make(&to, at_founding)));
        true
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
            self.ending = None;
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
        // A period played before they were asked for leaves them to the publisher.
        self.owed = None;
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
