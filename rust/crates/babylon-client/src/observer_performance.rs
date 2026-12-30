//! Bounded measurements of real native frame intervals. This observes client
//! scheduling and viewport state only; it never reads simulation state.

use crate::navigation::Workspace;
use babylon_persistence::identity::CampaignId;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::navigation::{Navigation, Place};
use crate::observer::{ObserverSession, Perspective, SessionPhase};
use crate::observer_map3d::money_map::MoneyView;
use crate::observer_ui::{ObserverUiState, ObserverViewport};
use crate::organizer::OrganizerInspector;
use crate::production::ProductionNavigation;

const SAMPLE_COUNT: usize = 300;
const SETTLE_SECONDS: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RenderMode {
    Map3d,
    MoneyMap,
    MoneySankey,
    LaborMap,
    LaborSankey,
    FreightMap,
    FreightNetwork,
    CountyAccounts,
    CompanyParent,
    CompanyConsolidated,
    CompanyInvestment,
    Production3d,
    Production2d,
    Classes3d,
    Circulation3d,
    Market,
    OrganizerDecision,
    OrganizerEvidence,
    OrganizerRelationships,
    OrganizerDirection,
    OrganizerReceipts,
    OrganizerNotes,
    OrganizerReview,
    OrganizerPractices,
    OrganizerHearing,
    OrganizerMeeting,
    OrganizerEvents,
    OrganizerCountyLedger,
    OrganizerCountyRoster,
    OrganizerCountySession,
    OrganizerFoodRun,
    OrganizerClosingReport,
    OrganizerStrikeFund,
    OrganizerStrikeOver,
    OrganizerCountyVote,
    OrganizerStrikeSites,
    OrganizerOrganizeSites,
    OrganizerTenants,
    OrganizerOffTheBooks,
    OrganizerDetention,
    OrganizerDoctrine,
    OrganizerCampaign,
    OrganizerGovernment,
    OrganizerElection,
    OrganizerContact,
    OrganizerAbroad,
    OrganizerEmpire,
    OrganizerPrisons,
    OrganizerPrisonRoll,
    OrganizerLand,
    OrganizerContradictions,
    OrganizerNations,
}

