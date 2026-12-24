//! Leaf implementation for the parent module; public paths stay on the parent.

use babylon_interface::kit::{CardCue, Gait};
use bevy::asset::io::embedded::EmbeddedAssetRegistry;

use bevy::audio::{AudioSinkPlayback, Volume};

use bevy::prelude::*;

use std::path::{Path, PathBuf};

use super::catalog::{DEFAULT_TRACK_INDEX, MUSIC_TRACKS, TITLE_TRACK_INDEX};

use crate::map::SelectedCounty;

use crate::observer::{ObserverSession, SessionPhase};

use crate::observer_io::ObserverSet;

use crate::navigation::{Navigation, Screen};

use crate::observer_ui::ObserverCommand;
use crate::organizer::ui::OrganizerFeedback;

// +3 dB. The Purge's decoded -6.19 dBTP peak leaves headroom at full volume.
pub(crate) const TITLE_GAIN: f32 = 1.412_537_6;

#[derive(Resource)]
pub struct ObserverAudioSettings {
    pub music_volume: f32,
    pub effects_volume: f32,
    pub track: usize,
}

impl Default for ObserverAudioSettings {
    fn default() -> Self {
        Self {
            music_volume: 0.25,
            effects_volume: 0.4,
            track: DEFAULT_TRACK_INDEX,
        }
    }
}

impl ObserverAudioSettings {
    /// Advance through the authored soundtrack independently of campaign state.
    pub fn next_track(&mut self) {
        self.track = (self.track + 1) % MUSIC_TRACKS.len();
    }

    /// Goes to the recording of this title. A title the soundtrack lacks changes nothing.
    pub(crate) fn choose(&mut self, title: &str) {
        if let Some(track) = MUSIC_TRACKS.iter().position(|track| track.title == title) {
            self.track = track;
        }
    }

    #[must_use]
    pub fn track_title(&self) -> &'static str {
        MUSIC_TRACKS
            .get(self.track)
            .map_or("Unavailable", |track| track.title)
    }

    #[must_use]
    pub const fn track_count() -> usize {
        MUSIC_TRACKS.len()
    }
}

#[derive(Resource)]
pub(crate) struct AudioBank {
    select: Handle<AudioSource>,
    tab: Handle<AudioSource>,
    open: Handle<AudioSource>,
    back: Handle<AudioSource>,
    tick: Handle<AudioSource>,
    fault: Handle<AudioSource>,
    production: Handle<AudioSource>,
    landed: Handle<AudioSource>,
    lifted: Handle<AudioSource>,
    fed: Handle<AudioSource>,
    stamped: Handle<AudioSource>,
}

#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MusicDeck {
    Title,
    Gameplay(usize),
}

#[derive(Component)]
pub(crate) struct ProductionFanfare;

#[derive(Component)]
pub(crate) struct EffectLifetime(Timer);

pub(crate) fn desired_deck(screen: Screen, settings: &ObserverAudioSettings) -> Option<MusicDeck> {
    match screen {
        Screen::Warning | Screen::Intro => None,
        Screen::Title => Some(MusicDeck::Title),
        Screen::InGame => Some(MusicDeck::Gameplay(settings.track)),
    }
}

pub(crate) fn start_music(commands: &mut Commands, server: &AssetServer, deck: MusicDeck) {
    let index = match deck {
        MusicDeck::Title => TITLE_TRACK_INDEX,
        MusicDeck::Gameplay(index) => index,
    };
    let Some(track) = MUSIC_TRACKS.get(index) else {
        error!(
            track = index,
            "Music selection is outside the embedded soundtrack"
        );
        return;
    };
    commands.spawn((
        AudioPlayer::new(server.load(format!("embedded://{}", track.path))),
        PlaybackSettings {
            volume: Volume::SILENT,
            ..match deck {
                MusicDeck::Title => PlaybackSettings::LOOP,
                MusicDeck::Gameplay(_) => PlaybackSettings::ONCE,
            }
        },
        deck,
    ));
}

