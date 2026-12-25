//! Elapsed wall time for acknowledged client lifecycle phases, never a forecast.
use crate::observer::{ObservationContext, ObserverSession, Perspective, SessionPhase};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::runtime_session::RuntimeAdvanceStage;
use bevy::prelude::*;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Operation {
    Opening {
        campaign: CampaignId,
        epoch: Option<u64>,
    },
    Advancing {
        campaign: CampaignId,
        request: u64,
        period: u64,
    },
    Reading(ObservationContext),
    RefreshingOrganizer(ObservationContext),
}
impl Operation {
    fn current(state: &ObserverSession) -> Option<Self> {
        if matches!(state.phase, SessionPhase::Failed | SessionPhase::Closed) {
            return None;
        }
        if state.advance_pending() || state.phase == SessionPhase::Advancing {
            let request = state.pending_advance_request()?;
            return state
                .durable_tick
                .checked_add(1)
                .map(|period| Self::Advancing {
                    campaign: state.campaign,
                    request,
                    period,
                });
        }
        if state.lifecycle_pending() || state.phase == SessionPhase::Connecting {
            return Some(Self::Opening {
                campaign: state.campaign,
                epoch: state.lifecycle_epoch(),
            });
        }
        if state.phase == SessionPhase::Loading {
            return Some(Self::Reading(state.context()));
        }
        state
            .organizer_control_pending()
            .then(|| Self::RefreshingOrganizer(state.context()))
    }
}

#[derive(Resource, Default)]
pub(crate) struct OperationProgress {
    operation: Option<Operation>,
    started: Duration,
    seconds: u64,
    stage: Option<RuntimeAdvanceStage>,
    /// The period that the full view shows. While the next one closes, that is the last one.
    full_view: Option<u64>,
    /// Whether an organizer's game is behind the full view, to go back to.
    game_behind: bool,
    hidden: bool,
}

fn full_view(state: &ObserverSession) -> Option<u64> {
    let context = state.context();
    (context.perspective == Perspective::FullObserver).then_some(context.tick)
}

impl OperationProgress {
    fn observe(&mut self, state: &ObserverSession, now: Duration) {
        self.hidden = state.quit_requested;
        self.full_view = full_view(state);
        self.game_behind = state.organizer_enabled;
        let operation = Operation::current(state);
        if operation == self.operation {
            self.seconds = now.saturating_sub(self.started).as_secs();
        } else {
            self.stage = None;
            self.operation = operation;
            self.started = now;
            self.seconds = 0;
        }
    }
    pub(crate) fn report_stage(
        &mut self,
        session: &ObserverSession,
        request: u64,
        tick: u64,
        stage: RuntimeAdvanceStage,
        now: Duration,
    ) -> Result<(), String> {
        let prior = if Operation::current(session) == self.operation {
            self.stage
        } else {
            None
        };
        session.validate_advance_stage(request, tick, stage, prior)?;
        self.observe(session, now);
        self.stage = Some(stage);
        Ok(())
    }

    pub(crate) fn caption(&self) -> Option<String> {
        if self.hidden {
            return None;
        }
        let phase = match self.operation.as_ref()? {
            Operation::Opening { .. } => "Opening your game".into(),
            Operation::Advancing { period, .. } => {
                use babylon_persistence::runtime_session::RuntimeAdvanceStage as Stage;
                match self.stage {
                    None => format!("Period {period} begins"),
                    Some(stage) => {
                        let label = match stage {
                            Stage::PreparingCommitments => "Everyone sets their plans",
                            Stage::ResolvingEconomy => "The economy moves",
                            Stage::PreparingStorage => "Writing the period down",
                            Stage::SavingPeriod => "Saving the period",
                        };
                        format!("Period {period} · {label}")
                    }
                }
            }
            Operation::Reading(context) if context.tick == 0 => "Opening the first period".into(),
            Operation::Reading(context) => format!("Opening period {}", context.tick),
            Operation::RefreshingOrganizer(_) => "Reading where we stand".into(),
        };
        let elapsed = format!("{phase} · {}s elapsed", self.seconds);
        Some(match (self.operation.as_ref()?, self.full_view) {
            (Operation::Advancing { .. }, Some(0)) => {
                format!("{elapsed} · This view still shows the opening")
            }
            (Operation::Advancing { .. }, Some(shown)) => {
                format!("{elapsed} · This view still shows period {shown}")
            }
            (Operation::Reading(_), Some(_)) if self.game_behind => {
                format!("{elapsed} · Press K to go back to your game")
            }
            _ => elapsed,
        })
    }
}

