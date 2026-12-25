//! Discover gaps in committed material history and publish them on a separate connection.
use super::{storage, JournalError, MoneyJournalWriter};
use crate::identity::CampaignId;
use crate::observer_reader::{
    self, Keeper, ObserverEconomyError, ObserverEconomyReader, ObserverMaterialCursor,
    ObserverVisibility, SavedViews,
};
use crate::rebuild_turn::{self, OwnRecords, RebuildTurn};
use crate::ARCHIVE_WAKEUP_CHANNEL;
use postgres::fallible_iterator::FallibleIterator as _;
use postgres::Client;
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::time::Duration;
use uuid::Uuid;

const BATCH_SIZE: i64 = 8;
/// The newest period of every campaign, for the one that a running game plays.
const NEWEST: &str = "SELECT campaign_id FROM public.v_committed_tick_status_v1
    WHERE envelope_layout_version=4 AND resolve_tick>0 AND ($1::uuid IS NULL OR campaign_id=$1)
    GROUP BY campaign_id ORDER BY campaign_id";
const PENDING: &str = "SELECT t.campaign_id,t.resolve_tick,
    NOT EXISTS (SELECT 1 FROM public.v_committed_tick_status_v1 l
        WHERE l.campaign_id=t.campaign_id AND l.resolve_tick>t.resolve_tick) AS newest
    FROM public.v_committed_tick_status_v1 t
    JOIN public.v_material_campaign_identity_v2 f USING (campaign_id)
    WHERE t.envelope_layout_version=4 AND t.resolve_tick>0
      AND ($1::uuid IS NULL OR t.campaign_id=$1)
      AND ($2::uuid IS NULL OR (t.campaign_id,t.resolve_tick)>($2,$3::bigint))
      AND NOT EXISTS (SELECT 1 FROM public.v_observer_money_journal_period_v1 p
          WHERE p.campaign_id=t.campaign_id AND p.resolve_tick=t.resolve_tick)
    ORDER BY t.campaign_id,t.resolve_tick LIMIT $4";

#[derive(Debug)]
pub enum JournalQueueError {
    Discovery(JournalError),
    Publication {
        campaign: CampaignId,
        period: u64,
        cause: JournalError,
    },
}
impl Display for JournalQueueError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Discovery(cause) => write!(f, "projection discovery: {cause}"),
            Self::Publication {
                campaign,
                period,
                cause,
            } => write!(
                f,
                "projection campaign {} period {period}: {cause}",
                campaign.as_uuid()
            ),
        }
    }
}
impl std::error::Error for JournalQueueError {}

/// Whether the campaign's stored founding is not one this version of the game makes.
const fn founded_by_another_version(cause: &JournalError) -> bool {
    matches!(
        cause,
        JournalError::Observer(ObserverEconomyError::ScenarioMismatch)
    )
}

/// The database owns coverage. This bounded bookmark only spreads one pass across batches.
pub struct JournalQueue<'a> {
    listener: Client,
    observer: &'a ObserverEconomyReader,
    writer: &'a MoneyJournalWriter,
    scope: Option<CampaignId>,
    after: Option<(Uuid, i64)>,
    /// Campaigns this connection found founded on another version's content. Their founding is
    /// stored and never changes, and each try rebuilds the whole of it before it refuses.
    set_aside: BTreeSet<Uuid>,
    cursor: Option<ObserverMaterialCursor>,
    /// Where the newest period's finished full view is kept for the client (ADR399).
    views: Option<SavedViews>,
    /// Tells the client to wait for the view of a period just closed. Let go while views cannot be saved.
    keeper: Option<Keeper>,
    /// Drops the work in hand and its memory once a turn begins (ADR465).
    give_way: Option<fn()>,
}

impl<'a> JournalQueue<'a> {
    /// How long a caller that a commit woke waits before it publishes. The same commit wakes the Archive's writer,
    /// whose pages are few and are the ones a player opens first, so it gets to ask for its rebuild first (ADR465).
    pub const HEAD_START: Duration = rebuild_turn::HEAD_START;

    /// Register for post-commit wakeups before the first discovery snapshot.
    /// Pass a campaign to restrict discovery to that exact recorded identity.
    /// # Errors
    /// Refuses a different writer target, an unconfined observer, or a connection failure.
    pub fn connect(
        observer: &'a ObserverEconomyReader,
        writer: &'a MoneyJournalWriter,
        scope: Option<CampaignId>,
    ) -> Result<Self, JournalError> {
        writer.require_target(observer)?;
        let mut listener = storage::open_observer(observer)?;
        listener
            .batch_execute(&format!("LISTEN {ARCHIVE_WAKEUP_CHANNEL}"))
            .map_err(|_| JournalError::Database)?;
        Ok(Self {
            listener,
            observer,
            writer,
            scope,
            after: None,
            set_aside: BTreeSet::new(),
            cursor: None,
            views: None,
            keeper: None,
            give_way: None,
        })
    }