pub(crate) fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    settings: Res<ObserverAudioSettings>,
    position: Navigation,
) {
    if let Some(deck) = desired_deck(position.screen(), &settings) {
        start_music(&mut commands, &server, deck);
    }
    commands.insert_resource(AudioBank {
        select: server.load("embedded://sfx/ui/ui_select.ogg"),
        tab: server.load("embedded://sfx/ui/ui_tab.ogg"),
        open: server.load("embedded://sfx/ui/ui_open.ogg"),
        back: server.load("embedded://sfx/ui/ui_back.ogg"),
        tick: server.load("embedded://sfx/state/tick_advance.ogg"),
        fault: server.load("embedded://sfx/state/state_fault.ogg"),
        production: server.load("embedded://sfx/stinger/production_fanfare.ogg"),
        landed: server.load("embedded://cards/landed.ogg"),
        lifted: server.load("embedded://cards/lifted.ogg"),
        fed: server.load("embedded://cards/fed.ogg"),
        stamped: server.load("embedded://cards/stamped.ogg"),
    });
}

pub(crate) fn effect(
    commands: &mut Commands,
    source: Handle<AudioSource>,
    volume: f32,
) -> Option<Entity> {
    if volume <= 0.0 {
        return None;
    }
    Some(
        commands
            .spawn((
                AudioPlayer::new(source),
                PlaybackSettings {
                    volume: Volume::Linear(volume),
                    ..PlaybackSettings::DESPAWN
                },
                EffectLifetime(Timer::from_seconds(8.0, TimerMode::Once)),
            ))
            .id(),
    )
}

pub(crate) fn opening_fanfare(
    mut commands: Commands,
    position: Navigation,
    bank: Res<AudioBank>,
    settings: Res<ObserverAudioSettings>,
    playing: Query<(Entity, Option<&AudioSink>), With<ProductionFanfare>>,
    mut previous: Local<Option<Screen>>,
) {
    let screen = position.screen();
    if *previous == Some(screen) {
        return;
    }
    *previous = Some(screen);
    for (entity, sink) in &playing {
        if let Some(sink) = sink {
            sink.stop();
        }
        commands.entity(entity).despawn();
    }
    if screen == Screen::Intro {
        if let Some(entity) = effect(
            &mut commands,
            bank.production.clone(),
            settings.effects_volume,
        ) {
            commands.entity(entity).insert((
                ProductionFanfare,
                EffectLifetime(Timer::from_seconds(9.0, TimerMode::Once)),
            ));
        }
    }
}

pub(crate) fn feedback(
    mut commands: Commands,
    mut input: MessageReader<ObserverCommand>,
    bank: Res<AudioBank>,
    settings: Res<ObserverAudioSettings>,
    state: Res<ObserverSession>,
    selection: Res<SelectedCounty>,
    mut last: Local<Option<(u64, SessionPhase, Option<usize>)>>,
) {
    let mut cue = None;
    for input in input.read() {
        cue = Some(match input {
            ObserverCommand::Lens(_)
            | ObserverCommand::MaterialLens(_)
            | ObserverCommand::CycleGood(_)
            | ObserverCommand::Perspective => bank.tab.clone(),
            ObserverCommand::Archive | ObserverCommand::Menu => bank.open.clone(),
            ObserverCommand::PreviousPeriod | ObserverCommand::Live => bank.back.clone(),
            _ => bank.select.clone(),
        });
    }
    if let Some((tick, phase, selected)) = *last {
        if selection.0 != selected {
            cue = Some(bank.select.clone());
        }
        if state.durable_tick > tick {
            cue = Some(bank.tick.clone());
        }
        if state.phase == SessionPhase::Failed && phase != SessionPhase::Failed {
            cue = Some(bank.fault.clone());
        }
    }
    *last = Some((state.durable_tick, state.phase, selection.0));
    if let Some(cue) = cue {
        let _ = effect(&mut commands, cue, settings.effects_volume);
    }
}

fn organizer_feedback(
    event: On<OrganizerFeedback>,
    mut commands: Commands,
    settings: Res<ObserverAudioSettings>,
    bank: Res<AudioBank>,
) {
    let cue = match *event {
        OrganizerFeedback::Select => &bank.select,
        OrganizerFeedback::Open => &bank.open,
        OrganizerFeedback::Back => &bank.back,
    };
    let _ = effect(&mut commands, cue.clone(), settings.effects_volume);
}

