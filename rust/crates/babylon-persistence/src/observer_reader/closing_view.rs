//! The running game makes the full view of each period it closes (ADR399). Once the period is committed, a thread of its
//! own works the view out from the worlds that the game holds in memory, and writes the file, while the player reads
//! and plans. The game says that it makes the view before the period is committed, so a reader that finds the period
//! waits for the view. The next period starts once the view stands. What reads the save itself (the publisher, and a
//! client without a saved view) proves the same view from the stored bytes.

use super::company_decision::CompanyFounding;
use super::counties;
use super::saved_readings::{self, FrameReadings, ReadingsFounding};
use super::saved_view::{Making, Reading, Staged};
use super::{
    CompanyOrders, ObserverCountyEconomy, ObserverEconomyError, ObserverEconomySnapshot,
    ObserverVisibility, SavedViews,
};
use crate::company_statements::CompanyOpening;
use crate::economic_catalog::{
    CapturedEconomicCatalog, EconomicProjectionView, EconomicSourceView,
};
use crate::economic_flows::FoundingAccounts;
use crate::graph_keyframe::GraphNodeView;
use crate::identity::CampaignId;
use crate::michigan_economy;
use crate::observer_material::ClosedFrame;
use crate::production_observation::{ProductionSnapshot, ProductionStaffingAccount};
use crate::production_projection::diagnostics::{Stage, Timing};
use crate::production_projection::history::OrderHistory;
use crate::production_projection::{
    self, context, staffing, CompletedPeriod, ProductionProjectionError,
};
use crate::stored_tick::StoredEvent;
use babylon_graph::stable_state::StableGraphState;
use babylon_tick::material_replay::CommittedPeriod;
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};
use babylon_tick::shared::Shared;
use std::result::Result as StdResult;
use std::thread::{self, JoinHandle};

type Result<T> = StdResult<T, ObserverEconomyError>;
const INVALID: ObserverEconomyError = ObserverEconomyError::InvalidProjection;

/// What the full view reads of its campaign's founding, and no more of it.
pub(crate) struct ViewFounding {
    capture: Box<CapturedEconomicCatalog>,
    accounts: FoundingAccounts,
    /// `None` where the campaign was founded without companies.
    companies: Option<Vec<CompanyOpening>>,
    counties: Vec<ObserverCountyEconomy>,
}

impl ViewFounding {
    /// `None` for a campaign that isn't national, whose counties change with its periods: its views are read from
    /// the save.
    pub(crate) fn of(
        mut capture: Box<CapturedEconomicCatalog>,
        opening: &MaterialWorldRegister,
    ) -> Result<Option<Self>> {
        let EconomicSourceView::National { counties, .. } = capture.view().sources else {
            return Ok(None);
        };
        let counties = counties::observed(counties)?;
        let companies = saved_readings::companies_at_opening(&capture, opening.state())?;
        let accounts = FoundingAccounts::of_parts(&capture, opening)
            .map_err(ObserverEconomyError::EconomicFlow)?;
        capture.keep_for_readers();
        Ok(Some(Self {
            capture,
            accounts,
            companies,
            counties,
        }))
    }
}

/// What the view of a period is made from beside its committed worlds. The turn worked all of it out to store the
/// period.
pub(crate) struct SeenPeriod {
    /// The graph as the period opened.
    pub(crate) opening_graph: StableGraphState,
    pub(crate) receipts: Shared<MaterialTickReceipts>,
    /// The period's own orders and what moved on them.
    pub(crate) completed: CompletedPeriod,
    /// The orders after the period.
    pub(crate) orders: Shared<OrderHistory>,
}

/// A committed period, with both of its worlds.
pub(crate) struct ClosedPeriod {
    pub(crate) campaign: CampaignId,
    pub(crate) period: CommittedPeriod,
    pub(crate) seen: SeenPeriod,
    /// The digest of the envelope that the period is stored under.
    pub(crate) envelope: [u8; 32],
}

/// The view of a committed period.
pub(crate) struct ClosedView {
    snapshot: ObserverEconomySnapshot,
    readings: FrameReadings,
}