    /// Keep each campaign's newest full view in `views` for the client.
    #[must_use]
    pub fn keeping_views(mut self, views: Option<SavedViews>) -> Self {
        self.keeper = views.as_ref().and_then(SavedViews::keep);
        self.views = views;
        self
    }

    /// Leave the computer to each turn that is played: start nothing beside one however many follow each other, and
    /// call `drop_everything` when one begins while a period is being read or written. It should end or replace the
    /// process, which is what gives all of the memory back at once. The database takes back an unfinished journal.
    #[must_use]
    pub const fn giving_way(mut self, drop_everything: fn()) -> Self {
        self.give_way = Some(drop_everything);
        self
    }

    /// Save the full view of the period. The client that waits for it reads the save itself where that fails, so
    /// a failure ends its wait.
    fn save_view(&mut self, views: &SavedViews, campaign: CampaignId, period: u64) {
        let saved = self
            .observer
            .save_view(views, campaign, period, &mut self.cursor);
        if let Err(cause) = saved {
            self.keeper = None;
            eprintln!(
                "full view of {} period {period}: {cause}",
                campaign.as_uuid()
            );
        } else if self.keeper.is_none() {
            self.keeper = views.keep();
        }
    }

    /// Save the full view that a client waits for, where the campaign's newest period has none: a game opened
    /// again, by a newer version or without its saved view, or one with several periods still to publish.
    /// Returns whether it had one to save.
    /// # Errors
    /// Refuses a restricted reader and a failed discovery.
    pub fn save_wanted_view(&mut self) -> Result<bool, ObserverEconomyError> {
        if self.wanted_view()?.is_none() {
            return Ok(false);
        }
        let _turn = self.take_turn();
        self.save_wanted_in_turn()
    }

    /// The same for a caller whose turn it is. A turn may have closed while it waited, so it looks again.
    fn save_wanted_in_turn(&mut self) -> Result<bool, ObserverEconomyError> {
        let Some((views, campaign, period)) = self.wanted_view()? else {
            return Ok(false);
        };
        self.save_view(&views, campaign, period);
        Ok(true)
    }

    /// Save the full view of the newest period of each campaign that a running game plays, where the game doesn't
    /// make it itself. The game stores the records of that period, so none of them brings the period here.
    fn save_views_of_play(&mut self) -> Result<(), JournalError> {
        let Some(views) = self.views.clone() else {
            return Ok(());
        };
        let scope = self.scope.map(|c| *c.as_uuid());
        let campaigns = self
            .listener
            .query(NEWEST, &[&scope])
            .map_err(|_| JournalError::Database)?;
        for row in campaigns {
            let campaign =
                CampaignId::from_uuid(row.try_get(0).map_err(|_| JournalError::Projection)?);
            if !self.stored_by_its_game(campaign)?
                || self
                    .observer
                    .newest_unsaved(&views, campaign)
                    .map_err(JournalError::Observer)?
                    .is_none()
            {
                continue;
            }
            let _turn = self.take_turn();
            // A turn may have closed during the wait, so the newest period is looked up again.
            let newest = self
                .observer
                .newest_unsaved(&views, campaign)
                .map_err(JournalError::Observer)?;
            if let Some(period) = newest {
                self.save_view(&views, campaign, period);
            }
        }
        Ok(())
    }

    /// The full view that a client waits for and nobody has saved.
    fn wanted_view(&self) -> Result<Option<(SavedViews, CampaignId, u64)>, ObserverEconomyError> {
        // Without a keeper of its own nobody waits for this process.
        let Some(views) = self.keeper.as_ref().and(self.views.as_ref()) else {
            return Ok(None);
        };
        let Some(campaign) = views.wanted() else {
            return Ok(None);
        };
        let period = self.observer.newest_unsaved(views, campaign)?;
        Ok(period.map(|period| (views.clone(), campaign, period)))
    }