/// A turn is over, where no campaign says so.
#[derive(Clone, Copy, Debug, Event)]
pub(crate) struct TurnOver;

fn turn_feedback(
    _: On<TurnOver>,
    mut commands: Commands,
    settings: Res<ObserverAudioSettings>,
    bank: Res<AudioBank>,
) {
    let _ = effect(&mut commands, bank.tick.clone(), settings.effects_volume);
}

/// How long after a card another one that does the same is heard as the same sound, in seconds.
const TOGETHER: f32 = 0.045;

/// A card is heard: ours lands on wood, the State's is fed by a machine, a stamp comes down.
///
/// Cards that land together are heard as one. Six recordings on top of each other are too loud
/// for a speaker, and a slow frame can land a whole hand at once.
fn card_feedback(
    event: On<CardCue>,
    mut commands: Commands,
    settings: Res<ObserverAudioSettings>,
    bank: Res<AudioBank>,
    time: Res<Time<Real>>,
    mut last: Local<Option<(CardCue, f32)>>,
) {
    let now = time.elapsed_secs();
    if last.is_some_and(|(cue, at)| cue == *event && now - at < TOGETHER) {
        return;
    }
    *last = Some((*event, now));
    let cue = match *event {
        CardCue::Landed(Gait::Thrown) => &bank.landed,
        CardCue::Landed(Gait::Fed) => &bank.fed,
        CardCue::Landed(Gait::Stamped) => &bank.stamped,
        CardCue::Lifted => &bank.lifted,
    };
    let _ = effect(&mut commands, cue.clone(), settings.effects_volume);
}

pub(crate) fn mix(
    time: Res<Time>,
    mut settings: ResMut<ObserverAudioSettings>,
    position: Navigation,
    mut decks: Query<(Entity, &MusicDeck, Option<&mut AudioSink>)>,
    mut effects: Query<(Entity, &mut EffectLifetime)>,
    server: Res<AssetServer>,
    mut commands: Commands,
) {
    let mut desired = desired_deck(position.screen(), &settings);
    let mut active = false;
    for (entity, playing, sink) in &mut decks {
        let finished = matches!(playing, MusicDeck::Gameplay(_))
            && sink.as_ref().is_some_and(|sink| sink.empty());
        if Some(*playing) != desired || finished || active {
            // A manual Next wins if the old recording finishes in the same frame.
            if finished && Some(*playing) == desired {
                settings.next_track();
                desired = desired_deck(position.screen(), &settings);
            }
            if let Some(sink) = sink {
                sink.stop();
            }
            commands.entity(entity).despawn();
        } else {
            active = true;
            if let Some(mut sink) = sink {
                let target = settings.music_volume
                    * if *playing == MusicDeck::Title {
                        TITLE_GAIN
                    } else {
                        1.0
                    };
                let current = sink.volume().to_linear();
                let step = time.delta_secs() * 0.35;
                let volume = if current < target {
                    (current + step).min(target)
                } else {
                    (current - step).max(target)
                };
                sink.set_volume(Volume::Linear(volume));
            }
        }
    }
    if !active {
        if let Some(deck) = desired {
            start_music(&mut commands, &server, deck);
        }
    }
    for (entity, mut ttl) in &mut effects {
        ttl.0.tick(time.delta());
        if ttl.0.is_finished() {
            commands.entity(entity).despawn();
        }
    }
}

pub(crate) fn register_audio(registry: &EmbeddedAssetRegistry, name: &str, bytes: &'static [u8]) {
    registry.insert_asset(
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../assets")).join(name),
        Path::new(name),
        bytes,
    );
}

/// Whether a campaign is on screen. A window with none has no session to answer.
fn a_campaign_plays(position: Navigation, session: Option<Res<ObserverSession>>) -> bool {
    position.screen() == Screen::InGame && session.is_some()
}

pub struct ObserverAudioPlugin;

