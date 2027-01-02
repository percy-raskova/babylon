//! The saved games as a list: a row for each, with what the game is, how far it got and when we last
//! planned in it.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use babylon_interface::kit::card_table;
use babylon_interface::theme::ColorToken;
use babylon_persistence::michigan_content::MichiganContentPreset;
use babylon_persistence::michigan_material::MichiganDeliveryPreset;
use babylon_persistence::observer_reader::CampaignSummary;
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::prelude::*;

use super::state::{self, BrowserButton, CampaignBrowserCommand, CampaignBrowserState};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::observer_focus::ObserverFocusTarget;
use crate::observer_theme as theme;
use crate::ui;

/// How many saved games the page shows at once.
pub(super) const ROWS: usize = 8;

/// One row of the list, from the top.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SaveRow(pub(super) usize);

/// The words on a row.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct SaveRowWords(usize);

/// What the game is, in the words of the row that starts it on the title.
pub(super) fn name(save: &CampaignSummary) -> String {
    if save.preset == "national-world" {
        "Organizing in Wayne County".to_owned()
    } else if save.preset == MichiganContentPreset::OrganizeInWayne.id() {
        "Organizing across Michigan".to_owned()
    } else {
        save.label.clone()
    }
}

/// The games that a player started. The launcher opens a small world behind the title when there is no game yet. It
/// stays saved at its opening, and nobody ever chose it.
pub(super) fn started_by_a_player(mut saves: Vec<CampaignSummary>) -> Vec<CampaignSummary> {
    let behind_the_title =
        MichiganContentPreset::new_campaign(MichiganDeliveryPreset::Standard).id();
    saves.retain(|save| save.durable_tick > 0 || save.preset != behind_the_title);
    saves
}

/// How far the game got.
pub(super) fn progress(save: &CampaignSummary) -> String {
    match save.durable_tick {
        0 => "just begun".to_owned(),
        period => format!("period {period}"),
    }
}

/// When the player's own plan in the game was last written, or `None` where there is none on this computer.
pub(super) fn planned_at(id: &str) -> Option<SystemTime> {
    let state = state::preference_path().ok()?;
    planned_in(state.parent()?, id)
}

fn planned_in(state: &Path, id: &str) -> Option<SystemTime> {
    fs::metadata(state.join("organizer-drafts").join(format!("{id}.json")))
        .and_then(|plan| plan.modified())
        .ok()
}

