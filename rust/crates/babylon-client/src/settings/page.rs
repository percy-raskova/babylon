//! The settings page: its sections and rows with their values, and the presses and keys that
//! change a setting.
//!
//! The page is one list inside the menu's settings column, the same from the title and from the
//! pause menu. Each row shows its label and current value. Left and Right change the focused
//! row; Enter, Space and a click step it forward. The shell's hotkeys keep working: they change
//! the same resources, and the file follows whichever way a setting changed.

#[cfg(feature = "local-narration")]
use crate::dispatch::{self, Dispatch};
use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::input_focus::InputFocus;
use bevy::picking::hover::Hovered;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
#[cfg(feature = "local-narration")]
use bevy::tasks::{self, IoTaskPool, Task};

use babylon_interface::kit::setting_row;
use babylon_interface::theme::{text, ColorToken, InterfaceFonts, Theme, TypeStyle};

use super::file::{InterfaceSize, ModelDevice, Percent, PlayerSettings};
use super::lane_status::{self, LaneReading};
use super::store::{self, SettingsStore};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::game_dice::NextDice;
use crate::navigation::{GodMode, Navigate, Navigation, Perspective};
use crate::observer::ObserverSession;
use crate::observer_audio::ObserverAudioSettings;
use crate::observer_focus::{ObserverFocusTarget, ObserverKeyboardActivate, ObserverKeyboardClaim};
use crate::observer_theme as theme;
use crate::observer_ui::{self, ObserverCommand, ObserverUiState};
use crate::ui;

/// How often the page reads the lane status file while it shows, in seconds.
const LANE_POLL_SECONDS: f64 = 1.0;

/// The music volumes a step lands on, in percent.
const MUSIC_LEVELS: [u8; 5] = [0, 25, 50, 75, 100];

/// The sound effects volumes a step lands on, in percent.
const EFFECTS_LEVELS: [u8; 3] = [0, 40, 75];

/// The interface size of the larger setting, in percent of the fitted scale.
const LARGER_PERCENT: u16 = 115;

/// One row of the settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SettingKey {
    /// The view of the campaign. An action: the campaign keys its own view.
    Perspective,
    /// The interface size.
    InterfaceSize,
    /// Reduced motion.
    ReducedMotion,
    /// The music volume.
    MusicVolume,
    /// The sound effects volume.
    EffectsVolume,
    /// The in-game track. An action: the next track plays.
    MusicTrack,
    /// Whether City PD uses the decision model.
    DecisionModel,
    /// Where the engine runs the decision model.
    ModelDevice,
    /// The number the next new game's dice are rolled from. Typed, and never written to the file.
    NextDice,
    /// God mode.
    GodMode,
    /// Every setting back to its default.
    RestoreDefaults,
}

impl SettingKey {
    /// The words of the row's label.
    #[must_use]
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Perspective => "Observer perspective [K]",
            Self::InterfaceSize => "Interface size [U]",
            Self::ReducedMotion => "Reduced motion [M]",
            Self::MusicVolume => "Music volume [B]",
            Self::EffectsVolume => "Sound effects volume [F]",
            Self::MusicTrack => "Next in-game track [J]",
            Self::DecisionModel => "City PD uses the decision model",
            Self::ModelDevice => "Run the model on",
            Self::NextDice => "Dice number of the next new game",
            Self::GodMode => "God mode",
            Self::RestoreDefaults => "Restore defaults",
        }
    }
}

/// The page's sections in order, each with its rows. "Restore defaults" follows them.
pub(crate) const SECTIONS: [(&str, &[SettingKey]); 5] = [
    (
        "Display",
        &[
            SettingKey::Perspective,
            SettingKey::InterfaceSize,
            SettingKey::ReducedMotion,
        ],
    ),
    (
        "Sound",
        &[
            SettingKey::MusicVolume,
            SettingKey::EffectsVolume,
            SettingKey::MusicTrack,
        ],
    ),
    (
        "Decision model",
        &[SettingKey::DecisionModel, SettingKey::ModelDevice],
    ),
    ("New game", &[SettingKey::NextDice]),
    ("Debug", &[SettingKey::GodMode]),
];