impl Plugin for ObserverAudioPlugin {
    fn build(&self, app: &mut App) {
        let registry = app.world().resource::<EmbeddedAssetRegistry>();
        for track in MUSIC_TRACKS {
            register_audio(registry, track.path, track.bytes);
        }
        for (name, bytes) in [
            (
                "sfx/ui/ui_select.ogg",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/sfx/ui/ui_select.ogg"
                )) as &[u8],
            ),
            (
                "sfx/ui/ui_tab.ogg",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/sfx/ui/ui_tab.ogg"
                )) as &[u8],
            ),
            (
                "sfx/ui/ui_open.ogg",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/sfx/ui/ui_open.ogg"
                )) as &[u8],
            ),
            (
                "sfx/ui/ui_back.ogg",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/sfx/ui/ui_back.ogg"
                )) as &[u8],
            ),
            (
                "sfx/state/tick_advance.ogg",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/sfx/state/tick_advance.ogg"
                )) as &[u8],
            ),
            (
                "sfx/state/state_fault.ogg",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/sfx/state/state_fault.ogg"
                )) as &[u8],
            ),
            (
                "sfx/stinger/production_fanfare.ogg",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/sfx/stinger/production_fanfare.ogg"
                )) as &[u8],
            ),
            (
                "cards/landed.ogg",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/cards/landed.ogg"
                )) as &[u8],
            ),
            (
                "cards/lifted.ogg",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/cards/lifted.ogg"
                )) as &[u8],
            ),
            (
                "cards/fed.ogg",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/cards/fed.ogg"
                )) as &[u8],
            ),
            (
                "cards/stamped.ogg",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/cards/stamped.ogg"
                )) as &[u8],
            ),
        ] {
            register_audio(registry, name, bytes);
        }
        app.add_observer(turn_feedback)
            .add_observer(organizer_feedback)
            .add_observer(card_feedback)
            .init_resource::<ObserverAudioSettings>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (opening_fanfare, feedback.run_if(a_campaign_plays), mix)
                    .chain()
                    .after(ObserverSet::Install),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::{
        support, Launch, NavigationPlugin, NavigationSnapshot as At, PopoverKind, TitleMenu,
    };
    use babylon_persistence::identity::CampaignId;
    use bevy::asset::{AssetApp, AssetPlugin};
    use bevy::audio::PlaybackMode;
    use bevy::ecs::system::RunSystemOnce;
    use rodio::source::SineWave;
    use rodio::Player;
    use rodio::Source;
    use std::time::Duration;
    use uuid::Uuid;

    fn music_app() -> App {
        music_app_at(At::in_game())
    }

    fn music_app_at(position: At) -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            crate::test_support::HeadlessVisibilityPlugin,
            NavigationPlugin,
        ))
        .init_asset::<AudioSource>()
        .init_resource::<ObserverAudioSettings>()
        .add_systems(Startup, setup)
        .add_systems(Update, (opening_fanfare, mix).chain());
        app.finish();
        app.cleanup();
        support::place_at(&mut app, position);
        app.update();
        app
    }

    #[test]
    fn cards_that_land_together_are_heard_once_and_the_next_one_again() {
        let mut app = music_app();
        app.add_observer(card_feedback);
        let heard = |app: &mut App| {
            let world = app.world_mut();
            world.flush();
            world.query::<&EffectLifetime>().iter(world).count()
        };
        let landed = CardCue::Landed(Gait::Thrown);
        for _ in 0..6 {
            app.world_mut().trigger(landed);
        }
        assert_eq!(heard(&mut app), 1);
        app.world_mut().trigger(CardCue::Landed(Gait::Fed));
        assert_eq!(heard(&mut app), 2, "another sound is its own");
        let later = Duration::from_secs_f32(TOGETHER * 2.0);
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(later);
        app.world_mut().trigger(landed);
        assert_eq!(heard(&mut app), 3);
    }

    #[test]
    fn music_starts_only_one_finite_track() {
        let mut app = music_app();
        let mut decks = app
            .world_mut()
            .query::<(&MusicDeck, &PlaybackSettings, &AudioPlayer)>();
        let (deck, settings, player) = decks.single(app.world()).expect("one music decoder");
        assert_eq!(*deck, MusicDeck::Gameplay(0));
        assert!(matches!(settings.mode, PlaybackMode::Once));
        assert_eq!(
            player
                .0
                .path()
                .expect("the fixture call `path` succeeds for the authored inputs")
                .path(),
            Path::new("music/ambient/01_history_breathing.ogg")
        );
    }

    #[test]
    fn music_completion_advances_once_and_replaces_the_finished_deck() {
        let mut app = music_app();
        let mut decks = app.world_mut().query::<(Entity, &MusicDeck)>();
        let finished = decks
            .iter(app.world())
            .find_map(|(entity, deck)| (*deck == MusicDeck::Gameplay(0)).then_some(entity))
            .expect("the fixture yields the searched value");
        let (sink, _samples) = Player::new();
        app.world_mut()
            .entity_mut(finished)
            .insert(AudioSink::new(sink));
        app.update();
        assert_eq!(app.world().resource::<ObserverAudioSettings>().track, 1);
        let (next, deck) = decks.single(app.world()).expect("one replacement decoder");
        assert_eq!(*deck, MusicDeck::Gameplay(1));
        assert_ne!(next, finished);
        assert!(!app.world().entities().contains(finished));
        app.update();
        assert_eq!(app.world().resource::<ObserverAudioSettings>().track, 1);
        assert_eq!(
            decks
                .single(app.world())
                .expect("the fixture holds exactly one matching row")
                .0,
            next
        );
        // Next while muted wins over completion observed in the same frame.
        {
            let mut settings = app.world_mut().resource_mut::<ObserverAudioSettings>();
            settings.track = 2;
            settings.music_volume = 0.0;
        }
        let (sink, _next_samples) = Player::new();
        app.world_mut()
            .entity_mut(next)
            .insert(AudioSink::new(sink));
        app.update();
        assert_eq!(app.world().resource::<ObserverAudioSettings>().track, 2);
        assert_eq!(
            *decks
                .single(app.world())
                .expect("the fixture holds exactly one matching row")
                .1,
            MusicDeck::Gameplay(2)
        );
        assert!(!app.world().entities().contains(next));
    }

    #[test]
    fn music_mute_and_restore_keep_the_current_recording() {
        let mut app = music_app();
        let mut decks = app.world_mut().query_filtered::<Entity, With<MusicDeck>>();
        let playing = decks.single(app.world()).expect("one current recording");
        let (sink, _samples) = Player::new();
        sink.append(SineWave::new(440.0).take_duration(Duration::from_secs(60)));
        app.world_mut()
            .entity_mut(playing)
            .insert(AudioSink::new(sink));
        for volume in [0.0_f32, 0.5] {
            app.world_mut()
                .resource_mut::<ObserverAudioSettings>()
                .music_volume = volume;
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs(4));
            app.world_mut()
                .run_system_once(mix)
                .expect("the Bevy system completes one run");
            assert_eq!(
                app.world()
                    .get::<AudioSink>(playing)
                    .expect("the fixture world holds the addressed component")
                    .volume()
                    .to_linear()
                    .to_bits(),
                volume.to_bits()
            );
            assert_eq!(
                decks
                    .single(app.world())
                    .expect("the fixture holds exactly one matching row"),
                playing
            );
            assert_eq!(app.world().resource::<ObserverAudioSettings>().track, 0);
        }
    }

    #[test]
    fn title_theme_boost_reaches_the_sink_and_mute_remains_silent() {
        let mut app = music_app_at(At::title_home());
        let playing = app
            .world_mut()
            .query_filtered::<Entity, With<MusicDeck>>()
            .single(app.world())
            .expect("the fixture holds exactly one matching row");
        let (sink, _samples) = Player::new();
        app.world_mut()
            .entity_mut(playing)
            .insert(AudioSink::new(sink));
        app.world_mut()
            .resource_mut::<ObserverAudioSettings>()
            .music_volume = 1.0;
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(8));
        app.world_mut()
            .run_system_once(mix)
            .expect("the Bevy system completes one run");
        let volume = app
            .world()
            .get::<AudioSink>(playing)
            .expect("the fixture world holds the addressed component")
            .volume()
            .to_linear();
        assert!((20.0 * volume.log10() - 3.0).abs() < 0.001);
        app.world_mut()
            .resource_mut::<ObserverAudioSettings>()
            .music_volume = 0.0;
        app.world_mut()
            .run_system_once(mix)
            .expect("the Bevy system completes one run");
        assert_eq!(
            app.world()
                .get::<AudioSink>(playing)
                .expect("the fixture world holds the addressed component")
                .volume()
                .to_linear()
                .to_bits(),
            0.0_f32.to_bits()
        );
    }

    #[test]
    fn title_loops_the_purge_then_game_starts_the_unchanged_playlist() {
        let mut app = music_app_at(At::warning());
        let mut decks = app
            .world_mut()
            .query::<(Entity, &MusicDeck, &PlaybackSettings, &AudioPlayer)>();
        assert_eq!(decks.iter(app.world()).count(), 0);
        support::put_at(&mut app, At::title_home());
        app.update();
        let (title, deck, settings, player) = decks.single(app.world()).expect("title music");
        assert_eq!(*deck, MusicDeck::Title);
        assert!(matches!(settings.mode, PlaybackMode::Loop));
        assert_eq!(
            player
                .0
                .path()
                .expect("the fixture call `path` succeeds for the authored inputs")
                .path(),
            Path::new("music/fascist/05_the_purge.ogg")
        );
        let (sink, _samples) = Player::new();
        app.world_mut()
            .entity_mut(title)
            .insert(AudioSink::new(sink));
        app.update();
        assert_eq!(
            decks
                .single(app.world())
                .expect("the fixture holds exactly one matching row")
                .0,
            title
        );
        assert_eq!(
            app.world().resource::<ObserverAudioSettings>().track,
            DEFAULT_TRACK_INDEX
        );
        support::put_at(&mut app, At::in_game());
        app.update();
        let (game, deck, settings, player) = decks.single(app.world()).expect("game music");
        assert_ne!(game, title);
        assert_eq!(*deck, MusicDeck::Gameplay(DEFAULT_TRACK_INDEX));
        assert!(matches!(settings.mode, PlaybackMode::Once));
        assert_eq!(
            player
                .0
                .path()
                .expect("the fixture call `path` succeeds for the authored inputs")
                .path(),
            Path::new("music/ambient/01_history_breathing.ogg")
        );
        assert!(!app.world().entities().contains(title));
    }

    #[test]
    fn production_plays_one_fanfare_and_skip_stops_it_without_music_overlap() {
        let mut app = music_app_at(At::warning());
        support::put_at(&mut app, At::intro());
        app.update();
        let mut fanfares = app
            .world_mut()
            .query_filtered::<(Entity, &PlaybackSettings), With<ProductionFanfare>>();
        let (fanfare, settings) = fanfares.single(app.world()).expect("one production cue");
        assert_eq!(
            settings.volume.to_linear().to_bits(),
            ObserverAudioSettings::default().effects_volume.to_bits()
        );
        let mut decks = app.world_mut().query_filtered::<Entity, With<MusicDeck>>();
        assert_eq!(decks.iter(app.world()).count(), 0);
        app.update();
        assert_eq!(
            fanfares
                .single(app.world())
                .expect("the fixture holds exactly one matching row")
                .0,
            fanfare
        );
        support::put_at(&mut app, At::title_home());
        app.update();
        assert_eq!(fanfares.iter(app.world()).count(), 0);
        assert!(!app.world().entities().contains(fanfare));
        assert_eq!(decks.iter(app.world()).count(), 1);
    }

    #[test]
    fn production_respects_effects_mute_and_does_not_retrigger_on_unmute() {
        let mut app = music_app_at(At::warning());
        app.world_mut()
            .resource_mut::<ObserverAudioSettings>()
            .effects_volume = 0.0;
        support::put_at(&mut app, At::intro());
        app.update();
        let mut fanfares = app
            .world_mut()
            .query_filtered::<Entity, With<ProductionFanfare>>();
        assert_eq!(fanfares.iter(app.world()).count(), 0);
        app.world_mut()
            .resource_mut::<ObserverAudioSettings>()
            .effects_volume = 0.5;
        app.update();
        assert_eq!(fanfares.iter(app.world()).count(), 0);
    }

    /// One position, with what the audio does there, written by hand: the deck the mix wants,
    /// whether the production fanfare plays, and whether a command makes a cue.
    struct Row {
        label: &'static str,
        at: At,
        deck: Option<MusicDeck>,
        fanfare: bool,
        cue: bool,
    }

    fn rows() -> Vec<Row> {
        let title = |label, page, launch| Row {
            label,
            at: At::title(page, launch),
            deck: Some(MusicDeck::Title),
            fanfare: false,
            cue: false,
        };
        let game = |label, at| Row {
            label,
            at,
            deck: Some(MusicDeck::Gameplay(DEFAULT_TRACK_INDEX)),
            fanfare: false,
            cue: true,
        };
        vec![
            Row {
                label: "warning",
                at: At::warning(),
                deck: None,
                fanfare: false,
                cue: false,
            },
            Row {
                label: "intro",
                at: At::intro(),
                deck: None,
                fanfare: true,
                cue: false,
            },
            title("title home", TitleMenu::Home, Launch::Idle),
            title("title saved games", TitleMenu::SavedGames, Launch::Idle),
            title("title campaigns", TitleMenu::Campaigns, Launch::Idle),
            title("title settings", TitleMenu::Settings, Launch::Idle),
            title("title comparison", TitleMenu::Comparison, Launch::Idle),
            title("launching home", TitleMenu::Home, Launch::Pending),
            title(
                "launching saved games",
                TitleMenu::SavedGames,
                Launch::Pending,
            ),
            title("launching campaigns", TitleMenu::Campaigns, Launch::Pending),
            title("launching settings", TitleMenu::Settings, Launch::Pending),
            title(
                "launching comparison",
                TitleMenu::Comparison,
                Launch::Pending,
            ),
            game("live game", At::in_game()),
            game(
                "time popover",
                At::in_game_with_popover(PopoverKind::TimeControls),
            ),
            game(
                "lens popover",
                At::in_game_with_popover(PopoverKind::LensPicker),
            ),
            game("interface tour", At::interface_tour()),
            game("pause menu", At::pause_menu()),
            game("game settings", At::game_settings()),
        ]
    }

    #[test]
    fn the_hand_written_table_names_every_position_once() {
        let rows = rows();
        let positions = support::positions();
        assert_eq!(rows.len(), positions.len());
        for position in positions {
            assert_eq!(rows.iter().filter(|row| row.at == position).count(), 1);
        }
    }

    #[test]
    fn the_mix_wants_the_deck_of_the_screen_at_every_position() {
        for row in rows() {
            let mut app = music_app_at(row.at);
            let decks: Vec<MusicDeck> = app
                .world_mut()
                .query::<&MusicDeck>()
                .iter(app.world())
                .copied()
                .collect();
            assert_eq!(
                decks,
                row.deck.into_iter().collect::<Vec<_>>(),
                "{}",
                row.label
            );
        }
    }

    #[test]
    fn the_fanfare_plays_on_entering_the_introduction_only() {
        for row in rows() {
            let mut app = music_app_at(At::warning());
            support::put_at(&mut app, row.at);
            app.update();
            let fanfares = app
                .world_mut()
                .query_filtered::<Entity, With<ProductionFanfare>>()
                .iter(app.world())
                .count();
            assert_eq!(fanfares, usize::from(row.fanfare), "{}", row.label);
        }
    }

    #[test]
    fn a_command_makes_a_cue_only_in_a_game() {
        for row in rows() {
            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                AssetPlugin::default(),
                NavigationPlugin,
                ObserverAudioPlugin,
            ))
            .init_asset::<AudioSource>()
            .add_message::<ObserverCommand>()
            .init_resource::<SelectedCounty>()
            .insert_resource(ObserverSession::new(CampaignId::from_uuid(Uuid::nil())));
            app.finish();
            app.cleanup();
            support::place_at(&mut app, row.at);
            app.update();
            app.world_mut().write_message(ObserverCommand::Perspective);
            app.update();
            let cues = app
                .world_mut()
                .query_filtered::<Entity, With<EffectLifetime>>()
                .iter(app.world())
                .filter(|entity| app.world().get::<ProductionFanfare>(*entity).is_none())
                .count();
            assert_eq!(cues, usize::from(row.cue), "{}", row.label);
        }
    }
}