/// How long ago, in the largest unit that fits.
fn ago(age: Duration) -> String {
    let minutes = age.as_secs() / 60;
    let (count, unit) = match minutes {
        0 => return "just now".to_owned(),
        1..60 => (minutes, "minute"),
        60..1_440 => (minutes / 60, "hour"),
        _ => (minutes / 1_440, "day"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural} ago")
}

/// The words of one row at `now`.
fn row_words(save: &CampaignSummary, planned: Option<SystemTime>, now: SystemTime) -> String {
    let mut words = format!("{} · {}", name(save), progress(save));
    if let Some(age) = planned.and_then(|at| now.duration_since(at).ok()) {
        words.push_str(" · our last plan ");
        words.push_str(&ago(age));
    }
    words
}

/// The saved game that `row` shows: the list turns a page when the chosen game leaves it.
pub(super) fn index_at(row: usize, chosen: Option<usize>) -> usize {
    chosen.unwrap_or(0) / ROWS * ROWS + row
}

/// Where the rows stand, with room for the ring around the first, which the page would cut.
pub(super) fn list_place() -> impl Bundle {
    let mut place = card_table::file(6.0);
    place.padding = UiRect::vertical(px(5));
    place.flex_shrink = 0.0;
    place
}

/// Lays out the empty rows. [`paint`] fills them.
pub(super) fn rows(list: &mut ChildSpawnerCommands) {
    let mut place = state::button_place();
    place.display = Display::None;
    for row in 0..ROWS {
        list.spawn((
            ui::block(ColorToken::Chrome3),
            BrowserButton(CampaignBrowserCommand::Save(row)),
            ObserverFocusTarget::action(None),
            SaveRow(row),
            place.clone(),
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ))
        .with_child((state::text("", 15.0, theme::PAPER), SaveRowWords(row)));
    }
}

/// Shows a row for each saved game of the page, and hides the rest.
pub(super) fn paint(
    browser: Res<CampaignBrowserState>,
    mut rows: Query<(&SaveRow, &mut Node)>,
    mut words: Query<(&SaveRowWords, &mut Text)>,
) {
    let now = SystemTime::now();
    let chosen = browser.chosen();
    for (row, mut node) in &mut rows {
        let shown = browser.save(index_at(row.0, chosen)).is_some();
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    for (row, mut text) in &mut words {
        let value = browser
            .save(index_at(row.0, chosen))
            .map_or_else(String::new, |(save, planned)| row_words(save, planned, now));
        if text.0 != value {
            text.0 = value;
        }
    }
}

/// Keeps the keyboard on the chosen game, so that Enter opens it and not whatever held the focus before.
pub(super) fn follow(
    browser: Res<CampaignBrowserState>,
    rows: Query<(Entity, &SaveRow)>,
    mut focus: Option<ResMut<InputFocus>>,
    mut last: Local<Option<usize>>,
) {
    let chosen = browser.chosen().filter(|_| browser.shown());
    if *last == chosen {
        return;
    }
    let row = chosen.and_then(|chosen| {
        rows.iter()
            .find(|(_, row)| index_at(row.0, Some(chosen)) == chosen)
    });
    match (row, focus.as_mut()) {
        // The page takes the focus itself as it opens, so a row has it only once it is seen to hold it.
        (Some((row, _)), Some(focus)) if focus.get() != Some(row) => {
            focus.set(row, FocusCause::Navigated);
        }
        _ => *last = chosen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn save(preset: &str) -> CampaignSummary {
        CampaignSummary {
            id: Uuid::from_u128(7).to_string(),
            preset: preset.into(),
            label: "Shared freight".into(),
            durable_tick: 12,
        }
    }

    #[test]
    fn a_row_says_what_the_game_is_how_far_it_got_and_when_we_last_planned() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let hours = |count: u64| Some(now - Duration::from_secs(count * 3_600));
        let national = save("national-world");
        for (planned, expected) in [
            (None, "Organizing in Wayne County · period 12"),
            (
                hours(3),
                "Organizing in Wayne County · period 12 · our last plan 3 hours ago",
            ),
            (
                hours(25),
                "Organizing in Wayne County · period 12 · our last plan 1 day ago",
            ),
            (
                Some(now),
                "Organizing in Wayne County · period 12 · our last plan just now",
            ),
        ] {
            assert_eq!(row_words(&national, planned, now), expected);
        }
        let michigan = save(MichiganContentPreset::OrganizeInWayne.id());
        assert_eq!(name(&michigan), "Organizing across Michigan");
        let begun = CampaignSummary {
            durable_tick: 0,
            ..save("standard")
        };
        assert_eq!(row_words(&begun, None, now), "Shared freight · just begun");
    }

    /// A clean install listed a Michigan game "just begun" that its player had never started.
    #[test]
    fn the_world_behind_the_title_is_no_saved_game() {
        let standard = MichiganContentPreset::new_campaign(MichiganDeliveryPreset::Standard).id();
        let at = |preset: &str, durable_tick| CampaignSummary {
            durable_tick,
            ..save(preset)
        };
        let played = [at(standard, 1), at("national-world", 0)];
        let all = [at(standard, 0)]
            .into_iter()
            .chain(played.clone())
            .collect();
        assert_eq!(started_by_a_player(all), played);
    }

    #[test]
    fn a_plan_that_is_not_on_this_computer_has_no_date() {
        assert_eq!(planned_in(Path::new("/nonexistent"), "a"), None);
    }

    #[test]
    fn the_keyboard_stands_on_the_chosen_game() {
        let mut app = App::new();
        app.insert_resource(CampaignBrowserState::with_saves(vec![
            save("standard"),
            CampaignSummary {
                id: Uuid::from_u128(8).to_string(),
                ..save("standard")
            },
        ]))
        .init_resource::<InputFocus>()
        .add_systems(Update, follow);
        let rows: Vec<Entity> = (0..2)
            .map(|row| app.world_mut().spawn(SaveRow(row)).id())
            .collect();
        app.update();
        assert_eq!(
            app.world().resource::<InputFocus>().get(),
            Some(rows[1]),
            "the second game is the chosen one"
        );
    }

    #[test]
    fn the_list_turns_a_page_when_the_chosen_game_leaves_it() {
        assert_eq!(index_at(0, None), 0);
        assert_eq!(index_at(2, Some(7)), 2);
        assert_eq!(index_at(2, Some(8)), 10);
    }
}