/// Which way a row moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Left: the value before, stopping at the first.
    Back,
    /// Right: the value after, stopping at the last.
    Forward,
    /// Enter, Space or a click: the value after, round to the first after the last.
    Cycle,
}

/// A request to change one setting. The page's rows and keys send it.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SettingInput {
    /// The row.
    pub key: SettingKey,
    /// The way it moves.
    pub step: Step,
}

/// The settings column's list, which the page fills with its sections and rows.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct SettingsPageSlot;

/// A row of the page, and the control the player focuses and presses.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct SettingControl(pub(crate) SettingKey);

/// The value text of a row.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct SettingValueOf(pub(crate) SettingKey);

/// Separate facts about the two independent optional models.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) enum LaneStatusLine {
    City,
    #[cfg(feature = "local-narration")]
    Narrator,
}

/// The one line about the settings file: a file not used, or a write that failed.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct SettingsNotice;

/// The last read of the lane status file, and when it was made.
#[derive(Resource, Debug, Default)]
pub(crate) struct LanePoll {
    reading: LaneReading,
    #[cfg(feature = "local-narration")]
    narrator: String,
    read_at: Option<f64>,
    showing: bool,
}

impl LanePoll {
    pub(super) fn for_launch(city_pd_allowed: bool) -> Self {
        let reading = if city_pd_allowed {
            LaneReading::Unread
        } else {
            LaneReading::Disabled
        };
        Self {
            reading,
            ..Self::default()
        }
    }
}

/// The list the menu's settings column holds. The page fills it once the kit is ready.
pub(crate) fn page_slot() -> impl Bundle {
    (setting_row::setting_list(), SettingsPageSlot)
}

/// Fills each new page slot with the notice line, the sections, their rows and the status
/// line, and the "Restore defaults" row last.
pub(super) fn fill_slots(
    mut commands: Commands,
    slots: Query<Entity, Added<SettingsPageSlot>>,
    theme: Option<Res<Theme>>,
    fonts: Option<Res<InterfaceFonts>>,
) {
    let (Some(theme), Some(fonts)) = (theme, fonts) else {
        return;
    };
    for slot in &slots {
        spawn_page(&mut commands, *theme, &fonts, slot);
    }
}

fn spawn_page(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts, slot: Entity) {
    let surface = DeclaredSurface::new(SurfaceId::ObserverShell);
    commands.spawn((
        text::text(
            &theme,
            fonts,
            TypeStyle::Caption,
            ColorToken::CrimsonInk,
            "",
        ),
        SettingsNotice,
        surface,
        ChildOf(slot),
    ));
    for (title, keys) in SECTIONS {
        let heading = setting_row::setting_heading(commands, &theme, fonts, slot, title);
        commands.entity(heading).insert(surface);
        for key in keys {
            spawn_row(commands, theme, fonts, slot, *key);
        }
        if keys.contains(&SettingKey::DecisionModel) {
            let mut status_line = |line: LaneStatusLine| {
                commands.spawn((
                    text::text(&theme, fonts, TypeStyle::Caption, ColorToken::InkMuted, ""),
                    line,
                    surface,
                    ChildOf(slot),
                ));
            };
            status_line(LaneStatusLine::City);
            #[cfg(feature = "local-narration")]
            status_line(LaneStatusLine::Narrator);
        }
    }
    spawn_row(commands, theme, fonts, slot, SettingKey::RestoreDefaults);
}

fn spawn_row(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    parent: Entity,
    key: SettingKey,
) {
    let surface = DeclaredSurface::new(SurfaceId::ObserverShell);
    let slots = setting_row::setting_row(commands, &theme, fonts, parent, key.label(), "");
    commands.entity(slots.root).insert((
        ui::pressable(),
        Hovered::default(),
        ObserverFocusTarget::action(None),
        SettingControl(key),
        BackgroundColor(theme::PANEL),
        surface,
        Name::new("settings.row"),
    ));
    commands.entity(slots.label).insert(surface);
    commands
        .entity(slots.value)
        .insert((surface, SettingValueOf(key)));
}

/// The facts a row's value is read from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PageFacts {
    /// The view of the campaign.
    pub perspective: Perspective,
    /// The settings in play.
    pub settings: PlayerSettings,
    /// The in-game track's title.
    pub track_title: &'static str,
    /// The in-game track's place in the soundtrack, from 0.
    pub track: usize,
    /// The number typed for the next new game's dice.
    pub dice: NextDice,
}

