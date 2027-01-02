//! Shared button and dispatch decisions for one observer transport.
//! Only an acknowledged runtime commit changes the displayed durable period.

use crate::navigation::GodMode;
use crate::observer::{ObserverSession, SessionPhase};
use crate::observer_ui::{self, ObserverCommand};
use babylon_kernel::clock::{CampaignDuration, DAYS_PER_TICK, TICKS_PER_YEAR, WEEKS_PER_TICK};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ControlAvailability {
    Enabled,
    Disabled(&'static str),
}

pub(crate) fn period_advance_help() -> String {
    format!("One period advances {WEEKS_PER_TICK} weeks / {DAYS_PER_TICK} days in one simulation tick. {TICKS_PER_YEAR} periods make a 52-week model year; these are not calendar months. Advance submits one period and then pauses. Play continues authorized routine work one period at a time, waiting for each committed view and any updated organizer situation. A reviewed one-off ruling runs only once; a saved draft is not submitted by Play. Speed sets the delay between ready periods and never confirms a ruling. Pause stops future requests; a period already underway may finish once. Reading reports or a new disclosed City PD notice pauses Play. Disclosed freight loss pauses play; Stop on delivery adds delivery pauses. Production follows the previous period's committed plan. New deliveries enter planning for the following period. Time changes only after a confirmed commit.")
}

const PENDING: ControlAvailability =
    ControlAvailability::Disabled("Wait for the current period to finish committing");
const HISTORICAL: ControlAvailability =
    ControlAvailability::Disabled("Return Live before advancing the campaign");
const CLOSING: ControlAvailability = ControlAvailability::Disabled(
    "Closing the campaign; committed periods are saved automatically",
);

fn view_availability(state: &ObserverSession) -> ControlAvailability {
    match state.phase {
        SessionPhase::Connecting => {
            ControlAvailability::Disabled("Waiting for the campaign to open")
        }
        SessionPhase::Loading => ControlAvailability::Disabled("Loading the committed observation"),
        SessionPhase::Failed | SessionPhase::Closed => {
            ControlAvailability::Disabled("Reopen the campaign to reconcile committed progress")
        }
        SessionPhase::Advancing => PENDING,
        SessionPhase::Ready | SessionPhase::Complete => ControlAvailability::Enabled,
    }
}

/// Read navigation waits for the outstanding commit and its exact observation.
pub(crate) fn inspection_availability(state: &ObserverSession) -> ControlAvailability {
    if state.quit_requested {
        CLOSING
    } else if state.advance_pending()
        && !matches!(state.phase, SessionPhase::Failed | SessionPhase::Closed)
    {
        PENDING
    } else {
        view_availability(state)
    }
}

fn advance_availability(state: &ObserverSession) -> ControlAvailability {
    if state.viewed_tick != state.durable_tick {
        return HISTORICAL;
    }
    if state.keep_playing_offered() {
        return ControlAvailability::Disabled(
            "The verdict is in; choose Keep playing to run on past it",
        );
    }
    if state.phase == SessionPhase::Complete
        || state
            .horizon()
            .is_some_and(|duration| duration.complete(state.durable_tick))
    {
        return ControlAvailability::Disabled(
            "Scenario complete; committed history remains available",
        );
    }
    if state.advance_pending() && pending_finishes_scenario(state) {
        return ControlAvailability::Disabled(
            "This is the final period; further play is unavailable",
        );
    }
    if state.durable_tick >= i64::MAX as u64 {
        return ControlAvailability::Disabled(
            "The campaign has reached its supported period limit",
        );
    }
    ControlAvailability::Enabled
}

fn pending_finishes_scenario(state: &ObserverSession) -> bool {
    state.horizon().is_some_and(|duration| {
        state
            .durable_tick
            .checked_add(1)
            .is_some_and(|next| duration.complete(next))
    })
}

/// Keep playing is offered once, at a finite campaign's verdict period, on its live view.
fn keep_playing_availability(state: &ObserverSession) -> ControlAvailability {
    if state.advance_pending() {
        return PENDING;
    }
    if state.organizer_control_pending() {
        return ControlAvailability::Disabled("Waiting for the organization's runtime response");
    }
    if state.lifecycle_pending() {
        return ControlAvailability::Disabled("Waiting for the selected campaign to open");
    }
    if state.keep_playing_offered() {
        ControlAvailability::Enabled
    } else if state.continued() {
        ControlAvailability::Disabled("Play already runs on past the verdict")
    } else if state.viewed_tick != state.durable_tick {
        HISTORICAL
    } else {
        ControlAvailability::Disabled("Keep playing opens at the verdict period")
    }
}

/// Both the visible button and its command handler consult this same result.
///
/// `god_mode` is the start-up setting that `Navigation::god_mode` answers. In god mode an
/// organizer campaign may switch to the full view, and there the economic networks open.
pub(crate) fn availability(
    command: ObserverCommand,
    state: &ObserverSession,
    god_mode: GodMode,
) -> ControlAvailability {
    use ControlAvailability::{Disabled, Enabled};
    use ObserverCommand::{
        Live, NextPeriod, Perspective, PreviousPeriod, ReopenCampaign, Step, TogglePlay,
    };

    if command == ObserverCommand::Quit {
        return Enabled;
    }
    if state.quit_requested {
        return CLOSING;
    }
    if (crate::observer_io::campaign_preset(command).is_some() || command == ReopenCampaign)
        && state.runtime_disconnected()
    {
        return Disabled("Runtime connection unavailable; close and relaunch Babylon");
    }

    // A lost acknowledgement retains the pending request. Deliberate reopen is
    // the recovery path; it reconciles durability before any further advance.
    if matches!(command, ReopenCampaign)
        && matches!(state.phase, SessionPhase::Failed | SessionPhase::Closed)
    {
        return Enabled;
    }
    if state.advance_pending() && command == Step {
        return if matches!(state.phase, SessionPhase::Failed | SessionPhase::Closed) {
            Disabled("Reopen the campaign to reconcile committed progress")
        } else {
            PENDING
        };
    }
    match command {
        ObserverCommand::KeepPlaying => keep_playing_availability(state),
        Perspective if state.organizer_enabled && !god_mode.opens_full_view_to_organizer() => {
            Disabled("This game shows what your organization knows. Turn on God mode in Settings for the full view")
        }
        TogglePlay if state.playing => Enabled,
        Step | TogglePlay if state.organizer_control_pending() => {
            Disabled("Waiting for the organization's runtime response")
        }
        Step | TogglePlay if state.lifecycle_pending() => {
            Disabled("Waiting for the selected campaign to open")
        }
        TogglePlay => {
            let advance = advance_availability(state);
            if advance != Enabled {
                return advance;
            }
            match state.phase {
                // This queues transport, never a second outstanding advance.
                SessionPhase::Ready | SessionPhase::Loading | SessionPhase::Advancing => Enabled,
                _ => view_availability(state),
            }
        }
        Step => {
            let view = view_availability(state);
            if view == Enabled {
                advance_availability(state)
            } else {
                view
            }
        }
        Perspective if can_change_view(state) => Enabled,
        PreviousPeriod | NextPeriod | Live | Perspective => {
            let view = inspection_availability(state);
            if view != Enabled {
                return view;
            }
            match command {
                PreviousPeriod if state.viewed_tick == 0 => {
                    Disabled("Already at the opening period")
                }
                NextPeriod | Live if state.viewed_tick >= state.durable_tick => {
                    Disabled("Already viewing the live committed period")
                }
                _ => Enabled,
            }
        }
        ObserverCommand::Money
            if state.organizer_enabled && !god_mode.opens_full_view_to_organizer() =>
        {
            Disabled("Money flows show in the full view. Turn on God mode in Settings to open it")
        }
        ObserverCommand::Money
        | ObserverCommand::RoadLayer(_)
        | ObserverCommand::NetworkSector(_) => {
            if state.context().perspective == crate::observer::Perspective::FullObserver {
                // These commands only repaint the installed committed snapshot.
                // They neither change observation identity nor request a new read.
                if state.advance_pending()
                    && matches!(state.phase, SessionPhase::Ready | SessionPhase::Advancing)
                {
                    Enabled
                } else {
                    inspection_availability(state)
                }
            } else {
                Disabled("The economy network shows in the full view: press K")
            }
        }
        // Presentation controls and deliberate campaign choices remain usable.
        _ => Enabled,
    }
}

/// Whether the player may change the view of an organizer's game although something is under way. While a turn closes
/// both views still show the last one, so the player may look into the full view. The full view may take minutes to
/// read, and the game is played from the other one, so the player may always go back.
fn can_change_view(state: &ObserverSession) -> bool {
    let full = state.context().perspective == crate::observer::Perspective::FullObserver;
    state.organizer_enabled
        && !state.quit_requested
        && !state.lifecycle_pending()
        && match state.phase {
            SessionPhase::Loading => full,
            SessionPhase::Ready | SessionPhase::Advancing => true,
            _ => false,
        }
}

/// How an organizer sees the whole economy: the known-only view shows no network of trades.
/// The key of the full view, where a reading is missing.
pub(crate) const FULL_VIEW_KEY: &str =
    "Press K for the full view of this game, and K again for what your organization knows.";

pub(crate) const FULL_VIEW_ROUTE: &str = "Your organization does not know the whole economy. Press K for the full view of this game, with every workplace, trade and money flow, and K again for what your organization knows.";

/// The availability of a command that god mode cannot change: every command but the switch of
/// view and the money map, such as a step, a period or a campaign's lifecycle.
pub(crate) fn campaign_availability(
    command: ObserverCommand,
    state: &ObserverSession,
) -> ControlAvailability {
    debug_assert!(
        !matches!(
            command,
            ObserverCommand::Perspective | ObserverCommand::Money
        ),
        "{command:?} depends on god mode; ask `availability`"
    );
    availability(command, state, GodMode::Off)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TurnPresentation {
    pub period: String,
    pub status: String,
    pub play_label: &'static str,
    pub step_label: String,
}

fn pending_status(state: &ObserverSession) -> String {
    let target = state.durable_tick.checked_add(1).map_or_else(
        || "the requested period".to_owned(),
        |period| format!("period {period}"),
    );
    if state.playing {
        format!("Playing; advancing to {target}...")
    } else {
        format!("Finishing {target}; paused after this period.")
    }
}

fn turn_status(state: &ObserverSession) -> String {
    if state.quit_requested {
        return if state.advance_pending()
            && !matches!(state.phase, SessionPhase::Failed | SessionPhase::Closed)
        {
            "Finishing the current period before closing. Completed periods are saved automatically."
                .into()
        } else {
            "Closing the campaign. Completed periods are saved automatically.".into()
        };
    }
    if state.phase == SessionPhase::Failed {
        return if state.runtime_disconnected() {
            state.uncertain_campaign_id().map_or_else(
                || "Runtime connection closed. Close and relaunch Babylon.".into(),
                |campaign| format!("Runtime connection closed. Relaunch and Open requested campaign {campaign} to reconcile."),
            )
        } else {
            state
                .admission_notice()
                .unwrap_or("Campaign unavailable. Choose a campaign or Reopen to reconcile.")
                .into()
        };
    }
    if state.phase == SessionPhase::Closed {
        return "Campaign closed. Reopen to continue.".into();
    }
    if state.keep_playing_pending() {
        return "Recording the choice to keep playing past the verdict...".into();
    }
    if state.advance_pending() || state.phase == SessionPhase::Advancing {
        return pending_status(state);
    }
    if state.lifecycle_pending() {
        return "Opening the selected campaign...".into();
    }
    if state.organizer_control_pending() {
        return if state.playing {
            "Playing; reading the organization's committed situation...".into()
        } else {
            "Paused; reading the organization's committed situation...".into()
        };
    }
    let historical = state.viewed_tick < state.durable_tick;
    match state.phase {
        SessionPhase::Connecting => "Opening the campaign...".into(),
        SessionPhase::Loading if historical => format!(
            "Loading committed period {} (live {}).",
            state.viewed_tick, state.durable_tick,
        ),
        SessionPhase::Loading if state.durable_tick == 0 => {
            "Loading the opening campaign observation...".into()
        }
        SessionPhase::Loading => format!("Loading committed period {}...", state.durable_tick),
        SessionPhase::Complete if state.keep_playing_offered() => format!(
            "The verdict is in at period {}. Keep playing, or read the closing report.",
            state.durable_tick
        ),
        SessionPhase::Complete => "Scenario complete. History remains available.".into(),
        SessionPhase::Ready if historical => format!(
            "History {} / live {}. Return Live to advance.",
            state.viewed_tick, state.durable_tick
        ),
        SessionPhase::Ready if state.playing => "Playing; awaiting the next period.".into(),
        SessionPhase::Ready => "Paused. Advance one four-week period when ready.".into(),
        SessionPhase::Advancing | SessionPhase::Failed | SessionPhase::Closed => {
            unreachable!("handled above")
        }
    }
}

pub(crate) fn turn_presentation(state: &ObserverSession) -> TurnPresentation {
    let pending = (state.advance_pending() && !state.keep_playing_pending())
        || state.phase == SessionPhase::Advancing;
    let next = state.durable_tick.checked_add(1);
    let historical = state.viewed_tick < state.durable_tick;
    // A finite campaign counts toward its final period, read from the session's duration. Once
    // play runs on past it, the period it reached the verdict at stays named.
    let of_final = state
        .duration
        .and_then(CampaignDuration::final_period)
        .map_or_else(String::new, |last| {
            if state.continued() {
                format!(" · VERDICT AT {last}")
            } else {
                format!(" OF {last}")
            }
        });
    let period = format!(
        "PERIOD {}{of_final}{}\n{WEEKS_PER_TICK} weeks / {DAYS_PER_TICK} days",
        state.viewed_tick,
        if historical { " / HISTORY" } else { "" },
    );
    let play_label = if state.playing {
        "Pause"
    } else if pending && pending_finishes_scenario(state) {
        "Play unavailable"
    } else {
        "Play"
    };
    let step_label = match state.phase {
        SessionPhase::Failed | SessionPhase::Closed | SessionPhase::Connecting => {
            "Advance unavailable".into()
        }
        _ if pending => next.map_or_else(
            || "Processing period".into(),
            |period| format!("Processing period {period}"),
        ),
        _ if historical => "Advance unavailable".into(),
        SessionPhase::Loading => format!("Loading period {}", state.viewed_tick),
        SessionPhase::Complete if state.keep_playing_offered() => "Verdict reached".into(),
        SessionPhase::Complete => "Scenario complete".into(),
        _ => next.map_or_else(
            || "Period limit reached".into(),
            |_| observer_ui::ADVANCE_LABEL.into(),
        ),
    };
    TurnPresentation {
        period,
        status: turn_status(state),
        play_label,
        step_label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observer::Perspective;
    use crate::observer_ui::NetworkSector;
    use crate::observer_ui::RoadLayer;
    use crate::trade_family::TradeFamily;
    use babylon_persistence::identity::CampaignId;
    use uuid::Uuid;

    fn ready(tick: u64) -> ObserverSession {
        let mut state = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(1)));
        state.ready(tick, None);
        assert!(state.installed(&state.context()));
        state
    }

    #[test]
    fn period_labels_identify_one_four_week_tick_and_a_thirteen_period_model_year() {
        let mut state = ready(0);
        assert_eq!(
            turn_presentation(&state).period,
            "PERIOD 0\n4 weeks / 28 days"
        );
        assert_eq!(turn_presentation(&state).play_label, "Play");
        assert_eq!(
            turn_presentation(&state).step_label,
            observer_ui::ADVANCE_LABEL
        );
        let request = state
            .begin_advance()
            .expect("the session begins the authored advance");
        assert!(state.acknowledge(request, 1, None));
        assert!(state.installed(&state.context()));
        assert_eq!(
            turn_presentation(&state).period,
            "PERIOD 1\n4 weeks / 28 days"
        );
        assert!(!state.playing);
        assert!(turn_presentation(&state).status.starts_with("Paused."));
        assert_eq!(
            turn_presentation(&ready(13)).period,
            "PERIOD 13\n4 weeks / 28 days"
        );
        assert_eq!(
            turn_presentation(&ready(14)).period,
            "PERIOD 14\n4 weeks / 28 days"
        );
        assert!(period_advance_help().contains("13 periods make a 52-week model year"));
        state.duration = Some(babylon_kernel::clock::CampaignDuration::Finite { final_period: 1 });
        state.complete();
        assert!(turn_presentation(&state)
            .status
            .starts_with("Scenario complete"));
    }

    #[test]
    fn quit_remains_available_while_pending_or_failed_and_has_persistent_status() {
        let mut state = ready(3);
        let request = state
            .begin_advance()
            .expect("the session begins the authored advance");
        assert_eq!(
            availability(ObserverCommand::Quit, &state, GodMode::On),
            ControlAvailability::Enabled
        );
        state.quit_requested = true;
        assert_eq!(inspection_availability(&state), CLOSING);
        assert!(turn_presentation(&state)
            .status
            .contains("Finishing the current period before closing"));
        assert!(matches!(
            availability(ObserverCommand::TogglePlay, &state, GodMode::On),
            ControlAvailability::Disabled(_)
        ));
        assert!(state.acknowledge(request, 4, None));
        assert!(state.installed(&state.context()));
        assert!(state.begin_advance().is_none());
        assert!(turn_presentation(&state)
            .status
            .starts_with("Closing the campaign"));
        state.fail("Lost connection".into());
        assert_eq!(
            availability(ObserverCommand::Quit, &state, GodMode::On),
            ControlAvailability::Enabled
        );
    }

    #[test]
    fn pending_request_overrides_ready_after_a_perspective_refresh() {
        let mut state = ready(3);
        state
            .begin_advance()
            .expect("the session begins the authored advance");
        state.set_perspective(Perspective::PlayerKnowledge);
        assert!(state.installed(&state.context()));
        assert_eq!(state.phase, SessionPhase::Ready);
        assert_eq!(
            availability(ObserverCommand::Step, &state, GodMode::On),
            PENDING
        );
        assert_eq!(
            availability(ObserverCommand::Perspective, &state, GodMode::On),
            PENDING
        );
        let presentation = turn_presentation(&state);
        assert_eq!(presentation.period, "PERIOD 3\n4 weeks / 28 days");
        assert!(presentation.status.contains("Finishing period 4"));
        assert_eq!(presentation.step_label, "Processing period 4");
    }

    #[test]
    fn pause_and_resume_remain_available_until_inflight_acknowledgement() {
        let mut state = ready(3);
        let request = state
            .begin_advance()
            .expect("the session begins the authored advance");
        state.playing = true;
        assert_eq!(
            availability(ObserverCommand::TogglePlay, &state, GodMode::On),
            ControlAvailability::Enabled
        );
        assert_eq!(turn_presentation(&state).play_label, "Pause");
        state.playing = false;
        assert_eq!(
            availability(ObserverCommand::TogglePlay, &state, GodMode::On),
            ControlAvailability::Enabled
        );
        assert!(turn_presentation(&state)
            .status
            .contains("paused after this period"));
        assert!(!state.acknowledge(request + 1, 4, None));
        assert!(!state.acknowledge(request, 5, None));
        assert_eq!(
            turn_presentation(&state).period,
            "PERIOD 3\n4 weeks / 28 days"
        );
        assert!(state.acknowledge(request, 4, None));
        assert_eq!(
            turn_presentation(&state).period,
            "PERIOD 4\n4 weeks / 28 days"
        );
        assert!(turn_presentation(&state)
            .status
            .contains("Loading committed period 4"));
        assert!(matches!(
            availability(ObserverCommand::Step, &state, GodMode::On),
            ControlAvailability::Disabled(_)
        ));
        state.playing = true;
        assert_eq!(
            availability(ObserverCommand::TogglePlay, &state, GodMode::On),
            ControlAvailability::Enabled
        );
        assert!(state.installed(&state.context()));
        assert_eq!(
            availability(ObserverCommand::Step, &state, GodMode::On),
            ControlAvailability::Enabled
        );
    }

    #[test]
    fn history_bounds_and_loading_have_explicit_reasons() {
        let mut state = ready(3);
        assert!(matches!(
            availability(ObserverCommand::NextPeriod, &state, GodMode::On),
            ControlAvailability::Disabled(_)
        ));
        assert!(matches!(
            availability(ObserverCommand::Live, &state, GodMode::On),
            ControlAvailability::Disabled(_)
        ));
        state.inspect_tick(0);
        assert!(turn_presentation(&state)
            .status
            .contains("Loading committed period 0"));
        assert_eq!(turn_presentation(&state).step_label, "Advance unavailable");
        assert!(matches!(
            availability(ObserverCommand::PreviousPeriod, &state, GodMode::On),
            ControlAvailability::Disabled(_)
        ));
        assert!(state.installed(&state.context()));
        assert_eq!(
            availability(ObserverCommand::Step, &state, GodMode::On),
            HISTORICAL
        );
        assert_eq!(
            availability(ObserverCommand::TogglePlay, &state, GodMode::On),
            HISTORICAL
        );
        assert_eq!(
            availability(ObserverCommand::NextPeriod, &state, GodMode::On),
            ControlAvailability::Enabled
        );
        assert_eq!(
            availability(ObserverCommand::Live, &state, GodMode::On),
            ControlAvailability::Enabled
        );
        assert!(matches!(
            availability(ObserverCommand::PreviousPeriod, &state, GodMode::On),
            ControlAvailability::Disabled(_)
        ));
        assert_eq!(
            turn_presentation(&state).period,
            "PERIOD 0 / HISTORY\n4 weeks / 28 days"
        );
    }

    #[test]
    fn pending_blocks_context_changes_but_failure_reopen_can_reconcile() {
        let mut state = ready(3);
        state
            .begin_advance()
            .expect("the session begins the authored advance");
        for command in [
            ObserverCommand::Perspective,
            ObserverCommand::PreviousPeriod,
            ObserverCommand::NextPeriod,
            ObserverCommand::Live,
        ] {
            assert_eq!(availability(command, &state, GodMode::On), PENDING);
        }
        for command in [
            ObserverCommand::NewCampaign,
            ObserverCommand::NewDelayedCampaign,
            ObserverCommand::NewSharedFreightAmpleCampaign,
            ObserverCommand::NewSharedFreightConstrainedCampaign,
            ObserverCommand::ReopenCampaign,
        ] {
            assert_eq!(
                availability(command, &state, GodMode::On),
                ControlAvailability::Enabled
            );
        }
        state.fail("lost acknowledgement".into());
        assert!(state.advance_pending());
        assert_eq!(
            availability(ObserverCommand::ReopenCampaign, &state, GodMode::On),
            ControlAvailability::Enabled
        );
        assert_eq!(
            turn_presentation(&state).period,
            "PERIOD 3\n4 weeks / 28 days"
        );
        assert!(turn_presentation(&state)
            .status
            .contains("Reopen to reconcile"));
        state.ready(4, None);
        assert!(!state.advance_pending());
        assert!(state.installed(&state.context()));
        assert_eq!(
            availability(ObserverCommand::Step, &state, GodMode::On),
            ControlAvailability::Enabled
        );
    }

    #[test]
    fn pending_local_network_reads_preserve_transport_and_context_guards() {
        let mut state = ready(3);
        state
            .begin_advance()
            .expect("the session begins the authored advance");
        for command in [
            ObserverCommand::RoadLayer(RoadLayer::EconomyNetwork),
            ObserverCommand::NetworkSector(NetworkSector::Family(TradeFamily::Factories)),
        ] {
            assert_eq!(
                availability(command, &state, GodMode::On),
                ControlAvailability::Enabled
            );
            state.key_view(crate::observer::Perspective::PlayerKnowledge);
            assert!(matches!(
                availability(command, &state, GodMode::On),
                ControlAvailability::Disabled(_)
            ));
            state.key_view(crate::observer::Perspective::FullObserver);
        }
        for command in [
            ObserverCommand::Step,
            ObserverCommand::PreviousPeriod,
            ObserverCommand::Perspective,
        ] {
            assert_eq!(availability(command, &state, GodMode::On), PENDING);
        }
        state.phase = SessionPhase::Loading;
        assert_eq!(
            availability(
                ObserverCommand::RoadLayer(RoadLayer::EconomyNetwork),
                &state,
                GodMode::On
            ),
            PENDING
        );
    }

    #[test]
    fn completion_keeps_history_and_disables_further_advances() {
        let mut state = ready(16);
        state.complete();
        for command in [ObserverCommand::Step, ObserverCommand::TogglePlay] {
            assert!(matches!(
                availability(command, &state, GodMode::On),
                ControlAvailability::Disabled(_)
            ));
        }
        assert_eq!(
            availability(ObserverCommand::PreviousPeriod, &state, GodMode::On),
            ControlAvailability::Enabled
        );
        assert_eq!(
            availability(ObserverCommand::History, &state, GodMode::On),
            ControlAvailability::Enabled
        );
        assert_eq!(turn_presentation(&state).step_label, "Scenario complete");
    }

    #[test]
    fn history_disclosure_remains_usable_during_pending_and_unavailable_views() {
        let mut state = ready(3);
        state
            .begin_advance()
            .expect("the session begins the authored advance");
        for phase in [
            SessionPhase::Advancing,
            SessionPhase::Loading,
            SessionPhase::Ready,
            SessionPhase::Failed,
            SessionPhase::Closed,
        ] {
            state.phase = phase;
            assert!(state.advance_pending());
            assert_eq!(
                availability(ObserverCommand::History, &state, GodMode::On),
                ControlAvailability::Enabled
            );
        }
    }

    /// A campaign with a final period counts toward it (the national game ends after period 260,
    /// ADR341 D3). The count comes from the session's duration, so a continuous campaign has none.
    #[test]
    fn a_finite_campaign_counts_its_periods_toward_the_final_one() {
        let mut state = ready(12);
        state.duration =
            Some(babylon_kernel::clock::CampaignDuration::Finite { final_period: 260 });
        assert_eq!(
            turn_presentation(&state).period,
            "PERIOD 12 OF 260\n4 weeks / 28 days"
        );
        state.viewed_tick = 3;
        assert_eq!(
            turn_presentation(&state).period,
            "PERIOD 3 OF 260 / HISTORY\n4 weeks / 28 days"
        );
        state.viewed_tick = 12;
        state.duration = Some(babylon_kernel::clock::CampaignDuration::Continuous);
        assert_eq!(
            turn_presentation(&state).period,
            "PERIOD 12\n4 weeks / 28 days"
        );
    }

    /// The verdict at period 260 offers Keep playing (ADR370). Once the runtime records the
    /// choice, play runs on, and the period label keeps naming the verdict period.
    #[test]
    fn the_verdict_offers_keep_playing_and_play_on_names_the_verdict_period() {
        let mut state = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(1)));
        state.organizer_enabled = true;
        state.duration =
            Some(babylon_kernel::clock::CampaignDuration::Finite { final_period: 260 });
        state.ready(260, None);
        assert!(state.installed(&state.context()));
        assert_eq!(state.phase, SessionPhase::Complete);
        let turn = turn_presentation(&state);
        assert_eq!(turn.step_label, "Verdict reached");
        assert_eq!(
            turn.status,
            "The verdict is in at period 260. Keep playing, or read the closing report."
        );
        assert_eq!(
            availability(ObserverCommand::KeepPlaying, &state, GodMode::On),
            ControlAvailability::Enabled
        );
        assert_eq!(
            availability(ObserverCommand::Step, &state, GodMode::On),
            ControlAvailability::Disabled(
                "The verdict is in; choose Keep playing to run on past it"
            )
        );
        let request = state
            .begin_keep_playing()
            .expect("the verdict period offers keep playing");
        assert_eq!(
            turn_presentation(&state).status,
            "Recording the choice to keep playing past the verdict..."
        );
        assert_eq!(
            availability(ObserverCommand::KeepPlaying, &state, GodMode::On),
            PENDING
        );
        assert!(state.kept_playing(request, 260));
        assert_eq!(
            turn_presentation(&state).period,
            "PERIOD 260 · VERDICT AT 260\n4 weeks / 28 days"
        );
        assert_eq!(
            availability(ObserverCommand::Step, &state, GodMode::On),
            ControlAvailability::Enabled
        );
        assert_eq!(
            availability(ObserverCommand::KeepPlaying, &state, GodMode::On),
            ControlAvailability::Disabled("Play already runs on past the verdict")
        );
    }

    #[test]
    fn final_pending_period_can_pause_but_cannot_promise_further_play() {
        let mut state = ready(15);
        state.duration = Some(babylon_kernel::clock::CampaignDuration::Finite { final_period: 16 });
        state
            .begin_advance()
            .expect("the session begins the authored advance");
        assert_eq!(
            turn_presentation(&state).period,
            "PERIOD 15 OF 16\n4 weeks / 28 days"
        );
        assert_eq!(turn_presentation(&state).play_label, "Play unavailable");
        assert_eq!(
            availability(ObserverCommand::TogglePlay, &state, GodMode::On),
            ControlAvailability::Disabled("This is the final period; further play is unavailable")
        );
        state.playing = true;
        assert_eq!(turn_presentation(&state).play_label, "Pause");
        assert_eq!(
            availability(ObserverCommand::TogglePlay, &state, GodMode::On),
            ControlAvailability::Enabled
        );
    }

    /// An organizer campaign as admission leaves it: ready, keyed to earned knowledge.
    fn organizer(tick: u64) -> ObserverSession {
        let mut state = ready(tick);
        state.organizer_enabled = true;
        state.key_view(Perspective::PlayerKnowledge);
        state
    }

    #[test]
    fn an_organizer_may_change_the_view_while_a_turn_closes_and_leave_a_full_view_that_is_still_read(
    ) {
        let switch = |state: &ObserverSession| {
            availability(ObserverCommand::Perspective, state, GodMode::On)
        };
        let mut state = organizer(3);
        state.begin_advance().expect("the turn begins");
        assert_eq!(switch(&state), ControlAvailability::Enabled);
        assert_eq!(
            availability(ObserverCommand::PreviousPeriod, &state, GodMode::On),
            PENDING
        );
        state.set_perspective(Perspective::FullObserver);
        assert_eq!(state.phase, SessionPhase::Loading);
        assert_eq!(switch(&state), ControlAvailability::Enabled);
        state.set_perspective(Perspective::PlayerKnowledge);
        assert_ne!(
            switch(&state),
            ControlAvailability::Enabled,
            "what the organization knows is read in a moment"
        );
        assert!(state.installed(&state.context()));
        assert_eq!(switch(&state), ControlAvailability::Enabled);
        state.fail("Lost connection".into());
        assert_ne!(switch(&state), ControlAvailability::Enabled);
    }

    const FULL_VIEW_COMMANDS: [ObserverCommand; 3] = [
        ObserverCommand::Money,
        ObserverCommand::RoadLayer(RoadLayer::EconomyNetwork),
        ObserverCommand::NetworkSector(NetworkSector::Family(TradeFamily::Factories)),
    ];

    #[test]
    fn in_god_mode_an_organizer_campaign_may_switch_to_the_full_view() {
        let state = organizer(3);
        assert_eq!(
            availability(ObserverCommand::Perspective, &state, GodMode::On),
            ControlAvailability::Enabled
        );
        assert_eq!(
            availability(ObserverCommand::Perspective, &state, GodMode::Off),
            ControlAvailability::Disabled("This game shows what your organization knows. Turn on God mode in Settings for the full view")
        );
    }

    #[test]
    fn in_god_mode_an_organizer_campaign_opens_the_economic_networks_in_the_full_view_only() {
        let mut state = organizer(3);
        for command in FULL_VIEW_COMMANDS {
            assert_eq!(
                availability(command, &state, GodMode::On),
                ControlAvailability::Disabled(
                    "The economy network shows in the full view: press K"
                ),
                "{command:?} in the known-only view"
            );
        }
        state.key_view(Perspective::FullObserver);
        for command in FULL_VIEW_COMMANDS {
            assert_eq!(
                availability(command, &state, GodMode::On),
                ControlAvailability::Enabled,
                "{command:?} in the full view"
            );
        }
    }

    #[test]
    fn out_of_god_mode_an_organizer_campaign_keeps_todays_refusals() {
        let state = organizer(3);
        assert_eq!(
            availability(ObserverCommand::Money, &state, GodMode::Off),
            ControlAvailability::Disabled(
                "Money flows show in the full view. Turn on God mode in Settings to open it"
            )
        );
        for command in [
            ObserverCommand::RoadLayer(RoadLayer::EconomyNetwork),
            ObserverCommand::NetworkSector(NetworkSector::Family(TradeFamily::Factories)),
        ] {
            assert_eq!(
                availability(command, &state, GodMode::Off),
                ControlAvailability::Disabled(
                    "The economy network shows in the full view: press K"
                )
            );
        }
    }

    #[test]
    fn god_mode_changes_no_availability_of_an_observer_campaign() {
        for view in [Perspective::FullObserver, Perspective::PlayerKnowledge] {
            let mut state = ready(3);
            state.key_view(view);
            for command in FULL_VIEW_COMMANDS
                .into_iter()
                .chain([ObserverCommand::Perspective, ObserverCommand::Step])
            {
                assert_eq!(
                    availability(command, &state, GodMode::On),
                    availability(command, &state, GodMode::Off),
                    "{command:?} in {view:?}"
                );
            }
        }
    }
}