impl ClosedView {
    /// # Errors
    /// Refuses what a reader of the stored period would.
    pub(crate) fn of(founding: &ViewFounding, closed: &ClosedPeriod) -> Result<Self> {
        let identity = &closed.period.identity;
        let tick = identity.resolve_tick();
        // The projection takes longest. The staffing and the readings ask nothing of it.
        let (production, staffing, readings) = thread::scope(|scope| {
            let staffing = scope.spawn(|| {
                let _timing = Timing::start(Stage::Staffing, tick);
                staffing_accounts(closed)
            });
            let readings = scope.spawn(|| {
                let _timing = Timing::start(Stage::SavedViewReadings, tick);
                readings(founding, closed)
            });
            let production = {
                let _timing = Timing::start(Stage::CurrentProjection, tick);
                production(founding, closed)
            };
            (
                production,
                staffing.join().unwrap_or(Err(INVALID)),
                readings.join().unwrap_or(Err(INVALID)),
            )
        });
        let (mut production, readings) = (production?, readings?);
        production.staffing_accounts = staffing?;
        context::attach_observed_context(
            founding.capture.view(),
            ObserverVisibility::FullObserver,
            &mut production,
        )
        .map_err(|_| INVALID)?;
        Ok(Self {
            snapshot: ObserverEconomySnapshot {
                campaign_id: closed.campaign.as_uuid().to_string(),
                resolve_tick: tick,
                foundation_digest: michigan_economy::digest_hex(&identity.foundation_digest()),
                nominal_world_hash: Some(michigan_economy::digest_hex(
                    &identity.result_world_hash(),
                )),
                tick_content_hash: Some(michigan_economy::digest_hex(
                    identity.tick_content_hash().as_bytes(),
                )),
                envelope_digest: Some(michigan_economy::digest_hex(&closed.envelope)),
                visibility: ObserverVisibility::FullObserver,
                counties: founding.counties.clone(),
                production: Some(production),
            },
            readings,
        })
    }

    /// Write the view where nobody reads it yet.
    fn stage(mut self, views: &SavedViews, campaign: CampaignId) -> Result<Staged> {
        let period = self.snapshot.resolve_tick;
        let digest = Timing::start(Stage::SavedViewDigest, period);
        let evidence = self
            .snapshot
            .production_evidence_digest()
            .map_err(|_| INVALID)?;
        drop(digest);
        let _file = Timing::start(Stage::SavedViewFile, period);
        views
            .stage(
                campaign,
                Reading {
                    snapshot: self.snapshot,
                    evidence,
                    readings: Some(self.readings),
                },
            )
            .map_err(|_| ObserverEconomyError::SavedView)
    }
}

/// The production of the period, but for its staffing and what was observed of the country.
fn production(founding: &ViewFounding, closed: &ClosedPeriod) -> Result<ProductionSnapshot> {
    let ClosedPeriod { period, seen, .. } = closed;
    production_projection::project_closing(
        EconomicProjectionView {
            continued: period.continued,
            ..founding.capture.view()
        },
        &period.catalog,
        &period.closing,
        &period.opening,
        (&seen.receipts, period.identity.receipt_digest()),
        &seen.completed,
        &|| Ok::<_, ProductionProjectionError>(&*seen.orders),
    )
    .map_err(|_| INVALID)
}

/// What the pages of the view ask of the period beyond it.
fn readings(founding: &ViewFounding, closed: &ClosedPeriod) -> Result<FrameReadings> {
    let period = &closed.period;
    let graph = period.report.result_stable_graph();
    saved_readings::readings(
        closed.campaign,
        ReadingsFounding {
            company: CompanyFounding {
                capture: &founding.capture,
                holds_portfolios: period.catalog.company_portfolios.is_some(),
                scope: graph.scenario_scope(),
            },
            accounts: &founding.accounts,
            companies: founding.companies.as_deref(),
        },
        ClosedFrame {
            identity: &period.identity,
            opening: &period.opening,
            register: &period.closing,
            receipts: &closed.seen.receipts,
            orders: &CompanyOrders::read(GraphNodeView::from(graph).node_f64)?,
        },
    )
}