/// The value a row shows.
#[must_use]
pub(crate) fn value_text(key: SettingKey, facts: &PageFacts) -> String {
    let on_off = |on: bool| if on { "On" } else { "Off" }.to_owned();
    let volume = |percent: Percent| match percent.get() {
        0 => "Muted".to_owned(),
        level => format!("{level}%"),
    };
    let settings = &facts.settings;
    match key {
        SettingKey::Perspective => facts.perspective.label().to_owned(),
        SettingKey::InterfaceSize => match settings.display.ui_scale {
            InterfaceSize::Automatic => "Automatic".to_owned(),
            InterfaceSize::Larger => format!("Larger ({LARGER_PERCENT}%)"),
        },
        SettingKey::ReducedMotion => on_off(settings.display.reduced_motion),
        SettingKey::MusicVolume => volume(settings.sound.music_volume),
        SettingKey::EffectsVolume => volume(settings.sound.effects_volume),
        SettingKey::MusicTrack => format!(
            "{} ({}/{})",
            facts.track_title,
            facts.track + 1,
            ObserverAudioSettings::track_count()
        ),
        SettingKey::DecisionModel => on_off(settings.decision_model.enabled),
        SettingKey::ModelDevice => match settings.decision_model.device {
            ModelDevice::Cpu => "CPU".to_owned(),
            ModelDevice::Gpu => "GPU".to_owned(),
        },
        SettingKey::NextDice => facts.dice.words(),
        SettingKey::GodMode => on_off(settings.debug.god_mode == GodMode::On),
        SettingKey::RestoreDefaults => String::new(),
    }
}

/// The level after `current` in `levels` for `step`.
fn step_level(levels: &[u8], current: Percent, step: Step) -> Percent {
    let value = current.get();
    let above = levels.iter().copied().find(|level| *level > value);
    let next = match step {
        Step::Back => levels
            .iter()
            .rev()
            .copied()
            .find(|level| *level < value)
            .unwrap_or(value),
        Step::Forward => above.unwrap_or(value),
        Step::Cycle => above.unwrap_or_else(|| levels.first().copied().unwrap_or(0)),
    };
    Percent::new_clamped(next)
}

/// What the page's rows change.
#[derive(SystemParam)]
pub(super) struct SettingTargets<'w> {
    ui: ResMut<'w, ObserverUiState>,
    audio: ResMut<'w, ObserverAudioSettings>,
    god_mode: ResMut<'w, GodMode>,
    store: ResMut<'w, SettingsStore>,
    dice: ResMut<'w, NextDice>,
    session: Res<'w, ObserverSession>,
    view: Res<'w, State<Perspective>>,
    commands: MessageWriter<'w, ObserverCommand>,
    navigate: MessageWriter<'w, Navigate>,
}

