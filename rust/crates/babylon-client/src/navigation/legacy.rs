//! The legacy mirror: writes the seven old mode fields from the tree. Task 7 of the state-tree
//! plan deletes this file, once every reader reads the tree.
//!
//! The reducer is the only writer of the tree. This mirror is the only writer of
//! `OpeningPresentation::{stage, menu_page, launch_pending}` and
//! `ObserverUiState::{menu_open, splash_visible, comparison_open, disclosure}`, so a reader that
//! has not moved yet still sees what the old writers made it see.

use bevy::prelude::*;

use super::snapshot::NavigationSnapshot;
use super::state::{Launch, Overlay, Popover, Screen, TitleMenu};
use super::view::Navigation;
use crate::observer_opening::{MenuPage, OpeningPresentation, OpeningStage};
use crate::observer_ui::{ObserverDisclosure, ObserverUiState};

/// The seven old values at one position of the tree.
///
/// The three flags carry no `open`, `visible` or `shown` in their names: the gate counts those.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the struct mirrors the old flags it replaces until the mirror is deleted"
)]
pub(super) struct LegacyValues {
    /// `OpeningPresentation::stage`.
    pub(super) stage: OpeningStage,
    /// `OpeningPresentation::menu_page`.
    pub(super) menu_page: MenuPage,
    /// `OpeningPresentation::launch_pending`.
    pub(super) launch_pending: bool,
    /// `ObserverUiState::menu_open`.
    pub(super) menu_flag: bool,
    /// `ObserverUiState::splash_visible`.
    pub(super) splash_flag: bool,
    /// `ObserverUiState::comparison_open`.
    pub(super) comparison_flag: bool,
    /// `ObserverUiState::disclosure`.
    pub(super) disclosure: Option<ObserverDisclosure>,
}

impl LegacyValues {
    /// The values the old writers left at `position`.
    ///
    /// Each arm is the old code's end state: the warning and the introduction keep the splash
    /// and the open menu of the defaults; the title closes the splash and opens the menu; the
    /// comparison keeps the saved-games page with the menu closed; a game with no overlay has
    /// the menu closed; the pause menu opens it; in-game settings is the settings page of a
    /// game.
    pub(super) fn of(position: NavigationSnapshot) -> Self {
        let mut values = match position.screen() {
            Screen::Warning => Self::opening(OpeningStage::Warning),
            Screen::Intro => Self::opening(OpeningStage::Production),
            Screen::Title => Self::title(position),
            Screen::InGame => Self::game(position),
        };
        values.disclosure = match position.popover() {
            Some(Popover::TimeControls) => Some(ObserverDisclosure::Time),
            Some(Popover::LensPicker) => Some(ObserverDisclosure::Lens),
            Some(Popover::None) | None => None,
        };
        values
    }

    /// The warning and the introduction: the defaults of both resources, the stage aside.
    const fn opening(stage: OpeningStage) -> Self {
        Self {
            stage,
            menu_page: MenuPage::Home,
            launch_pending: false,
            menu_flag: true,
            splash_flag: true,
            comparison_flag: false,
            disclosure: None,
        }
    }

    fn title(position: NavigationSnapshot) -> Self {
        let page = position.title_page();
        Self {
            stage: OpeningStage::Title,
            menu_page: match page {
                Some(TitleMenu::Campaigns) => MenuPage::Campaigns,
                Some(TitleMenu::Settings) => MenuPage::Settings,
                // The comparison never changed the page it covers.
                Some(TitleMenu::SavedGames | TitleMenu::Comparison) => MenuPage::SavedGames,
                Some(TitleMenu::Home) | None => MenuPage::Home,
            },
            launch_pending: position.launch() == Some(Launch::Pending),
            menu_flag: page != Some(TitleMenu::Comparison),
            splash_flag: false,
            comparison_flag: page == Some(TitleMenu::Comparison),
            disclosure: None,
        }
    }

    fn game(position: NavigationSnapshot) -> Self {
        let overlay = position.overlay();
        Self {
            stage: OpeningStage::Game,
            menu_page: if overlay == Some(Overlay::Settings) {
                MenuPage::Settings
            } else {
                MenuPage::InGame
            },
            launch_pending: false,
            menu_flag: overlay != Some(Overlay::None),
            splash_flag: false,
            comparison_flag: false,
            disclosure: None,
        }
    }
}