/// The staffing of the period, from the graphs on both sides of it and what its staffing rule said.
fn staffing_accounts(closed: &ClosedPeriod) -> Result<Vec<ProductionStaffingAccount>> {
    let ClosedPeriod { period, seen, .. } = closed;
    let events: Vec<StoredEvent> = period
        .report
        .successful_event_batch()
        .events()
        .iter()
        .filter(|event| staffing::is_staffing(event.event_type(), event.emitting_rule()))
        .map(StoredEvent::of)
        .collect();
    staffing::project_staffing_accounts(
        &period.labor,
        period.report.result_stable_graph().into(),
        &period.closing,
        Some((&seen.opening_graph).into()),
        &events,
        Some(&seen.receipts),
    )
    .map_err(|_| INVALID)
}

/// The game's own part in the saved views of its campaign.
pub(crate) struct GameViews {
    /// `None` where this game makes no views.
    founding: Option<Shared<ViewFounding>>,
    views: Option<SavedViews>,
    /// Makes the last committed period's view.
    maker: Option<JoinHandle<()>>,
}

impl GameViews {
    /// Keep what the views need of a founding that is about to be played from.
    pub(crate) fn of(
        capture: Option<Box<CapturedEconomicCatalog>>,
        opening: &MaterialWorldRegister,
    ) -> Self {
        Self {
            founding: capture.and_then(|capture| {
                ViewFounding::of(capture, opening)
                    .inspect_err(|cause| eprintln!("the game leaves its views to others: {cause}"))
                    .ok()
                    .flatten()
                    .map(Shared::of)
            }),
            views: None,
            maker: None,
        }
    }

    /// Make the view of every period played from here on, and keep it in `views`.
    pub(crate) fn play(&mut self, views: Option<SavedViews>) {
        self.views = views;
    }

    /// Wait for the view of the last committed period. It holds both of that period's worlds while it's made, so the
    /// next period starts after it.
    pub(crate) fn finish_last(&mut self) {
        finish(self.maker.take());
    }

    /// Say that the view of the period that is closing will be made. `None` where this game makes none, or where
    /// another game makes this campaign's.
    pub(crate) fn closing(&mut self, campaign: CampaignId) -> Option<Making> {
        let Some(views) = &self.views else {
            // A game that starts without them never makes one.
            self.founding = None;
            return None;
        };
        self.founding.as_ref()?;
        // One period's view is made at a time.
        finish(self.maker.take());
        views.make(campaign)
    }

    /// Make the view of a period that is committed, beside play, and say `then` once it stands or is given up.
    pub(crate) fn committed(
        &mut self,
        closed: ClosedPeriod,
        making: Making,
        then: impl FnOnce() + Send + 'static,
    ) {
        let (Some(founding), Some(views)) = (self.founding.clone(), self.views.clone()) else {
            then();
            return;
        };
        self.maker = Some(thread::spawn(move || {
            // The claim ends with the thread, so a view that isn't made goes to whoever reads the save.
            let _making = making;
            let period = closed.period.identity.resolve_tick();
            if let Err(cause) = make(&founding, &views, closed) {
                eprintln!("the view of period {period} is left to others: {cause}");
            }
            then();
        }));
    }
}

impl Drop for GameViews {
    fn drop(&mut self) {
        // The view of the last closed period stands before the game ends.
        finish(self.maker.take());
    }
}

fn finish(maker: Option<JoinHandle<()>>) {
    if let Some(maker) = maker {
        // A thread that panicked leaves its view to others, as a refused one does.
        let _ = maker.join();
    }
}

fn make(founding: &ViewFounding, views: &SavedViews, closed: ClosedPeriod) -> Result<()> {
    let campaign = closed.campaign;
    let view = ClosedView::of(founding, &closed)?;
    // The file is written from the view alone, so the world before the period can go.
    drop(closed);
    let staged = view.stage(views, campaign)?;
    views
        .stand(&staged)
        .map_err(|_| ObserverEconomyError::SavedView)
}
