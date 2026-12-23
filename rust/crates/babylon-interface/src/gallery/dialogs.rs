//! The `dialogs` page: a menu dialog over a scrim, and a critical statement
//! dialog that takes its place.
//!
//! The page shows the `parts` page under the dialog, so the scrim is seen at
//! work and a Tab that left the dialog would land on a key. The page always
//! shows exactly one dialog: a dismissed menu dialog becomes the statement, an
//! answered statement becomes the menu, and the key `D` makes the same swap.

use bevy::prelude::{App, Commands, Component, Entity, On, Plugin, Query, Res, Text, Update, With};
use bevy::ui_widgets::{Activate, RequestClose};

use super::page::PageRoot;
use super::parts;
use crate::kit::dialog;
use crate::kit::{
    DialogBackdrop, DialogSeverity, MenuDialogSpec, MenuListSpec, MenuRowSpec, StatementDialogSpec,
};
use crate::theme::{text, ColorToken, InterfaceFonts, Theme, TypeStyle, SIZE_DIALOG};

/// Which of the two dialogs the page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKind {
    /// The menu dialog.
    Menu,
    /// The critical statement dialog.
    Statement,
}

impl DialogKind {
    /// The other dialog.
    const fn other(self) -> Self {
        match self {
            Self::Menu => Self::Statement,
            Self::Statement => Self::Menu,
        }
    }
}

/// On the root of the dialog the page shows.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub struct GalleryDialog {
    /// Which dialog it is.
    pub kind: DialogKind,
    /// The dialog's plate, whose title is a plain part of the dialog.
    pub plate: Entity,
}

/// On the keys of the statement dialog.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub enum StatementKey {
    /// The key that leaves things as they are; Escape activates it.
    Safe,
    /// The key the dialog opens on.
    Wanted,
}

/// The label of the statement dialog's safe key.
pub const STATEMENT_SAFE_LABEL: &str = "Keep playing";

/// The hints of the menu dialog.
const MENU_HINTS: [(&str, &str); 3] = [("Up Down", "Choose"), ("Enter", "Open"), ("Esc", "Close")];

/// The hints of the statement dialog.
const STATEMENT_HINTS: [(&str, &str); 3] = [
    ("Tab", "Next key"),
    ("Enter", "Discard"),
    ("Esc", STATEMENT_SAFE_LABEL),
];

/// The sample sentence in the menu dialog's status line.
pub const MENU_STATUS: &str = "Finishing the current period…";

/// The rows of the menu dialog.
fn menu_rows() -> MenuListSpec {
    MenuListSpec::new(vec![
        MenuRowSpec::new("Resume"),
        MenuRowSpec::new("Save the game"),
        MenuRowSpec::new("Load a saved game").unavailable("No saved game yet"),
        MenuRowSpec::new("Settings"),
        MenuRowSpec::new("Leave the game"),
    ])
    .with_group("Paused")
}

/// A note in the dialog's header, at the right of its title.
fn note(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    holder: Entity,
    shown: &str,
) {
    let line = commands
        .spawn(text::text(
            &theme,
            fonts,
            TypeStyle::Micro,
            ColorToken::InkFaint,
            shown,
        ))
        .id();
    commands.entity(holder).add_child(line);
}

/// Spawns one dialog and returns its root. It is a UI root: no parent.
fn spawn_dialog(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    kind: DialogKind,
) -> Entity {
    let (root, plate) = match kind {
        DialogKind::Menu => {
            let rows = menu_rows();
            let slots = dialog::menu_dialog(
                commands,
                &theme,
                fonts,
                &MenuDialogSpec {
                    title: "Pause",
                    backdrop: DialogBackdrop::Scrim,
                    width: SIZE_DIALOG,
                    list: &rows,
                    hints: &MENU_HINTS,
                },
            );
            note(commands, theme, fonts, slots.header_note, "Choose one");
            commands.entity(slots.status).insert(Text::new(MENU_STATUS));
            (slots.root, slots.plate)
        }
        DialogKind::Statement => {
            let slots = dialog::statement_dialog(
                commands,
                &theme,
                fonts,
                &StatementDialogSpec {
                    title: "Leave",
                    backdrop: DialogBackdrop::Scrim,
                    width: SIZE_DIALOG,
                    heading: "Discard unsaved changes?",
                    body: "Changes since the last save are lost when you leave.",
                    safe_label: STATEMENT_SAFE_LABEL,
                    wanted_label: "Discard",
                    severity: DialogSeverity::Critical,
                    hints: &STATEMENT_HINTS,
                },
            );
            note(
                commands,
                theme,
                fonts,
                slots.header_note,
                "Cannot be undone",
            );
            commands.entity(slots.safe_key).insert(StatementKey::Safe);
            commands
                .entity(slots.wanted_key)
                .insert(StatementKey::Wanted);
            (slots.root, slots.plate)
        }
    };
    commands
        .entity(root)
        .insert((PageRoot, GalleryDialog { kind, plate }));
    root
}

