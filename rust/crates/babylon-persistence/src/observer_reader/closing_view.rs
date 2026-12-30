//! The running game makes the full view of each period it closes (ADR399). The turn works the view out from the world
//! it holds in memory, beside its own preparation, and writes the file while the period is stored. Readers find the
//! view once the period is committed. What reads the save itself (the publisher, and a client without a saved view)
//! proves the same view from the stored bytes.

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
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_tick::material_replay::{MaterialReplaySession, PreparedMaterialTick};
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};
use std::result::Result as StdResult;
use std::sync::mpsc::{self, Receiver, Sender};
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

/// A period that is closing, with both of its worlds.
pub(crate) struct ClosingPeriod<'a> {
    pub(crate) campaign: CampaignId,
    /// Still at the period's opening.
    pub(crate) session: &'a MaterialReplaySession<HypergraphStore>,
    pub(crate) closing: &'a PreparedMaterialTick<HypergraphStore>,
    pub(crate) receipts: &'a MaterialTickReceipts,
    /// The period's own orders and what moved on them.
    pub(crate) completed: &'a CompletedPeriod,
    /// The orders after the period. Whoever asks may wait for them.
    pub(crate) orders: &'a (dyn Fn() -> Option<&'a OrderHistory> + Sync),
}

/// The view of a closing period, but for the digest of the envelope that the period is stored under.
pub(crate) struct ClosedView {
    snapshot: ObserverEconomySnapshot,
    readings: FrameReadings,
}

impl ClosedView {
    /// # Errors
    /// Refuses what a reader of the stored period would.
    pub(crate) fn of(founding: &ViewFounding, period: &ClosingPeriod<'_>) -> Result<Self> {
        let identity = period.closing.identity();
        let tick = identity.resolve_tick();
        // The projection takes longest. The staffing and the readings ask nothing of it.
        let (production, staffing, readings) = thread::scope(|scope| {
            let staffing = scope.spawn(|| {
                let _timing = Timing::start(Stage::Staffing, tick);
                staffing_accounts(period)
            });
            let readings = scope.spawn(|| {
                let _timing = Timing::start(Stage::SavedViewReadings, tick);
                readings(founding, period)
            });
            let production = {
                let _timing = Timing::start(Stage::CurrentProjection, tick);
                production(founding, period)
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
                campaign_id: period.campaign.as_uuid().to_string(),
                resolve_tick: tick,
                foundation_digest: michigan_economy::digest_hex(&identity.foundation_digest()),
                nominal_world_hash: Some(michigan_economy::digest_hex(
                    &identity.result_world_hash(),
                )),
                tick_content_hash: Some(michigan_economy::digest_hex(
                    identity.tick_content_hash().as_bytes(),
                )),
                envelope_digest: None,
                visibility: ObserverVisibility::FullObserver,
                counties: founding.counties.clone(),
                production: Some(production),
            },
            readings,
        })
    }

