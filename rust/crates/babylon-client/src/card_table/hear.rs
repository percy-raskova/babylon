//! What the table sounds like, with the recordings the game already has.
//!
//! A card of ours lands on wood, the State's step is fed by a machine, and the fascists' comes
//! down as a stamp does. The music follows who pulls hardest over the whole board, and turns to
//! the crisis once it can break.

use babylon_card_table::{Board, EventKind, Mover};
use babylon_interface::kit::{CardCue, Gait};
use bevy::prelude::*;

use super::ground;
use super::play::Table;
use super::TableSet;
use crate::classes::standing::WellKind;
use crate::observer_audio::{ObserverAudioPlugin, ObserverAudioSettings, TurnOver};
use crate::organizer::ui::OrganizerFeedback;

/// The track of the board: whose it is now.
fn track(board: &Board, breaks: bool) -> &'static str {
    if breaks {
        return "Economic Crisis";
    }
    let pull = |kind| ground::whole_pull(board, kind);
    let (us, order, fash) = (
        pull(WellKind::Movement),
        pull(WellKind::GoingAlong),
        pull(WellKind::Fascism),
    );
    if us > order && us > fash {
        "Solidarity Rising"
    } else if fash > order {
        "The Rally"
    } else {
        "Superwage"
    }
}

/// Changes the music at the start of a turn, never in the middle of one.
fn play_the_board(
    table: Res<Table>,
    mut settings: ResMut<ObserverAudioSettings>,
    mut heard: Local<Option<(String, u8)>>,
) {
    let now = (table.game.seed().to_owned(), table.game.turn);
    if table.plays_back() || heard.as_ref() == Some(&now) {
        return;
    }
    let breaks = table.game.turn >= table.game.numbers.break_from;
    settings.choose(track(&table.board, breaks));
    *heard = Some(now);
}

/// Sounds what is on show, once.
fn sound_what_happened(mut commands: Commands, table: Res<Table>, mut heard: Local<u64>) {
    if *heard == table.laid {
        return;
    }
    *heard = table.laid;
    if table.game.reward.is_some() && !table.plays_back() {
        commands.trigger(OrganizerFeedback::Open);
    }
    let Some(event) = table.fresh() else {
        return;
    };
    match (event.kind, event.mover) {
        (EventKind::Turn, _) => commands.trigger(TurnOver),
        (_, Mover::Us) => commands.trigger(CardCue::Landed(Gait::Thrown)),
        (_, Mover::Order) => commands.trigger(CardCue::Landed(Gait::Fed)),
        (_, Mover::Fash | Mover::Turn) => commands.trigger(CardCue::Landed(Gait::Stamped)),
    }
}

/// M stops the music and starts it again.
fn mute(
    keys: Res<ButtonInput<KeyCode>>,
    mut settings: ResMut<ObserverAudioSettings>,
    mut was: Local<Option<f32>>,
) {
    if keys.just_pressed(KeyCode::KeyM) {
        settings.music_volume = was.take().unwrap_or_else(|| {
            *was = Some(settings.music_volume);
            0.0
        });
    }
}

pub(super) fn install(app: &mut App) {
    if app.world().contains_resource::<Assets<AudioSource>>() {
        app.add_plugins(ObserverAudioPlugin)
            .add_systems(Update, mute.in_set(TableSet::Ask))
            .add_systems(
                Update,
                (play_the_board, sound_what_happened).in_set(TableSet::Lay),
            );
    }
}

#[cfg(test)]
mod tests {
    use babylon_card_table::{Game, Setup};

    use super::track;
    use crate::observer_audio::ObserverAudioSettings;

    #[test]
    fn every_board_has_a_recording_the_game_holds() {
        let board = Game::new("music", &Setup::default()).board;
        let mut settings = ObserverAudioSettings::default();
        for title in [
            track(&board, false),
            track(&board, true),
            "Solidarity Rising",
            "The Rally",
        ] {
            settings.choose(title);
            assert_eq!(settings.track_title(), title);
        }
    }
}
