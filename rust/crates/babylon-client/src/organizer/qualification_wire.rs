//! The wire contract of the control protocol: the state words of its replies.
//!
//! An outside tool drives the client through a JSON pipe, and its replies carry six words
//! about where the player is: `opening_stage`, `menu_page`, `menu_open`, `splash_visible`,
//! `comparison_open` and `primary_view`. Reviewed fixtures freeze those words, and the tool that reads them is not
//! part of this crate. This file is the only place that names them. It derives each word from
//! the navigation tree, so a change to the tree cannot change a word without a test here
//! failing.

use serde_json::{json, Value};

use crate::navigation::{NavigationSnapshot, Overlay, Screen, TitleMenu, Workspace};
use crate::observer::ObserverSession;

/// Writes `opening_stage`, `menu_page`, `menu_open` and `splash_visible` into the reply's
/// `state` object.
///
/// The words are those the client sent while it kept the position in seven separate fields:
/// the introduction is the stage `"Production"`, the game is `"Game"`, the comparison keeps the
/// saved-games page with the menu closed, and in-game settings is the `"Settings"` page of a
/// game.
pub(super) fn insert_state_words(state: &mut Value, position: NavigationSnapshot) {
    state["opening_stage"] = json!(opening_stage(position));
    state["menu_page"] = json!(menu_page(position));
    state["menu_open"] = json!(!position.world_live() && !position.comparing());
    state["splash_visible"] = json!(matches!(position.screen(), Screen::Warning | Screen::Intro));
}

/// The `primary_view` word: the workspace of the game.
///
/// Outside a game no workspace exists. The word is then the workspace the campaign opens in,
/// which is the one the game shows when it is entered: the organizer's for an organizer
/// campaign and the map for any other.
pub(super) fn primary_view(
    position: NavigationSnapshot,
    session: &ObserverSession,
) -> &'static str {
    let opening = if session.organizer_enabled {
        Workspace::Organizer
    } else {
        Workspace::Map
    };
    match position.workspace().unwrap_or(opening) {
        Workspace::Map => "Map",
        Workspace::Production => "Production",
        Workspace::Organizer => "Organizer",
    }
}

/// Writes `comparison_open` into the capture reply.
pub(super) fn insert_comparison_word(capture: &mut Value, position: NavigationSnapshot) {
    capture["comparison_open"] = json!(position.comparing());
}

fn opening_stage(position: NavigationSnapshot) -> &'static str {
    match position.screen() {
        Screen::Warning => "Warning",
        Screen::Intro => "Production",
        Screen::Title => "Title",
        Screen::InGame => "Game",
    }
}

fn menu_page(position: NavigationSnapshot) -> &'static str {
    match position.screen() {
        Screen::Warning | Screen::Intro => "Home",
        Screen::Title => match position.title_page() {
            Some(TitleMenu::Campaigns) => "Campaigns",
            Some(TitleMenu::Settings) => "Settings",
            // The comparison never changed the page it covers.
            Some(TitleMenu::SavedGames | TitleMenu::Comparison) => "SavedGames",
            Some(TitleMenu::Home) | None => "Home",
        },
        Screen::InGame => {
            if position.overlay() == Some(Overlay::Settings) {
                "Settings"
            } else {
                "InGame"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::support;

    /// The five words the client sent at each position, in the order of `support::positions()`:
    /// the warning, the introduction, the five title pages idle and then launching, the live
    /// game, the two popovers, the interface tour, the pause menu and in-game settings. The
    /// words were taken from the code that read the seven old fields, before it was deleted. The
    /// interface tour gives the words of the live game: it never set one of the five.
    const WORDS: [(&str, &str, bool, bool, bool); 18] = [
        ("Warning", "Home", true, true, false),
        ("Production", "Home", true, true, false),
        ("Title", "Home", true, false, false),
        ("Title", "SavedGames", true, false, false),
        ("Title", "Campaigns", true, false, false),
        ("Title", "Settings", true, false, false),
        ("Title", "SavedGames", false, false, true),
        ("Title", "Home", true, false, false),
        ("Title", "SavedGames", true, false, false),
        ("Title", "Campaigns", true, false, false),
        ("Title", "Settings", true, false, false),
        ("Title", "SavedGames", false, false, true),
        ("Game", "InGame", false, false, false),
        ("Game", "InGame", false, false, false),
        ("Game", "InGame", false, false, false),
        ("Game", "InGame", false, false, false),
        ("Game", "InGame", true, false, false),
        ("Game", "Settings", true, false, false),
    ];

    #[test]
    fn each_position_gives_the_five_words_the_old_fields_gave() {
        let positions = support::positions();
        assert_eq!(positions.len(), WORDS.len());
        for (position, (stage, page, menu, splash, comparison)) in positions.into_iter().zip(WORDS)
        {
            let mut state = json!({});
            insert_state_words(&mut state, position);
            let mut capture = json!({});
            insert_comparison_word(&mut capture, position);
            assert_eq!(
                (
                    state["opening_stage"].as_str(),
                    state["menu_page"].as_str(),
                    state["menu_open"].as_bool(),
                    state["splash_visible"].as_bool(),
                    capture["comparison_open"].as_bool(),
                ),
                (
                    Some(stage),
                    Some(page),
                    Some(menu),
                    Some(splash),
                    Some(comparison)
                ),
                "position {position:?}"
            );
        }
    }
}