impl SettingTargets<'_> {
    fn apply(&mut self, input: SettingInput) {
        let SettingInput { key, step } = input;
        let mut settings = store::in_play(
            &self.ui,
            &self.audio,
            *self.god_mode,
            self.store.decision_model(),
        );
        match key {
            // The campaign keys its own view: the shell's command switches it, as K does.
            SettingKey::Perspective => {
                self.commands.write(ObserverCommand::Perspective);
                return;
            }
            SettingKey::MusicTrack => {
                if step == Step::Back {
                    let count = ObserverAudioSettings::track_count().max(1);
                    self.audio.track = (self.audio.track + count - 1) % count;
                } else {
                    self.audio.next_track();
                }
                return;
            }
            SettingKey::RestoreDefaults => {
                if step == Step::Cycle {
                    let defaults = PlayerSettings::default();
                    store::apply_display_and_sound(defaults, &mut self.ui, &mut self.audio);
                    self.store.set_decision_model(defaults.decision_model);
                    self.set_god_mode(defaults.debug.god_mode);
                    self.dice.clear();
                }
                return;
            }
            // A number is typed: a press only puts the keyboard on the row.
            SettingKey::NextDice => return,
            SettingKey::InterfaceSize => {
                settings.display.ui_scale = match settings.display.ui_scale {
                    InterfaceSize::Automatic => InterfaceSize::Larger,
                    InterfaceSize::Larger => InterfaceSize::Automatic,
                };
            }
            SettingKey::ReducedMotion => {
                settings.display.reduced_motion = !settings.display.reduced_motion;
            }
            SettingKey::MusicVolume => {
                settings.sound.music_volume =
                    step_level(&MUSIC_LEVELS, settings.sound.music_volume, step);
            }
            SettingKey::EffectsVolume => {
                settings.sound.effects_volume =
                    step_level(&EFFECTS_LEVELS, settings.sound.effects_volume, step);
            }
            SettingKey::DecisionModel => {
                let mut model = self.store.decision_model();
                model.enabled = !model.enabled;
                self.store.set_decision_model(model);
                return;
            }
            SettingKey::ModelDevice => {
                let mut model = self.store.decision_model();
                model.device = match model.device {
                    ModelDevice::Cpu => ModelDevice::Gpu,
                    ModelDevice::Gpu => ModelDevice::Cpu,
                };
                self.store.set_decision_model(model);
                return;
            }
            SettingKey::GodMode => {
                self.set_god_mode(match *self.god_mode {
                    GodMode::On => GodMode::Off,
                    GodMode::Off => GodMode::On,
                });
                return;
            }
        }
        store::apply_display_and_sound(settings, &mut self.ui, &mut self.audio);
    }

    /// Sets god mode now, as the launch flag would. Out of god mode an organizer campaign keeps
    /// the organization's earned knowledge, so a full view of one switches back.
    fn set_god_mode(&mut self, next: GodMode) {
        if *self.god_mode == next {
            return;
        }
        *self.god_mode = next;
        if next == GodMode::Off
            && self.session.organizer_enabled
            && *self.view.get() == Perspective::FullObserver
        {
            self.navigate.write(Navigate::SwitchPerspective);
        }
    }
}

/// Applies each request of the frame.
pub(super) fn apply_inputs(mut inputs: MessageReader<SettingInput>, mut targets: SettingTargets) {
    for input in inputs.read() {
        targets.apply(*input);
    }
}

/// Admits the rows to keyboard focus while the settings page is in front.
pub(super) fn sync_focus(
    position: Navigation,
    mut rows: Query<&mut ObserverFocusTarget, With<SettingControl>>,
) {
    let at = position.snapshot();
    let available = observer_ui::settings_page_shows(at) && !at.touring();
    for mut target in &mut rows {
        if target.available != available {
            target.available = available;
        }
    }
}

/// Left and Right change the focused row.
pub(super) fn arrow_keys(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    rows: Query<(&SettingControl, &ObserverFocusTarget)>,
    mut claim: ResMut<ObserverKeyboardClaim>,
    mut inputs: MessageWriter<SettingInput>,
) {
    let Some((control, target)) = focus.get().and_then(|entity| rows.get(entity).ok()) else {
        return;
    };
    if !target.available {
        return;
    }
    for (code, step) in [
        (KeyCode::ArrowLeft, Step::Back),
        (KeyCode::ArrowRight, Step::Forward),
    ] {
        if keys.just_pressed(code) && !claim.claimed(code) {
            claim.claim(code);
            inputs.write(SettingInput {
                key: control.0,
                step,
            });
        }
    }
}

/// Digits typed on the focused dice row make the number of the next new game, and Backspace or Delete takes one off.
pub(super) fn type_dice(
    mut typed: MessageReader<KeyboardInput>,
    focus: Res<InputFocus>,
    rows: Query<(&SettingControl, &ObserverFocusTarget)>,
    mut claim: ResMut<ObserverKeyboardClaim>,
    mut dice: ResMut<NextDice>,
) {
    let focused = focus.get().and_then(|entity| rows.get(entity).ok());
    let here = focused
        .is_some_and(|(control, target)| control.0 == SettingKey::NextDice && target.available);
    for input in typed.read() {
        if !here || input.state != ButtonState::Pressed || claim.claimed(input.key_code) {
            continue;
        }
        let took = match (&input.logical_key, input.key_code) {
            (_, KeyCode::Backspace | KeyCode::Delete) => {
                dice.rub_out();
                true
            }
            (Key::Character(text), _) => dice.type_digits(text),
            _ => false,
        };
        if took {
            claim.claim(input.key_code);
        }
    }
}