/// Spawns the `dialogs` page and returns its roots: the `parts` page, then the
/// menu dialog's root, which is a UI root of its own.
pub fn spawn(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Vec<Entity> {
    let ground = parts::spawn(commands, theme, fonts);
    let dialog_root = spawn_dialog(commands, theme, fonts, DialogKind::Menu);
    vec![ground, dialog_root]
}

/// Replaces the dialog the page shows with the other one. With no gallery
/// dialog on screen it does nothing. The despawn and the spawn are one command
/// batch, so the kit never sees two dialogs.
pub fn swap_dialog(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    shown: &Query<(Entity, &GalleryDialog)>,
) {
    for (root, dialog) in shown {
        commands.entity(root).despawn();
        spawn_dialog(commands, *theme, fonts, dialog.kind.other());
    }
}

/// A dismissed menu dialog is replaced by the statement.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
fn swap_on_close(
    close: On<RequestClose>,
    shown: Query<(Entity, &GalleryDialog)>,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
    mut commands: Commands,
) {
    if shown.contains(close.source) {
        swap_dialog(&mut commands, &theme, &fonts, &shown);
    }
}

/// An answered statement is replaced by the menu dialog.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
fn swap_on_answer(
    activate: On<Activate>,
    answers: Query<(), With<StatementKey>>,
    shown: Query<(Entity, &GalleryDialog)>,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
    mut commands: Commands,
) {
    if answers.contains(activate.entity) {
        swap_dialog(&mut commands, &theme, &fonts, &shown);
    }
}

/// Makes the dialogs page answer its dialogs: add it next to the kit's plugin.
#[derive(Clone, Copy, Debug, Default)]
pub struct GalleryPlugin;

impl Plugin for GalleryPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(swap_on_close)
            .add_observer(swap_on_answer)
            .add_systems(Update, super::cards::lay);
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{App, ChildOf, Display, Entity, Text, With};
    use bevy::ui_widgets::{Activate, RequestClose};

    use super::{DialogKind, GalleryDialog, StatementKey};
    use crate::gallery::test_support as gallery_support;
    use crate::gallery::{GalleryPage, PageRoot};
    use crate::kit::test_support;
    use crate::kit::{
        Card, DialogRoot, DialogStatus, Key, MenuList, MenuListSelection, MenuRow, Plate,
        RowUnavailable,
    };
    use crate::theme::{ColorToken, Theme, ThemedBackground};

    fn dialogs_app(theme: Theme) -> App {
        gallery_support::page_app(theme, GalleryPage::Dialogs)
    }

    /// The root and the kind of the one dialog on screen.
    fn the_dialog(app: &mut App) -> (Entity, GalleryDialog) {
        let mut query = app.world_mut().query::<(Entity, &GalleryDialog)>();
        let found: Vec<(Entity, GalleryDialog)> = query
            .iter(app.world())
            .map(|(entity, dialog)| (entity, *dialog))
            .collect();
        assert_eq!(found.len(), 1, "the page shows exactly one dialog");
        found[0]
    }

    #[test]
    fn the_page_shows_the_parts_page_under_a_menu_dialog_over_a_scrim_in_both_themes() {
        for theme in [Theme::play(), Theme::observer()] {
            let mut app = dialogs_app(theme);
            assert_eq!(gallery_support::count::<PageRoot>(&mut app), 2);
            assert_eq!(gallery_support::count::<DialogRoot>(&mut app), 1);
            assert_eq!(
                gallery_support::count::<Key>(&mut app),
                6,
                "the parts page lies under it"
            );
            assert_eq!(gallery_support::count::<Card>(&mut app), 2);
            assert_eq!(gallery_support::count::<Plate>(&mut app), 2);
            assert_eq!(gallery_support::count::<MenuList>(&mut app), 1);
            assert_eq!(gallery_support::count::<MenuRow>(&mut app), 5);
            assert_eq!(gallery_support::count::<RowUnavailable>(&mut app), 1);
            let (root, dialog) = the_dialog(&mut app);
            assert_eq!(dialog.kind, DialogKind::Menu);
            assert!(
                !app.world().entity(root).contains::<ChildOf>(),
                "the dialog is a UI root"
            );
            assert_eq!(
                app.world().entity(root).get::<ThemedBackground>(),
                Some(&ThemedBackground(ColorToken::Scrim))
            );
            test_support::assert_every_node_square(&mut app);
        }
    }

    #[test]
    fn the_gallery_menu_dialog_shows_a_status_sentence() {
        let mut app = dialogs_app(Theme::play());
        let mut statuses = app.world_mut().query::<(&Text, &ChildOf, &DialogStatus)>();
        let found: Vec<(String, Entity)> = statuses
            .iter(app.world())
            .map(|(text, parent, _)| (text.0.clone(), parent.parent()))
            .collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, super::MENU_STATUS);
        assert_eq!(
            test_support::node_of(app.world(), found[0].1).display,
            Display::Flex
        );
    }

    #[test]
    fn a_dismissed_menu_dialog_is_replaced_by_the_critical_statement() {
        let mut app = dialogs_app(Theme::play());
        let (root, _) = the_dialog(&mut app);
        app.world_mut().trigger(RequestClose { source: root });
        app.update();
        let (new_root, dialog) = the_dialog(&mut app);
        assert_ne!(new_root, root);
        assert_eq!(dialog.kind, DialogKind::Statement);
        assert!(app.world().get_entity(root).is_err());
        assert_eq!(gallery_support::count::<DialogRoot>(&mut app), 1);
        assert_eq!(gallery_support::count::<PageRoot>(&mut app), 2);
        assert_eq!(gallery_support::count::<MenuList>(&mut app), 0);
        let mut keys = app.world_mut().query::<&StatementKey>();
        let mut found: Vec<StatementKey> = keys.iter(app.world()).copied().collect();
        found.sort_by_key(|key| matches!(key, StatementKey::Wanted));
        assert_eq!(found, vec![StatementKey::Safe, StatementKey::Wanted]);
    }

    /// The key of the statement dialog marked `which`.
    fn statement_key(app: &mut App, which: StatementKey) -> Entity {
        let mut query = app.world_mut().query::<(Entity, &StatementKey)>();
        query
            .iter(app.world())
            .find(|(_, key)| **key == which)
            .map(|(entity, _)| entity)
            .expect("the statement dialog has both keys")
    }

    #[test]
    fn answering_either_key_of_the_statement_brings_the_menu_back() {
        for which in [StatementKey::Safe, StatementKey::Wanted] {
            let mut app = dialogs_app(Theme::play());
            let (root, _) = the_dialog(&mut app);
            app.world_mut().trigger(RequestClose { source: root });
            app.update();
            let key = statement_key(&mut app, which);
            app.world_mut().trigger(Activate { entity: key });
            app.update();
            let (_, dialog) = the_dialog(&mut app);
            assert_eq!(dialog.kind, DialogKind::Menu);
            assert_eq!(gallery_support::count::<MenuList>(&mut app), 1);
            assert_eq!(gallery_support::count::<StatementKey>(&mut app), 0);
            assert_eq!(gallery_support::count::<DialogRoot>(&mut app), 1);
        }
    }

    #[test]
    fn a_row_activation_changes_nothing_else() {
        let mut app = dialogs_app(Theme::play());
        let (root, _) = the_dialog(&mut app);
        let mut rows = app
            .world_mut()
            .query_filtered::<(Entity, &MenuListSelection), With<MenuList>>();
        let selected = rows
            .iter(app.world())
            .next()
            .and_then(|(_, selection)| selection.0)
            .expect("the first row is selected");
        app.world_mut().trigger(Activate { entity: selected });
        app.update();
        let (same_root, dialog) = the_dialog(&mut app);
        assert_eq!(same_root, root);
        assert_eq!(dialog.kind, DialogKind::Menu);
    }

    #[test]
    fn the_swap_keeps_the_dialog_a_ui_root_with_the_page_marker() {
        let mut app = dialogs_app(Theme::observer());
        let (root, _) = the_dialog(&mut app);
        app.world_mut().trigger(RequestClose { source: root });
        app.update();
        let (new_root, _) = the_dialog(&mut app);
        let entity = app.world().entity(new_root);
        assert!(entity.contains::<PageRoot>());
        assert!(!entity.contains::<ChildOf>());
        let mut texts = app.world_mut().query::<&Text>();
        let shown: Vec<String> = texts.iter(app.world()).map(|text| text.0.clone()).collect();
        assert!(shown.iter().any(|text| text == super::STATEMENT_SAFE_LABEL));
        assert!(shown.iter().any(|text| text == "Discard"));
    }
}