impl RenderMode {
    fn label(self) -> &'static str {
        match self {
            Self::Map3d => "map3d",
            Self::MoneyMap => "money-map",
            Self::MoneySankey => "money-sankey",
            Self::LaborMap => "labor-map",
            Self::LaborSankey => "labor-sankey",
            Self::FreightMap => "freight-map",
            Self::FreightNetwork => "freight-network",
            Self::CountyAccounts => "county-accounts",
            Self::CompanyParent => "company-parent",
            Self::CompanyConsolidated => "company-consolidated",
            Self::CompanyInvestment => "company-investment",
            Self::Production3d => "production3d",
            Self::Production2d => "production2d",
            Self::Classes3d => "classes3d",
            Self::Circulation3d => "circulation3d",
            Self::Market => "market",
            Self::OrganizerDecision => "organizer-decision",
            Self::OrganizerEvidence => "organizer-evidence",
            Self::OrganizerRelationships => "organizer-relationships",
            Self::OrganizerDirection => "organizer-direction",
            Self::OrganizerReceipts => "organizer-receipts",
            Self::OrganizerReview => "organizer-review",
            Self::OrganizerPractices => "organizer-practices",
            Self::OrganizerHearing => "organizer-hearing",
            Self::OrganizerMeeting => "organizer-meeting",
            Self::OrganizerEvents => "organizer-events",
            Self::OrganizerNotes => "organizer-notes",
            Self::OrganizerCountyLedger => "organizer-county-ledger",
            Self::OrganizerCountyRoster => "organizer-county-roster",
            Self::OrganizerCountySession => "organizer-county-session",
            Self::OrganizerClosingReport => "organizer-closing-report",
            Self::OrganizerStrikeFund => "organizer-strike-fund",
            Self::OrganizerStrikeOver => "organizer-strike-over",
            Self::OrganizerCountyVote => "organizer-county-vote",
            Self::OrganizerAbroad => "organizer-abroad",
            Self::OrganizerEmpire => "organizer-empire",
            Self::OrganizerPrisons => "organizer-prisons",
            Self::OrganizerPrisonRoll => "organizer-prison-roll",
            Self::OrganizerLand => "organizer-land",
            Self::OrganizerContradictions => "organizer-contradictions",
            Self::OrganizerNations => "organizer-nations",
            Self::OrganizerStrikeSites => "organizer-strike-sites",
            Self::OrganizerOrganizeSites => "organizer-organize-sites",
            Self::OrganizerTenants => "organizer-tenants",
            Self::OrganizerOffTheBooks => "organizer-off-the-books",
            Self::OrganizerDetention => "organizer-detention",
            Self::OrganizerDoctrine => "organizer-doctrine",
            Self::OrganizerCampaign => "organizer-campaign",
            Self::OrganizerGovernment => "organizer-government",
            Self::OrganizerElection => "organizer-election",
            Self::OrganizerContact => "organizer-contact",
            Self::OrganizerFoodRun => "organizer-food-run",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
// Independent presentation controls define the scope of comparable samples.
struct SamplingScope {
    mode: RenderMode,
    campaign: CampaignId,
    viewed_period: u64,
    perspective: Perspective,
    window_pixels: UVec2,
    viewport_origin: UVec2,
    viewport_pixels: UVec2,
    ui_scale_bits: u32,
    /// The workspace and its rail: the log's `history`, `archive` and `details` words.
    place: Place,
    reduced_motion: bool,
    playing: bool,
}

#[derive(Debug)]
struct FrameReport {
    median_ms: f64,
    p95_ms: f64,
    fps: f64,
    elapsed_seconds: f64,
    phases: [u32; 7],
}

#[derive(Resource)]
struct FrameSampler {
    scope: Option<SamplingScope>,
    settle_remaining: f64,
    intervals: [f64; SAMPLE_COUNT],
    count: usize,
    phases: [u32; 7],
}

impl Default for FrameSampler {
    fn default() -> Self {
        Self {
            scope: None,
            settle_remaining: SETTLE_SECONDS,
            intervals: [0.0; SAMPLE_COUNT],
            count: 0,
            phases: [0; 7],
        }
    }
}

fn phase_index(phase: SessionPhase) -> usize {
    match phase {
        SessionPhase::Connecting => 0,
        SessionPhase::Loading => 1,
        SessionPhase::Ready => 2,
        SessionPhase::Advancing => 3,
        SessionPhase::Complete => 4,
        SessionPhase::Failed => 5,
        SessionPhase::Closed => 6,
    }
}

impl FrameSampler {
    fn observe(
        &mut self,
        scope: Option<SamplingScope>,
        seconds: f64,
        phase: SessionPhase,
    ) -> Option<FrameReport> {
        if self.scope != scope {
            self.scope = scope;
            self.settle_remaining = SETTLE_SECONDS;
            self.count = 0;
            self.phases = [0; 7];
            return None;
        }
        if scope.is_none() || !seconds.is_finite() || seconds <= 0.0 {
            return None;
        }
        if self.settle_remaining > 0.0 {
            self.settle_remaining = (self.settle_remaining - seconds).max(0.0);
            return None;
        }
        self.intervals[self.count] = seconds;
        self.count += 1;
        self.phases[phase_index(phase)] += 1;
        if self.count != SAMPLE_COUNT {
            return None;
        }

        // Fixed storage and an allocation-free sort, only once per window.
        let elapsed_seconds = self.intervals.iter().sum::<f64>();
        self.intervals.sort_unstable_by(f64::total_cmp);
        let report = FrameReport {
            median_ms: (self.intervals[SAMPLE_COUNT / 2 - 1] + self.intervals[SAMPLE_COUNT / 2])
                * 500.0,
            // Nearest-rank percentile: rank ceil(0.95 * 300) = 285.
            p95_ms: self.intervals[(SAMPLE_COUNT * 95).div_ceil(100) - 1] * 1000.0,
            fps: 300.0 / elapsed_seconds,
            elapsed_seconds,
            phases: self.phases,
        };
        self.count = 0;
        self.phases = [0; 7];
        Some(report)
    }
}

// Bevy injects independent timing, view and window resources into the sampler.
#[allow(
    clippy::too_many_arguments,
    reason = "`sample_frames` declares each Bevy parameter explicitly"
)]
fn sample_frames(
    time: Res<Time<Real>>,
    money: Option<Res<MoneyView>>,
    navigation: Res<ProductionNavigation>,
    session: Res<ObserverSession>,
    ui: Res<ObserverUiState>,
    position: Navigation,
    viewport: Res<ObserverViewport>,
    scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut sampler: ResMut<FrameSampler>,
) {
    let scope = windows.single().ok().and_then(|window| {
        let rect = viewport.0?;
        if !window.focused || !position.world_clear() || rect.width() <= 0.0 || rect.height() <= 0.0
        {
            return None;
        }
        Some(SamplingScope {
            mode: match (position.workspace()?, navigation.flat) {
                (Workspace::Organizer, _) => match position.inspector() {
                    // History shows over the decision board.
                    OrganizerInspector::Closed | OrganizerInspector::History => {
                        RenderMode::OrganizerDecision
                    }
                    OrganizerInspector::Evidence => RenderMode::OrganizerEvidence,
                    OrganizerInspector::Relationships => RenderMode::OrganizerRelationships,
                    OrganizerInspector::Direction => RenderMode::OrganizerDirection,
                    OrganizerInspector::Receipts => RenderMode::OrganizerReceipts,
                    OrganizerInspector::Review => RenderMode::OrganizerReview,
                    OrganizerInspector::Practices => RenderMode::OrganizerPractices,
                    OrganizerInspector::Hearing => RenderMode::OrganizerHearing,
                    OrganizerInspector::Meeting => RenderMode::OrganizerMeeting,
                    OrganizerInspector::Events => RenderMode::OrganizerEvents,
                    OrganizerInspector::Notes => RenderMode::OrganizerNotes,
                    OrganizerInspector::CountyLedger => RenderMode::OrganizerCountyLedger,
                    OrganizerInspector::CountyRoster => RenderMode::OrganizerCountyRoster,
                    OrganizerInspector::CountySession => RenderMode::OrganizerCountySession,
                    OrganizerInspector::FoodRun => RenderMode::OrganizerFoodRun,
                    OrganizerInspector::ClosingReport => RenderMode::OrganizerClosingReport,
                    OrganizerInspector::StrikeFund => RenderMode::OrganizerStrikeFund,
                    OrganizerInspector::StrikeOver => RenderMode::OrganizerStrikeOver,
                    OrganizerInspector::CountyVote => RenderMode::OrganizerCountyVote,
                    OrganizerInspector::Abroad => RenderMode::OrganizerAbroad,
                    OrganizerInspector::Empire => RenderMode::OrganizerEmpire,
                    OrganizerInspector::Prisons => RenderMode::OrganizerPrisons,
                    OrganizerInspector::PrisonRoll => RenderMode::OrganizerPrisonRoll,
                    OrganizerInspector::Land => RenderMode::OrganizerLand,
                    OrganizerInspector::Contradictions => RenderMode::OrganizerContradictions,
                    OrganizerInspector::Nations => RenderMode::OrganizerNations,
                    OrganizerInspector::StrikeSites => RenderMode::OrganizerStrikeSites,
                    OrganizerInspector::OrganizeSites => RenderMode::OrganizerOrganizeSites,
                    OrganizerInspector::Tenants => RenderMode::OrganizerTenants,
                    OrganizerInspector::OffTheBooks => RenderMode::OrganizerOffTheBooks,
                    OrganizerInspector::Detention => RenderMode::OrganizerDetention,
                    OrganizerInspector::Doctrine => RenderMode::OrganizerDoctrine,
                    OrganizerInspector::Campaign => RenderMode::OrganizerCampaign,
                    OrganizerInspector::Government => RenderMode::OrganizerGovernment,
                    OrganizerInspector::Election => RenderMode::OrganizerElection,
                    OrganizerInspector::Contact => RenderMode::OrganizerContact,
                },
                (Workspace::Map, _) => money
                    .as_deref()
                    .map_or(RenderMode::Map3d, MoneyView::render_mode),
                (Workspace::Production, false) => RenderMode::Production3d,
                (Workspace::Production, true) => RenderMode::Production2d,
                (Workspace::Classes, _) => RenderMode::Classes3d,
                (Workspace::Circulation, _) => RenderMode::Circulation3d,
                (Workspace::Market, _) => RenderMode::Market,
            },
            campaign: session.campaign,
            viewed_period: session.viewed_tick,
            perspective: position.perspective(),
            window_pixels: UVec2::new(window.physical_width(), window.physical_height()),
            viewport_origin: (rect.min * window.scale_factor()).as_uvec2(),
            viewport_pixels: (rect.size() * window.scale_factor()).as_uvec2(),
            ui_scale_bits: scale.0.to_bits(),
            place: position.place()?,
            reduced_motion: ui.reduced_motion,
            playing: session.playing,
        })
    });
    let Some(report) = sampler.observe(scope, time.delta_secs_f64(), session.phase) else {
        return;
    };
    let Some(scope) = scope else {
        return;
    };
    let perspective = match scope.perspective {
        Perspective::FullObserver => "observer",
        Perspective::PlayerKnowledge => "known",
    };
    log::info!(
        "frame_perf position={} period={} perspective={} window={}x{} viewport={}x{}+{}+{} ui_scale={:.2} history={} archive={} details={} reduced_motion={} playing={} samples={} elapsed_s={:.3} median_ms={:.3} p95_ms={:.3} fps={:.2} phase_frames=connecting:{},loading:{},ready:{},advancing:{},complete:{},failed:{},closed:{}",
        scope.mode.label(), scope.viewed_period, perspective,
        scope.window_pixels.x, scope.window_pixels.y,
        scope.viewport_pixels.x, scope.viewport_pixels.y, scope.viewport_origin.x, scope.viewport_origin.y,
        f32::from_bits(scope.ui_scale_bits), scope.place.shows_history(), scope.place.shows_dossier(), scope.place.shows_readings(), scope.reduced_motion, scope.playing,
        SAMPLE_COUNT, report.elapsed_seconds, report.median_ms, report.p95_ms, report.fps,
        report.phases[0], report.phases[1], report.phases[2], report.phases[3],
        report.phases[4], report.phases[5], report.phases[6],
    );
}