/// Enter or Space on a focused row steps it forward.
pub(super) fn keyboard_activate(
    event: On<ObserverKeyboardActivate>,
    rows: Query<(&SettingControl, &ObserverFocusTarget)>,
    mut inputs: MessageWriter<SettingInput>,
) {
    let Ok((control, target)) = rows.get(event.entity) else {
        return;
    };
    if target.available && event.context == target.context {
        inputs.write(SettingInput {
            key: control.0,
            step: Step::Cycle,
        });
    }
}

/// A primary click on a row steps it forward.
pub(super) fn pointer_click(
    event: On<PointerClick>,
    rows: Query<(&SettingControl, &ObserverFocusTarget)>,
    mut inputs: MessageWriter<SettingInput>,
) {
    if event.button != PointerButton::Primary {
        return;
    }
    let Ok((control, target)) = rows.get(event.entity) else {
        return;
    };
    if target.available {
        inputs.write(SettingInput {
            key: control.0,
            step: Step::Cycle,
        });
    }
}

/// Reads the lane status file when the page opens, then about once a second while it shows.
pub(super) fn poll_lane_status(
    time: Res<Time<Real>>,
    position: Navigation,
    store: Res<SettingsStore>,
    mut poll: ResMut<LanePoll>,
    #[cfg(feature = "local-narration")] report: Option<Res<Dispatch>>,
    #[cfg(feature = "local-narration")] mut pending: Local<Option<Task<String>>>,
) {
    if !observer_ui::settings_page_shows(position.snapshot()) {
        if poll.showing {
            poll.showing = false;
        }
        return;
    }
    #[cfg(feature = "local-narration")]
    if let Some(task) = pending.as_mut() {
        if let Some(status) = tasks::block_on(tasks::futures_lite::future::poll_once(task)) {
            poll.narrator = status;
            *pending = None;
        }
    }
    let now = time.elapsed_secs_f64();
    if poll.showing
        && poll
            .read_at
            .is_some_and(|read_at| now - read_at < LANE_POLL_SECONDS)
    {
        return;
    }
    if !matches!(poll.reading, LaneReading::Disabled) {
        poll.reading = store
            .lane_status_path()
            .map_or(LaneReading::Missing, lane_status::read);
    }
    #[cfg(feature = "local-narration")]
    if let Some(status) = dispatch::narration_status(report.as_deref()) {
        *pending = None;
        poll.narrator = status;
    } else if pending.is_none() {
        *pending = Some(IoTaskPool::get().spawn(async { crate::local_narrator::progress() }));
    }
    poll.read_at = Some(now);
    poll.showing = true;
}

/// What the page's texts read.
#[derive(SystemParam)]
pub(super) struct PageSources<'w> {
    ui: Res<'w, ObserverUiState>,
    audio: Res<'w, ObserverAudioSettings>,
    store: Res<'w, SettingsStore>,
    dice: Res<'w, NextDice>,
    poll: Res<'w, LanePoll>,
    position: Navigation<'w>,
}

type ValueTexts<'w, 's> = Query<'w, 's, (&'static SettingValueOf, &'static mut Text)>;
type StatusTexts<'w, 's> =
    Query<'w, 's, (&'static LaneStatusLine, &'static mut Text), Without<SettingValueOf>>;
type NoticeTexts<'w, 's> = Query<
    'w,
    's,
    (&'static mut Text, &'static mut Node),
    (
        With<SettingsNotice>,
        Without<SettingValueOf>,
        Without<LaneStatusLine>,
    ),
>;