/// Whether a popover can be open: the game shows its live world, with no overlay over it.
///
/// Every sender of `Navigate::ClosePopover` that is not already inside a live-world guard asks
/// this before it sends, so a click under an overlay or on the title never adds a refusal. It
/// reads the old mode fields, which the mirror keeps true. A move that leaves this position
/// closes the popover with no intent. This function goes with the old fields in Task 7 and
/// becomes a read of `Navigation::world_live`.
pub(crate) fn popover_possible(
    ui: &ObserverUiState,
    opening: Option<&OpeningPresentation>,
) -> bool {
    !ui.menu_open
        && !ui.splash_visible
        && !ui.comparison_open
        && opening.is_none_or(|opening| opening.stage == OpeningStage::Game)
}

/// Copies the tree into the seven old fields, writing a field only when its value differs.
///
/// A field that is already right is not written, so change detection on both resources fires
/// only on a real change, as it did when the old writers set the fields. An app without one of
/// the resources (a headless or test app) skips it.
pub(super) fn mirror(
    navigation: Navigation,
    opening: Option<ResMut<OpeningPresentation>>,
    ui: Option<ResMut<ObserverUiState>>,
) {
    let values = LegacyValues::of(navigation.snapshot());
    if let Some(opening) = opening {
        mirror_opening(opening, values);
    }
    if let Some(ui) = ui {
        mirror_ui(ui, values);
    }
}

fn mirror_opening(mut opening: ResMut<OpeningPresentation>, values: LegacyValues) {
    if opening.stage != values.stage {
        opening.stage = values.stage;
    }
    if opening.menu_page != values.menu_page {
        opening.menu_page = values.menu_page;
    }
    if opening.launch_pending != values.launch_pending {
        opening.launch_pending = values.launch_pending;
    }
}