    /// Write the view of the period that is stored under `envelope`, where nobody reads it yet.
    fn stage(
        mut self,
        views: &SavedViews,
        campaign: CampaignId,
        envelope: [u8; 32],
    ) -> Result<Staged> {
        let period = self.snapshot.resolve_tick;
        self.snapshot.envelope_digest = Some(michigan_economy::digest_hex(&envelope));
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
fn production(founding: &ViewFounding, period: &ClosingPeriod<'_>) -> Result<ProductionSnapshot> {
    production_projection::project_closing(
        EconomicProjectionView {
            continued: period.session.continued(),
            ..founding.capture.view()
        },
        period.session.catalog(),
        period.closing.material().register(),
        period.session.material(),
        (period.receipts, period.closing.identity().receipt_digest()),
        period.completed,
        &|| (period.orders)().ok_or(ProductionProjectionError::History),
    )
    .map_err(|_| INVALID)
}

/// What the pages of the view ask of the period beyond it.
fn readings(founding: &ViewFounding, period: &ClosingPeriod<'_>) -> Result<FrameReadings> {
    let graph = period.closing.graph_report();
    saved_readings::readings(
        period.campaign,
        ReadingsFounding {
            company: CompanyFounding {
                capture: &founding.capture,
                holds_portfolios: period.session.catalog().company_portfolios.is_some(),
                scope: graph.result_stable_graph().scenario_scope(),
            },
            accounts: &founding.accounts,
            companies: founding.companies.as_deref(),
        },
        ClosedFrame {
            identity: period.closing.identity(),
            opening: period.session.material(),
            register: period.closing.material().register(),
            receipts: period.receipts,
            orders: &CompanyOrders::read(
                GraphNodeView::from(graph.result_stable_graph()).node_f64,
            )?,
        },
    )
}

/// The staffing of the period, from the graphs on both sides of it and what its staffing rule said.
fn staffing_accounts(period: &ClosingPeriod<'_>) -> Result<Vec<ProductionStaffingAccount>> {
    let graph = period.closing.graph_report();
    let opening = period
        .session
        .graph_session()
        .stable_graph_state()
        .map_err(|_| INVALID)?;
    let events: Vec<StoredEvent> = graph
        .successful_event_batch()
        .events()
        .iter()
        .filter(|event| staffing::is_staffing(event.event_type(), event.emitting_rule()))
        .map(StoredEvent::of)
        .collect();
    staffing::project_staffing_accounts(
        period.session.labor(),
        graph.result_stable_graph().into(),
        period.closing.material().register(),
        Some((&opening).into()),
        &events,
        Some(period.receipts),
    )
    .map_err(|_| INVALID)
}

/// The game's own part in the saved views of its campaign.
pub(crate) struct GameViews {
    /// `None` where this game makes no views.
    founding: Option<ViewFounding>,
    views: Option<SavedViews>,
    /// Writes the last closed period's view, and puts it in place once the period is committed.
    writer: Option<JoinHandle<()>>,
}

/// The view of a period that is being stored. Dropped before the period is committed, it leaves nothing behind.
pub(crate) struct PendingView {
    committed: Sender<()>,
    writer: JoinHandle<()>,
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
            }),
            views: None,
            writer: None,
        }
    }

    /// Make the view of every period played from here on, and keep it in `views`.
    pub(crate) fn play(&mut self, views: Option<SavedViews>) {
        self.views = views;
    }

    /// Say that the view of the period that is closing is being made. `None` where this game makes none, or where
    /// another game makes this campaign's.
    pub(crate) fn closing(&mut self, campaign: CampaignId) -> Option<(&ViewFounding, Making)> {
        let Some(views) = &self.views else {
            // A game that starts without them never makes one.
            self.founding = None;
            return None;
        };
        let founding = self.founding.as_ref()?;
        // One period's view is written at a time.
        finish(self.writer.take());
        Some((founding, views.make(campaign)?))
    }

    /// Write the view beside the storing of its period.
    pub(crate) fn storing(
        &self,
        campaign: CampaignId,
        view: ClosedView,
        making: Making,
        envelope: [u8; 32],
    ) -> Option<PendingView> {
        let views = self.views.clone()?;
        let (committed, commit) = mpsc::channel();
        let writer = thread::spawn(move || {
            // The claim ends with the thread, so a view that isn't written goes to whoever reads the save.
            let _making = making;
            let period = view.snapshot.resolve_tick;
            if let Err(cause) = write(&views, campaign, view, envelope, &commit) {
                eprintln!("the view of period {period} is left to others: {cause}");
            }
        });
        Some(PendingView { committed, writer })
    }

    /// The period of the pending view is committed, so readers may find the view.
    pub(crate) fn committed(&mut self, pending: Option<PendingView>) {
        let Some(PendingView { committed, writer }) = pending else {
            return;
        };
        // A writer that has already given up needs no word.
        let _ = committed.send(());
        self.writer = Some(writer);
    }
}

impl Drop for GameViews {
    fn drop(&mut self) {
        // The view of the last closed period stands before the game ends.
        finish(self.writer.take());
    }
}

fn finish(writer: Option<JoinHandle<()>>) {
    if let Some(writer) = writer {
        // A thread that panicked leaves its view to others, as a refused one does.
        let _ = writer.join();
    }
}

fn write(
    views: &SavedViews,
    campaign: CampaignId,
    view: ClosedView,
    envelope: [u8; 32],
    commit: &Receiver<()>,
) -> Result<()> {
    let staged = view.stage(views, campaign, envelope)?;
    if commit.recv().is_err() {
        // The period was never committed, so nobody may find its view.
        return Ok(());
    }
    views
        .stand(&staged)
        .map_err(|_| ObserverEconomyError::SavedView)
}
