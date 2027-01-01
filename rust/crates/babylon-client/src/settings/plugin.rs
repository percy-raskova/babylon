//! `SettingsPlugin`: the settings in play at launch, the page's systems, and the write of each
//! change.

use babylon_persistence::material_runtime::decision_host::DecisionHost;
use bevy::prelude::*;

use super::page::{self, LanePoll, SettingInput};
use super::store::{self, SettingsStore};
use crate::game_dice::NextDice;
use crate::navigation::GodMode;
use crate::observer_audio::ObserverAudioSettings;
use crate::observer_focus::ObserverFocusSystems;
use crate::observer_io::ObserverSet;
use crate::observer_ui::ObserverUiState;

/// Installs the settings page and the settings file.
///
/// The app inserts the [`SettingsStore`] it opened; without one the plugin keeps no file. The
/// shell's `ObserverUiState`, `ObserverAudioSettings`, `GodMode` and `ObserverSession`
/// resources and its `ObserverCommand` and `Navigate` messages must exist.
pub(crate) struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SettingsStore>()
            .insert_resource(LanePoll::for_launch(DecisionHost::allowed_at_launch()))
            .init_resource::<NextDice>()
            .add_message::<SettingInput>()
            .add_systems(Startup, apply_at_launch)
            .add_systems(
                PreUpdate,
                page::sync_focus.in_set(ObserverFocusSystems::Eligibility),
            )
            .add_systems(
                Update,
                (
                    page::fill_slots,
                    (page::arrow_keys, page::type_dice, page::apply_inputs)
                        .chain()
                        .in_set(ObserverSet::Input)
                        .before(crate::observer_ui::keyboard),
                    page::poll_lane_status.in_set(ObserverSet::Install),
                    page::paint.in_set(ObserverSet::Paint),
                ),
            )
            .add_systems(PostUpdate, save_changes)
            .add_observer(page::keyboard_activate)
            .add_observer(page::pointer_click);
    }
}

/// Puts the file's display and sound settings in play. God mode was settled when the app was
/// built, because a launch flag outranks the file.
fn apply_at_launch(
    store: Res<SettingsStore>,
    mut ui: ResMut<ObserverUiState>,
    mut audio: ResMut<ObserverAudioSettings>,
) {
    store::apply_display_and_sound(*store.file(), &mut ui, &mut audio);
}

/// Writes the file when a setting in play changed this frame, by the page or by a hotkey.
fn save_changes(
    ui: Res<ObserverUiState>,
    audio: Res<ObserverAudioSettings>,
    god_mode: Res<GodMode>,
    mut store: ResMut<SettingsStore>,
) {
    let now = store::in_play(&ui, &audio, *god_mode, store.decision_model());
    if !store.records(now) {
        store.record(now);
    }
}