pub(crate) fn track(
    state: Res<ObserverSession>,
    time: Res<Time<Real>>,
    mut progress: ResMut<OperationProgress>,
) {
    let operation = Operation::current(&state);
    let seconds = time.elapsed().saturating_sub(progress.started).as_secs();
    // Clock-only repaint must not rebuild the national economic projection.
    if state.quit_requested != progress.hidden
        || operation != progress.operation
        || full_view(&state) != progress.full_view
        || (operation.is_some() && seconds != progress.seconds)
    {
        progress.observe(&state, time.elapsed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;
    #[test]
    fn committed_period_remains_pending_until_authenticated_organizer_refresh_finishes() {
        let mut state = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(7)));
        state.ready(3, None);
        assert!(state.installed(&state.context()));
        state.set_organizer_control_pending(true);
        let mut progress = OperationProgress::default();
        progress.observe(&state, Duration::from_secs(10));
        progress.observe(&state, Duration::from_secs(15));
        assert_eq!(
            progress.caption().as_deref(),
            Some("Reading where we stand · 5s elapsed"),
            "a committed observation alone does not settle the organizer refresh"
        );
        assert!(
            state.begin_advance().is_none(),
            "refresh must block a duplicate advance"
        );
        state.set_organizer_control_pending(false);
        progress.observe(&state, Duration::from_secs(16));
        assert!(
            progress.caption().is_none(),
            "authenticated refresh ends pending feedback"
        );
    }
    #[test]
    fn progress_distinguishes_open_commit_and_authenticated_read_without_advancing_time() {
        let mut state = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(7)));
        let mut progress = OperationProgress::default();
        progress.observe(&state, Duration::from_secs(10));
        progress.observe(&state, Duration::from_secs(22));
        assert_eq!(
            progress
                .caption()
                .expect("the fixture call `caption` succeeds for the authored inputs"),
            "Opening your game · 12s elapsed"
        );
        state.ready(0, None);
        progress.observe(&state, Duration::from_secs(25));
        assert_eq!(
            progress
                .caption()
                .expect("the fixture call `caption` succeeds for the authored inputs"),
            "Opening the first period · 0s elapsed"
        );
        assert!(state.installed(&state.context()));
        progress.observe(&state, Duration::from_secs(29));
        assert!(progress.caption().is_none());
        let request = state
            .begin_advance()
            .expect("the session begins the authored advance");
        assert!(state.begin_advance().is_none());
        progress.observe(&state, Duration::from_secs(30));
        progress.observe(&state, Duration::from_secs(37));
        assert_eq!(
            progress
                .caption()
                .expect("the fixture call `caption` succeeds for the authored inputs"),
            "Period 1 begins · 7s elapsed · This view still shows the opening"
        );
        assert_eq!(state.durable_tick, 0);
        assert!(state.acknowledge(request, 1, Some("committed".into())));
        progress.observe(&state, Duration::from_secs(38));
        assert_eq!(
            progress
                .caption()
                .expect("the fixture call `caption` succeeds for the authored inputs"),
            "Opening period 1 · 0s elapsed"
        );
        assert!(state.begin_advance().is_none());
        assert!(state.installed(&state.context()));
        progress.observe(&state, Duration::from_secs(40));
        assert!(progress.caption().is_none());
    }
    #[test]
    fn real_stage_before_tracker_preserves_elapsed_and_clears_on_ack_or_failure() {
        use babylon_persistence::runtime_session::RuntimeAdvanceStage as Stage;
        for terminal in ["commit", "failure", "reopen"] {
            let mut state = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(7)));
            state.ready(3, None);
            let context = state.context();
            assert!(state.installed(&context));
            let request = state
                .begin_advance()
                .expect("the session begins the authored advance");
            let mut progress = OperationProgress::default();
            // First stage arrives before track has seen the pending request.
            progress
                .report_stage(
                    &state,
                    request,
                    4,
                    Stage::PreparingCommitments,
                    Duration::from_secs(30),
                )
                .expect("the fixture call `report_stage` succeeds for the authored inputs");
            progress
                .report_stage(
                    &state,
                    request,
                    4,
                    Stage::ResolvingEconomy,
                    Duration::from_secs(37),
                )
                .expect("the fixture call `report_stage` succeeds for the authored inputs");
            assert_eq!(
                progress
                    .caption()
                    .expect("the fixture call `caption` succeeds for the authored inputs"),
                "Period 4 · The economy moves · 7s elapsed · This view still shows period 3"
            );
            let before = progress.caption();
            assert!(progress
                .report_stage(
                    &state,
                    request,
                    4,
                    Stage::ResolvingEconomy,
                    Duration::from_secs(38)
                )
                .is_err());
            assert_eq!(
                progress.caption(),
                before,
                "duplicate refusal leaves presentation unchanged"
            );
            match terminal {
                "commit" => assert!(state.acknowledge(request, 4, Some("hash".into()))),
                "failure" => state.fail("transport uncertainty".into()),
                "reopen" => state.ready(3, None),
                _ => unreachable!(),
            }
            progress.observe(&state, Duration::from_secs(39));
            assert_eq!(progress.stage, None);
            if terminal == "failure" {
                assert!(progress.caption().is_none());
                assert!(state.advance_pending());
            } else {
                assert!(progress
                    .caption()
                    .expect("the fixture call `caption` succeeds for the authored inputs")
                    .starts_with("Opening period"));
            }
        }
    }

    /// A player who opens the full view while a turn closes sees the last turn's, and is told so. The normal view says
    /// nothing of it: the board belongs to the turn that is being played.
    #[test]
    fn the_full_view_says_which_period_it_shows_while_the_next_one_closes() {
        let mut state = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(7)));
        state.set_perspective(Perspective::PlayerKnowledge);
        state.ready(3, None);
        assert!(state.installed(&state.context()));
        let request = state.begin_advance().expect("the turn begins");
        let mut progress = OperationProgress::default();
        progress.observe(&state, Duration::from_secs(10));
        progress.observe(&state, Duration::from_secs(12));
        assert_eq!(
            progress.caption().as_deref(),
            Some("Period 4 begins · 2s elapsed")
        );
        state.set_perspective(Perspective::FullObserver);
        progress.observe(&state, Duration::from_secs(13));
        assert_eq!(
            progress.caption().as_deref(),
            Some("Period 4 begins · 3s elapsed · This view still shows period 3")
        );
        assert!(state.installed(&state.context()));
        assert!(state.acknowledge(request, 4, None));
        progress.observe(&state, Duration::from_secs(14));
        assert_eq!(
            progress.caption().as_deref(),
            Some("Opening period 4 · 0s elapsed")
        );
        state.organizer_enabled = true;
        progress.observe(&state, Duration::from_secs(15));
        assert_eq!(
            progress.caption().as_deref(),
            Some("Opening period 4 · 1s elapsed · Press K to go back to your game")
        );
    }

    #[test]
    fn failed_or_replaced_read_has_no_stale_elapsed_progress() {
        let mut state = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(7)));
        state.ready(2, None);
        let mut progress = OperationProgress::default();
        progress.observe(&state, Duration::from_secs(5));
        state.inspect_tick(1);
        progress.observe(&state, Duration::from_secs(25));
        assert_eq!(
            progress
                .caption()
                .expect("the fixture call `caption` succeeds for the authored inputs"),
            "Opening period 1 · 0s elapsed"
        );
        state.fail("Read refused".into());
        progress.observe(&state, Duration::from_secs(30));
        assert!(progress.caption().is_none());
    }
}