    /// Publish at most eight uncovered periods. Zero ends this pass; the next call
    /// looks from the beginning so earlier missing coverage can be recovered.
    /// # Errors
    /// A refused campaign is skipped for the rest of this pass, and for the rest of this
    /// connection when another version of the game founded it. Discovery failures
    /// require a fresh connection, which starts a new pass from durable markers.
    pub fn publish_batch(&mut self) -> Result<usize, JournalQueueError> {
        use JournalQueueError::Discovery;
        observer_reader::confine_authority(&mut self.listener, ObserverVisibility::FullObserver)
            .map_err(|e| Discovery(JournalError::Observer(e)))?;
        if self.after.is_none() {
            self.save_views_of_play().map_err(Discovery)?;
        }
        let scope = self.scope.map(|c| *c.as_uuid());
        let (campaign, period) = self.after.unzip();
        let rows = self
            .listener
            .query(PENDING, &[&scope, &campaign, &period, &BATCH_SIZE])
            .map_err(|_| Discovery(JournalError::Database))?;
        if rows.is_empty() {
            self.after = None;
            self.let_go();
            return Ok(0);
        }
        for row in &rows {
            let id: Uuid = row
                .try_get(0)
                .map_err(|_| Discovery(JournalError::Projection))?;
            if self.set_aside.contains(&id) {
                self.after = Some((id, i64::MAX));
                continue;
            }
            let stored: i64 = row
                .try_get(1)
                .map_err(|_| Discovery(JournalError::Projection))?;
            let period = u64::try_from(stored).map_err(|_| Discovery(JournalError::Range))?;
            let campaign = CampaignId::from_uuid(id);
            // The game that plays this campaign stores its records as each turn closes. What is left here is the view.
            if self.stored_by_its_game(campaign).map_err(Discovery)? {
                self.after = Some((id, i64::MAX));
                continue;
            }
            let _turn = self.take_turn();
            self.save_wanted_in_turn()
                .map_err(|e| Discovery(JournalError::Observer(e)))?;
            // Going on from the books of another period is quicker than starting over, but holds both at once (ADR465).
            if self
                .cursor
                .as_ref()
                .is_some_and(|read| read.completed_tick() != period)
            {
                self.cursor = None;
            }
            let newest: bool = row
                .try_get(2)
                .map_err(|_| Discovery(JournalError::Projection))?;
            // The journal below reads the period from the same cursor.
            if let Some(views) = self.views.clone().filter(|_| newest) {
                if self
                    .observer
                    .newest_unsaved(&views, campaign)
                    .is_ok_and(|unsaved| unsaved == Some(period))
                {
                    self.save_view(&views, campaign, period);
                }
            }
            if let Err(cause) =
                self.writer
                    .publish_as_read(self.observer, campaign, period, &mut self.cursor)
            {
                self.after = Some((id, i64::MAX));
                if founded_by_another_version(&cause) {
                    self.set_aside.insert(id);
                }
                return Err(JournalQueueError::Publication {
                    campaign,
                    period,
                    cause,
                });
            }
            self.after = Some((id, stored));
        }
        Ok(rows.len())
    }

    /// Whether a running game stores this campaign's records itself (ADR465 R7).
    fn stored_by_its_game(&mut self, campaign: CampaignId) -> Result<bool, JournalError> {
        OwnRecords::claimed(&mut self.listener, campaign).map_err(|_| JournalError::Database)
    }

    /// The right to rebuild the next period. What the last one left in memory is given back before a wait, so
    /// what runs meanwhile finds the memory free.
    fn take_turn(&mut self) -> Option<RebuildTurn> {
        let observer = self.observer;
        RebuildTurn::at_rest(&observer.config, self.give_way, || self.let_go())
    }

    /// Give back the founding and the history of the last published period: several gigabytes that nothing
    /// reads until the next turn commits. The next period reads them again from its stored checkpoint.
    fn let_go(&mut self) {
        self.cursor = None;
        self.observer.let_go_of_foundation();
    }

    /// Receive an untrusted wakeup hint. The next discovery query verifies the durable marker.
    /// # Errors
    /// A disconnected listener must register again and perform a fresh pass.
    pub fn wait(&mut self, duration: Duration) -> Result<bool, JournalError> {
        wait_for_hint(&mut self.listener, ARCHIVE_WAKEUP_CHANNEL, duration)
    }
}

pub(super) fn wait_for_hint(
    client: &mut Client,
    channel: &str,
    duration: Duration,
) -> Result<bool, JournalError> {
    let notified = {
        let mut hints = client.notifications();
        let first = hints
            .timeout_iter(duration)
            .next()
            .map_err(|_| JournalError::Database)?;
        let mut notified = first.is_some_and(|n| n.channel() == channel && n.payload().is_empty());
        let mut buffered = hints.iter();
        for _ in 0..64 {
            let Some(hint) = buffered.next().map_err(|_| JournalError::Database)? else {
                break;
            };
            notified |= hint.channel() == channel && hint.payload().is_empty();
        }
        notified
    };
    if client.is_closed() {
        return Err(JournalError::Database);
    }
    Ok(notified)
}

#[cfg(test)]
mod tests {
    use super::founded_by_another_version;
    use crate::money_journal::JournalError;
    use crate::observer_reader::ObserverEconomyError;

    #[test]
    fn only_another_version_s_founding_is_set_aside() {
        assert!(founded_by_another_version(&JournalError::Observer(
            ObserverEconomyError::ScenarioMismatch
        )));
        for passing in [
            JournalError::Database,
            JournalError::Observer(ObserverEconomyError::Database),
            JournalError::Observer(ObserverEconomyError::TickAbsent),
        ] {
            assert!(!founded_by_another_version(&passing), "{passing:?}");
        }
    }
}