/// Logs complete, settled native frame windows through the existing file sink.
pub struct ObserverPerformancePlugin;

impl Plugin for ObserverPerformancePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FrameSampler>()
            .add_systems(Last, sample_frames);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::{support, NavigationSnapshot, PopoverKind, ProductionRail};
    use uuid::Uuid;

    fn scope(mode: RenderMode) -> SamplingScope {
        SamplingScope {
            mode,
            campaign: CampaignId::from_uuid(Uuid::nil()),
            viewed_period: 0,
            perspective: Perspective::FullObserver,
            window_pixels: UVec2::new(1366, 768),
            viewport_origin: UVec2::new(16, 96),
            viewport_pixels: UVec2::new(949, 282),
            ui_scale_bits: 1.0_f32.to_bits(),
            place: Place::Production(ProductionRail::History),
            reduced_motion: false,
            playing: false,
        }
    }

    fn settle(sampler: &mut FrameSampler, scope: SamplingScope) {
        assert!(sampler
            .observe(Some(scope), 0.5, SessionPhase::Ready)
            .is_none());
        for _ in 0..4 {
            assert!(sampler
                .observe(Some(scope), 0.5, SessionPhase::Ready)
                .is_none());
        }
        assert_eq!(sampler.count, 0);
    }

    #[test]
    fn real_intervals_produce_exact_median_nearest_rank_p95_and_phase_counts() {
        let mut sampler = FrameSampler::default();
        let scope = scope(RenderMode::Production3d);
        settle(&mut sampler, scope);
        let mut report = None;
        for index in 0..SAMPLE_COUNT {
            let (seconds, phase) = match index {
                0..150 => (0.010, SessionPhase::Ready),
                150..285 => (0.020, SessionPhase::Loading),
                _ => (0.030, SessionPhase::Advancing),
            };
            report = sampler.observe(Some(scope), seconds, phase);
            assert_eq!(report.is_some(), index == SAMPLE_COUNT - 1);
        }
        let report = report.expect("complete native frame window");
        assert!((report.median_ms - 15.0).abs() < 1e-9);
        assert!((report.p95_ms - 20.0).abs() < 1e-9);
        assert!((report.elapsed_seconds - 4.65).abs() < 1e-9);
        assert!((report.fps - 300.0 / 4.65).abs() < 1e-9);
        assert_eq!(report.phases, [0, 135, 150, 15, 0, 0, 0]);
        assert_eq!(sampler.count, 0);
        assert_eq!(sampler.phases, [0; 7]);
        assert!(sampler
            .observe(Some(scope), 0.010, SessionPhase::Ready)
            .is_none());
        assert_eq!(
            sampler.count, 1,
            "consecutive windows do not repeat settling"
        );
    }

    #[test]
    fn view_menu_resolution_and_perspective_boundaries_discard_partial_windows() {
        let mut sampler = FrameSampler::default();
        let mut current = scope(RenderMode::Map3d);
        settle(&mut sampler, current);
        sampler.observe(Some(current), 0.010, SessionPhase::Ready);
        assert_eq!(sampler.count, 1);
        current.mode = RenderMode::Production2d;
        settle(&mut sampler, current);
        sampler.observe(Some(current), 0.010, SessionPhase::Ready);
        sampler.observe(None, 1.0, SessionPhase::Ready);
        assert_eq!(sampler.count, 0);
        settle(&mut sampler, current);
        current.window_pixels = UVec2::new(1920, 1080);
        settle(&mut sampler, current);
        current.perspective = Perspective::PlayerKnowledge;
        settle(&mut sampler, current);
        sampler.observe(Some(current), 0.010, SessionPhase::Ready);
        current.place = Place::Production(ProductionRail::Readings);
        settle(&mut sampler, current);
    }

    #[test]
    fn invalid_intervals_are_not_samples_and_real_stalls_are_preserved() {
        let mut sampler = FrameSampler::default();
        let scope = scope(RenderMode::Production3d);
        settle(&mut sampler, scope);
        for seconds in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(sampler
                .observe(Some(scope), seconds, SessionPhase::Ready)
                .is_none());
        }
        assert_eq!(sampler.count, 0);
        sampler.observe(Some(scope), 3.0, SessionPhase::Advancing);
        assert_eq!(sampler.intervals[0].to_bits(), 3.0_f64.to_bits());
        assert_eq!(sampler.phases[phase_index(SessionPhase::Advancing)], 1);
    }

    /// Runs the real sampler one frame at `position` and says whether it holds a scope to measure.
    fn samples_at(position: NavigationSnapshot) -> bool {
        let mut app = support::navigation_app();
        support::put_at(&mut app, position);
        app.init_resource::<Time<Real>>()
            .init_resource::<FrameSampler>()
            .init_resource::<ObserverUiState>()
            .init_resource::<ProductionNavigation>()
            .insert_resource(UiScale(1.0))
            .insert_resource(ObserverViewport(Some(Rect::new(0.0, 0.0, 400.0, 300.0))))
            .insert_resource(ObserverSession::new(CampaignId::from_uuid(Uuid::nil())))
            .add_systems(Last, sample_frames);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.update();
        app.world().resource::<FrameSampler>().scope.is_some()
    }

    #[test]
    fn frames_are_sampled_only_in_a_live_world_with_no_popover() {
        for (position, samples) in [
            (NavigationSnapshot::warning(), false),
            (NavigationSnapshot::intro(), false),
            (NavigationSnapshot::title_home(), false),
            (NavigationSnapshot::pause_menu(), false),
            (NavigationSnapshot::game_settings(), false),
            (
                NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
                false,
            ),
            (
                NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
                false,
            ),
            (NavigationSnapshot::in_game(), true),
        ] {
            assert_eq!(samples_at(position), samples, "sampling at {position:?}");
        }
    }
}
