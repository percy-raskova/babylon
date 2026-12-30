//! The wire contract of the control protocol: the state words of its replies.
//!
//! An outside tool drives the client through a JSON pipe, and its replies carry ten words
//! about where the player is: `opening_stage`, `menu_page`, `menu_open`, `splash_visible`,
//! `comparison_open`, `primary_view`, `inspector`, `archive_open`, `history_open` and
//! `production_details_open`. Reviewed fixtures freeze those words, and the tool that reads
//! them is not part of this crate. This file is the only place that names them. It derives each word from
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
    let opening = Workspace::opening(session.organizer_enabled);
    match position.workspace().unwrap_or(opening) {
        Workspace::Map => "Map",
        Workspace::Production => "Production",
        Workspace::Organizer => "Organizer",
        Workspace::Classes => "Classes",
        Workspace::Circulation => "Circulation",
        Workspace::Market => "Market",
    }
}

/// Writes `comparison_open` into the capture reply.
pub(super) fn insert_comparison_word(capture: &mut Value, position: NavigationSnapshot) {
    capture["comparison_open"] = json!(position.comparing());
}

/// Writes `archive_open` and `history_open` into the capture reply: whether the Archive
/// dossier shows on the map, and whether History shows in the rail of any workspace.
pub(super) fn insert_rail_words(capture: &mut Value, position: NavigationSnapshot) {
    capture["archive_open"] = json!(position.shows_dossier());
    capture["history_open"] = json!(position.shows_history());
}

/// The `production_details_open` word: whether the readings of a site show.
pub(super) fn production_details_open(position: NavigationSnapshot) -> bool {
    position.shows_readings()
}

/// The `inspector` word: the reading open over the organizer's board.
///
/// History in the organizer's workspace is the `history_open` word. The client sent
/// `"Closed"` here while it kept History in a field of its own, and it still does.
pub(super) fn inspector(position: NavigationSnapshot) -> String {
    format!("{:?}", position.inspector().reading())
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

    /// The four words of each place: `inspector`, `archive_open`, `history_open` and
    /// `production_details_open`, in the order of `support::places()`. Each place sets at
    /// most one of the three flags, because one rail shows at a time.
    const RAIL_WORDS: [(&str, bool, bool, bool); 16] = [
        ("Closed", false, false, false),
        ("Closed", true, false, false),
        ("Closed", false, true, false),
        ("Closed", false, false, false),
        ("Closed", false, false, true),
        ("Closed", false, true, false),
        ("Closed", false, false, false),
        ("Evidence", false, false, false),
        ("FoodRun", false, false, false),
        ("Closed", false, true, false),
        ("Closed", false, false, false),
        ("Closed", false, true, false),
        ("Closed", false, false, false),
        ("Closed", false, true, false),
        ("Closed", false, false, false),
        ("Closed", false, true, false),
    ];

    #[test]
    fn each_place_gives_the_words_the_three_flags_and_the_inspector_gave() {
        let places = support::places();
        assert_eq!(places.len(), RAIL_WORDS.len());
        for (place, (reading, archive, history, details)) in places.into_iter().zip(RAIL_WORDS) {
            let position = NavigationSnapshot::in_game_at(place);
            let mut capture = json!({});
            insert_rail_words(&mut capture, position);
            assert_eq!(
                (
                    inspector(position).as_str(),
                    capture["archive_open"].as_bool(),
                    capture["history_open"].as_bool(),
                    production_details_open(position),
                ),
                (reading, Some(archive), Some(history), details),
                "place {place:?}"
            );
        }
        // Outside a game no rail exists, and every word is closed.
        let title = NavigationSnapshot::title_home();
        let mut capture = json!({});
        insert_rail_words(&mut capture, title);
        assert_eq!(
            capture,
            json!({"archive_open": false, "history_open": false})
        );
        assert_eq!(inspector(title), "Closed");
        assert!(!production_details_open(title));
    }

    #[test]
    fn the_classes_workspace_gives_its_own_primary_view_word() {
        use crate::navigation::Place;
        let session = support::continuable_session();
        assert_eq!(
            primary_view(NavigationSnapshot::in_game_at(Place::CLASSES), &session),
            "Classes"
        );
        assert_eq!(primary_view(NavigationSnapshot::in_game(), &session), "Map");
        // Outside a game the word is the workspace the campaign opens in, never this one.
        assert_eq!(
            primary_view(NavigationSnapshot::title_home(), &session),
            "Map"
        );
    }

    #[test]
    fn the_meeting_reading_gives_its_own_word_and_sets_no_rail_flag() {
        use crate::navigation::{OrganizerInspector, Place};
        let position =
            NavigationSnapshot::in_game_at(Place::Organizer(OrganizerInspector::Meeting));
        let mut capture = json!({});
        insert_rail_words(&mut capture, position);
        assert_eq!(inspector(position), "Meeting");
        assert_eq!(
            capture,
            json!({"archive_open": false, "history_open": false})
        );
        assert!(!production_details_open(position));
    }

    #[test]
    fn the_detention_notice_gives_its_own_word() {
        use crate::navigation::{OrganizerInspector, Place};
        let position =
            NavigationSnapshot::in_game_at(Place::Organizer(OrganizerInspector::Detention));
        assert_eq!(inspector(position), "Detention");
        assert!(!production_details_open(position));
    }

    #[test]
    fn the_doctrine_reading_gives_its_own_word() {
        use crate::navigation::{OrganizerInspector, Place};
        let position =
            NavigationSnapshot::in_game_at(Place::Organizer(OrganizerInspector::Doctrine));
        assert_eq!(inspector(position), "Doctrine");
        assert!(!production_details_open(position));
    }

    #[test]
    fn the_strike_fund_gives_its_own_word() {
        use crate::navigation::{OrganizerInspector, Place};
        let position =
            NavigationSnapshot::in_game_at(Place::Organizer(OrganizerInspector::StrikeFund));
        assert_eq!(inspector(position), "StrikeFund");
        assert!(!production_details_open(position));
    }

    #[test]
    fn the_closing_report_gives_its_own_word_and_sets_no_rail_flag() {
        use crate::navigation::{OrganizerInspector, Place};
        let position =
            NavigationSnapshot::in_game_at(Place::Organizer(OrganizerInspector::ClosingReport));
        let mut capture = json!({});
        insert_rail_words(&mut capture, position);
        assert_eq!(inspector(position), "ClosingReport");
        assert_eq!(
            capture,
            json!({"archive_open": false, "history_open": false})
        );
        assert!(!production_details_open(position));
    }
}