/// Writes each value, the status line and the notice, and paints the hovered row.
pub(super) fn paint(
    sources: PageSources,
    mut values: ValueTexts,
    mut statuses: StatusTexts,
    mut notices: NoticeTexts,
    mut rows: Query<(&Hovered, &mut BackgroundColor), With<SettingControl>>,
) {
    let settings = store::in_play(
        &sources.ui,
        &sources.audio,
        sources.position.god_mode(),
        sources.store.decision_model(),
    );
    let facts = PageFacts {
        perspective: sources.position.perspective(),
        settings,
        track_title: sources.audio.track_title(),
        track: sources.audio.track,
        dice: *sources.dice,
    };
    for (key, mut text) in &mut values {
        text.set_if_neq(Text::new(value_text(key.0, &facts)));
    }
    let status = lane_status::status_line(settings.decision_model, &sources.poll.reading);
    for (line, mut text) in &mut statuses {
        let reading = match line {
            LaneStatusLine::City => &status,
            #[cfg(feature = "local-narration")]
            LaneStatusLine::Narrator => &sources.poll.narrator,
        };
        text.set_if_neq(Text::new(reading.clone()));
    }
    let notice = sources.store.notice();
    for (mut text, mut node) in &mut notices {
        text.set_if_neq(Text::new(notice.unwrap_or_default()));
        let display = if notice.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (hovered, mut background) in &mut rows {
        background.set_if_neq(BackgroundColor(if hovered.get() {
            theme::GRAY.with_alpha(0.25)
        } else {
            theme::PANEL
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::{NextDice, PageFacts, SettingKey, Step, EFFECTS_LEVELS, MUSIC_LEVELS};
    use crate::navigation::{GodMode, Perspective};
    use crate::settings::file::{InterfaceSize, ModelDevice, Percent, PlayerSettings};

    #[test]
    fn a_volume_steps_through_its_levels_and_stops_or_wraps_at_the_ends() {
        let level = |levels: &[u8], at: u8, step| {
            super::step_level(levels, Percent::new_clamped(at), step).get()
        };
        assert_eq!(level(&MUSIC_LEVELS, 25, Step::Forward), 50);
        assert_eq!(level(&MUSIC_LEVELS, 25, Step::Back), 0);
        assert_eq!(
            level(&MUSIC_LEVELS, 0, Step::Back),
            0,
            "Left stops at muted"
        );
        assert_eq!(
            level(&MUSIC_LEVELS, 100, Step::Forward),
            100,
            "Right stops at full"
        );
        assert_eq!(
            level(&MUSIC_LEVELS, 100, Step::Cycle),
            0,
            "Enter goes round"
        );
        assert_eq!(
            level(&MUSIC_LEVELS, 30, Step::Back),
            25,
            "an odd value lands on a level"
        );
        assert_eq!(level(&EFFECTS_LEVELS, 40, Step::Cycle), 75);
        assert_eq!(level(&EFFECTS_LEVELS, 75, Step::Cycle), 0);
        assert_eq!(level(&EFFECTS_LEVELS, 0, Step::Cycle), 40);
    }

    #[test]
    fn each_row_names_its_value_in_words() {
        let mut settings = PlayerSettings::default();
        let facts = |settings| PageFacts {
            perspective: Perspective::PlayerKnowledge,
            settings,
            track_title: "Ashes",
            track: 1,
            dice: NextDice::default(),
        };
        let shown = |key, settings| super::value_text(key, &facts(settings));
        assert_eq!(shown(SettingKey::InterfaceSize, settings), "Automatic");
        assert_eq!(shown(SettingKey::MusicVolume, settings), "25%");
        assert_eq!(shown(SettingKey::EffectsVolume, settings), "40%");
        assert_eq!(shown(SettingKey::DecisionModel, settings), "On");
        assert_eq!(shown(SettingKey::ModelDevice, settings), "GPU");
        assert_eq!(shown(SettingKey::GodMode, settings), "On");
        assert_eq!(shown(SettingKey::Perspective, settings), "PLAYER KNOWLEDGE");
        assert!(shown(SettingKey::MusicTrack, settings).starts_with("Ashes (2/"));
        settings.display.ui_scale = InterfaceSize::Larger;
        settings.display.reduced_motion = true;
        settings.sound.music_volume = Percent::new_clamped(0);
        settings.decision_model.enabled = false;
        settings.decision_model.device = ModelDevice::Cpu;
        settings.debug.god_mode = GodMode::Off;
        assert_eq!(shown(SettingKey::InterfaceSize, settings), "Larger (115%)");
        assert_eq!(shown(SettingKey::ReducedMotion, settings), "On");
        assert_eq!(shown(SettingKey::MusicVolume, settings), "Muted");
        assert_eq!(shown(SettingKey::DecisionModel, settings), "Off");
        assert_eq!(shown(SettingKey::ModelDevice, settings), "CPU");
        assert_eq!(shown(SettingKey::GodMode, settings), "Off");
    }
}