fn mirror_ui(mut ui: ResMut<ObserverUiState>, values: LegacyValues) {
    if ui.menu_open != values.menu_flag {
        ui.menu_open = values.menu_flag;
    }
    if ui.splash_visible != values.splash_flag {
        ui.splash_visible = values.splash_flag;
    }
    if ui.comparison_open != values.comparison_flag {
        ui.comparison_open = values.comparison_flag;
    }
    if ui.disclosure != values.disclosure {
        ui.disclosure = values.disclosure;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::intent::PopoverKind;
    use crate::navigation::state::{Launch, TitleMenu};
    use crate::observer_io::ObserverSet;
    use NavigationSnapshot as At;

    /// One position and the seven values the old code held there.
    struct Case {
        label: &'static str,
        at: At,
        values: LegacyValues,
    }

    const fn case(label: &'static str, at: At, values: LegacyValues) -> Case {
        Case { label, at, values }
    }

    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "one argument per old flag keeps each table row readable"
    )]
    const fn values(
        stage: OpeningStage,
        menu_page: MenuPage,
        launch_pending: bool,
        menu_flag: bool,
        splash_flag: bool,
        comparison_flag: bool,
        disclosure: Option<ObserverDisclosure>,
    ) -> LegacyValues {
        LegacyValues {
            stage,
            menu_page,
            launch_pending,
            menu_flag,
            splash_flag,
            comparison_flag,
            disclosure,
        }
    }

    /// The old code's value at each position, with the line that wrote it before this task.
    fn cases() -> Vec<Case> {
        use MenuPage::{Campaigns, Home, InGame, SavedGames, Settings};
        use OpeningStage::{Game, Production, Title, Warning};
        vec![
            // The defaults: `OpeningPresentation::default` and `ObserverUiState::default`.
            case(
                "warning",
                At::warning(),
                values(Warning, Home, false, true, true, false, None),
            ),
            // `begin_production` (observer_opening.rs:54) wrote only the stage.
            case(
                "intro",
                At::intro(),
                values(Production, Home, false, true, true, false, None),
            ),
            // `show_title` (observer_opening.rs:58-63): Title, Home, splash off, menu on.
            case(
                "title home",
                At::title_home(),
                values(Title, Home, false, true, false, false, None),
            ),
            // observer_title.rs:339-342 wrote the page.
            case(
                "saved games",
                At::title(TitleMenu::SavedGames, Launch::Idle),
                values(Title, SavedGames, false, true, false, false, None),
            ),
            case(
                "campaigns",
                At::title(TitleMenu::Campaigns, Launch::Idle),
                values(Title, Campaigns, false, true, false, false, None),
            ),
            case(
                "settings",
                At::title(TitleMenu::Settings, Launch::Idle),
                values(Title, Settings, false, true, false, false, None),
            ),
            // runtime.rs:1121 and campaign_browser/state.rs:625 set `launch_pending`.
            case(
                "launching from home",
                At::launching(),
                values(Title, Home, true, true, false, false, None),
            ),
            case(
                "launching from the saved games",
                At::title(TitleMenu::SavedGames, Launch::Pending),
                values(Title, SavedGames, true, true, false, false, None),
            ),
            // state.rs:668 and :678: the comparison flag on, the menu off, the page unchanged.
            case(
                "comparison",
                At::title(TitleMenu::Comparison, Launch::Idle),
                values(Title, SavedGames, false, false, false, true, None),
            ),
            // opening.rs:304 closed the menu and :324 set Game and InGame.
            case(
                "live game",
                At::in_game(),
                values(Game, InGame, false, false, false, false, None),
            ),
            // runtime.rs:1228 opened the menu; the page stays InGame.
            case(
                "pause menu",
                At::pause_menu(),
                values(Game, InGame, false, true, false, false, None),
            ),
            // observer_title.rs:342 (`GameSettings`) wrote Settings.
            case(
                "game settings",
                At::game_settings(),
                values(Game, Settings, false, true, false, false, None),
            ),
            // runtime.rs:1261 wrote the disclosure.
            case(
                "time popover",
                At::in_game_with_popover(PopoverKind::TimeControls),
                values(
                    Game,
                    InGame,
                    false,
                    false,
                    false,
                    false,
                    Some(ObserverDisclosure::Time),
                ),
            ),
            case(
                "lens popover",
                At::in_game_with_popover(PopoverKind::LensPicker),
                values(
                    Game,
                    InGame,
                    false,
                    false,
                    false,
                    false,
                    Some(ObserverDisclosure::Lens),
                ),
            ),
        ]
    }

    #[test]
    fn each_position_gives_the_seven_values_the_old_code_held_there() {
        for case in cases() {
            assert_eq!(
                LegacyValues::of(case.at),
                case.values,
                "position {}",
                case.label
            );
        }
    }

    #[derive(Resource, Default)]
    struct Changes {
        opening: u32,
        ui: u32,
    }

    fn count_changes(
        opening: Res<OpeningPresentation>,
        ui: Res<ObserverUiState>,
        mut changes: ResMut<Changes>,
    ) {
        changes.opening += u32::from(opening.is_changed());
        changes.ui += u32::from(ui.is_changed());
    }

    #[test]
    fn the_mirror_writes_a_field_only_when_its_value_differs() {
        use crate::navigation::intent::{Navigate, TitlePage};
        use crate::navigation::support;

        let mut app = support::navigation_app();
        app.init_resource::<OpeningPresentation>()
            .init_resource::<ObserverUiState>()
            .init_resource::<Changes>()
            .add_systems(Update, count_changes.after(ObserverSet::Install));
        support::put_at(&mut app, At::title_home());
        for _ in 0..3 {
            app.update();
        }
        let settled = (
            app.world().resource::<Changes>().opening,
            app.world().resource::<Changes>().ui,
        );
        app.update();
        assert_eq!(
            (
                app.world().resource::<Changes>().opening,
                app.world().resource::<Changes>().ui
            ),
            settled,
            "a frame with no move wrote a field"
        );
        // Home to the saved games changes the page and nothing in `ObserverUiState`.
        support::navigate(&mut app, Navigate::OpenTitlePage(TitlePage::SavedGames));
        app.update();
        let changes = app.world().resource::<Changes>();
        assert_eq!(changes.opening, settled.0 + 1);
        assert_eq!(changes.ui, settled.1);
        assert_eq!(
            app.world().resource::<OpeningPresentation>().menu_page,
            MenuPage::SavedGames
        );
    }
}
