//! What the tour reads from the page: real components, never a copy of state.

use bevy::ecs::system::SystemParam;
use bevy::input_focus::InputFocus;
use bevy::picking::hover::Hovered;
use bevy::prelude::{
    ChildOf, Children, ComputedNode, Entity, Has, Query, Res, Resource, Text, Vec2, Window, With,
};
use bevy::ui::{InteractionDisabled, Pressed, UiGlobalTransform};
use bevy::window::PrimaryWindow;

use babylon_interface::gallery::{GalleryDialog, PageRoot, StatementKey};
use babylon_interface::kit::{
    DialogRoot, DialogStatus, Key as KitKey, KeyKind, MenuList, MenuListSelection, MenuRow,
    RowUnavailable,
};
use babylon_interface::theme::ThemedOutline;

/// The entities each pointer press was first delivered to since the running
/// step began, before it bubbled. Picking delivers one press to every entity
/// under the pointer, so a step reads the whole set.
#[derive(Default, Resource)]
pub struct Presses(pub Vec<Entity>);

/// Where the tour presses: a thing on the page that has no fixed entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// An entity found when the steps were built.
    Entity(Entity),
    /// The title of the dialog's plate, a plain part of the dialog.
    PlateTitle,
}

/// What a key shows: the four facts the tour prints on each `seen` line.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the four facts the tour prints on each `seen` line"
)]
pub struct KeySeen {
    /// Whether the pointer is over it.
    pub hovered: bool,
    /// Whether it is pressed.
    pub pressed: bool,
    /// Whether it has keyboard focus.
    pub focused: bool,
    /// Whether its focus ring is painted.
    pub ring: bool,
}

/// A menu list as the page shows it.
pub struct ListView {
    /// The list's root, its one tab stop.
    pub root: Entity,
    /// The selected row.
    pub selection: Option<Entity>,
    /// Every row, in order.
    pub rows: Vec<Entity>,
    /// The rows a player can choose, in order.
    pub available: Vec<Entity>,
}

/// The page's size and the window's, in logical pixels.
pub struct Fit {
    /// The widest and tallest extent of the content of any root of the page.
    pub content: Vec2,
    /// The window's size.
    pub window: Vec2,
}

/// What the tour reads from the page.
#[derive(SystemParam)]
pub struct Reader<'w, 's> {
    keys: Query<
        'w,
        's,
        (
            Entity,
            &'static KeyKind,
            &'static ChildOf,
            Has<InteractionDisabled>,
        ),
        With<KitKey>,
    >,
    children: Query<'w, 's, &'static Children>,
    parents: Query<'w, 's, &'static ChildOf>,
    texts: Query<'w, 's, &'static Text>,
    statuses: Query<'w, 's, &'static Text, With<DialogStatus>>,
    nodes: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>,
    state: Query<'w, 's, (&'static Hovered, Has<Pressed>, Has<ThemedOutline>)>,
    lists: Query<'w, 's, (Entity, &'static MenuListSelection), With<MenuList>>,
    rows: Query<'w, 's, Has<RowUnavailable>, With<MenuRow>>,
    dialogs: Query<'w, 's, (Entity, &'static GalleryDialog), With<DialogRoot>>,
    answers: Query<'w, 's, (Entity, &'static StatementKey)>,
    roots: Query<'w, 's, &'static ComputedNode, With<PageRoot>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    focus: Res<'w, InputFocus>,
    presses: Res<'w, Presses>,
}

impl Reader<'_, '_> {
    /// The entity that has keyboard focus.
    pub fn focused(&self) -> Option<Entity> {
        self.focus.get()
    }

    /// The text a key or a row shows: the first text among its children, else
    /// the first among its grandchildren (a key's label is inside its frame).
    pub fn label_of(&self, entity: Entity) -> String {
        let children: Vec<Entity> = self
            .children
            .get(entity)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        children
            .iter()
            .find_map(|child| self.texts.get(*child).ok())
            .or_else(|| {
                children
                    .iter()
                    .filter_map(|child| self.children.get(*child).ok())
                    .flatten()
                    .find_map(|grandchild| self.texts.get(*grandchild).ok())
            })
            .map_or_else(String::new, |text| text.0.clone())
    }

    /// The keys of the page in tab order: the row's children, in order.
    pub fn keys_in_tab_order(&self) -> Vec<(Entity, KeyKind, bool)> {
        let Some((_, _, row, _)) = self.keys.iter().next() else {
            return Vec::new();
        };
        self.children
            .get(row.parent())
            .into_iter()
            .flatten()
            .filter_map(|child| {
                self.keys
                    .get(*child)
                    .ok()
                    .map(|(entity, kind, _, disabled)| (entity, *kind, disabled))
            })
            .collect()
    }

    /// The centre of a node in logical window pixels, once it has a layout.
    pub fn centre_of(&self, entity: Entity) -> Option<Vec2> {
        self.nodes
            .get(entity)
            .ok()
            .map(|(node, transform)| transform.translation * node.inverse_scale_factor())
            .filter(|centre| centre.x > 0.0 && centre.y > 0.0)
    }

    /// The centre of a target, if it exists and has a layout.
    pub fn centre_of_target(&self, target: Target) -> Option<Vec2> {
        match target {
            Target::Entity(entity) => self.centre_of(entity),
            Target::PlateTitle => {
                let (_, dialog) = self.dialog()?;
                self.centre_of(self.first_text_under(dialog.plate)?)
            }
        }
    }

    /// Where the presses of the running step landed: `title` when they reached
    /// the plate's title text or a part that holds it and never the backdrop,
    /// `backdrop` when they reached the dialog's root and nothing in the plate,
    /// `other` for any other press, `none` when no press was delivered.
    pub fn pressed(&self) -> &'static str {
        let Some((root, dialog)) = self.dialog() else {
            return "none";
        };
        let hits = &self.presses.0;
        if hits.is_empty() {
            return "none";
        }
        let title = self.first_text_under(dialog.plate);
        let holds_title = |hit: Entity| {
            title.is_some_and(|title| {
                title == hit || self.parents.iter_ancestors(title).any(|up| up == hit)
            })
        };
        if hits.iter().all(|hit| *hit == root) {
            "backdrop"
        } else if !hits.contains(&root) && hits.iter().any(|hit| holds_title(*hit)) {
            "title"
        } else {
            "other"
        }
    }

    /// The first text node under `entity`, depth first.
    fn first_text_under(&self, entity: Entity) -> Option<Entity> {
        if self.texts.contains(entity) {
            return Some(entity);
        }
        self.children
            .get(entity)
            .ok()?
            .iter()
            .find_map(|child| self.first_text_under(*child))
    }

    /// What a key shows.
    pub fn key_seen(&self, key: Entity) -> Option<KeySeen> {
        let (hovered, pressed, ring) = self.state.get(key).ok()?;
        Some(KeySeen {
            hovered: hovered.get(),
            pressed,
            focused: self.focus.get() == Some(key),
            ring,
        })
    }

    /// Whether the pointer is over a row, and whether its hover outline is drawn.
    pub fn row_hover(&self, row: Entity) -> (bool, bool) {
        self.state
            .get(row)
            .map_or((false, false), |(hovered, _, outline)| {
                (hovered.get(), outline)
            })
    }

    /// The words of the menu dialog's status line, if the dialog has one.
    pub fn status(&self) -> Option<String> {
        self.statuses.iter().next().map(|text| text.0.clone())
    }

    /// The one menu list on the page, if there is one.
    pub fn list(&self) -> Option<ListView> {
        let (root, selection) = self.lists.iter().next()?;
        let rows: Vec<Entity> = self
            .children
            .get(root)
            .into_iter()
            .flatten()
            .copied()
            .filter(|child| self.rows.contains(*child))
            .collect();
        let available = rows
            .iter()
            .copied()
            .filter(|row| matches!(self.rows.get(*row), Ok(false)))
            .collect();
        Some(ListView {
            root,
            selection: selection.0,
            rows,
            available,
        })
    }

    /// The dialog the page shows, if there is one.
    pub fn dialog(&self) -> Option<(Entity, GalleryDialog)> {
        self.dialogs
            .iter()
            .next()
            .map(|(root, dialog)| (root, *dialog))
    }

    /// The key of the statement dialog marked `which`.
    pub fn statement_key(&self, which: StatementKey) -> Option<Entity> {
        self.answers
            .iter()
            .find(|(_, key)| **key == which)
            .map(|(entity, _)| entity)
    }

    /// Whether `entity` is the dialog's root or lies under it.
    pub fn inside_dialog(&self, entity: Entity) -> bool {
        let Some((root, _)) = self.dialog() else {
            return false;
        };
        entity == root
            || self
                .parents
                .iter_ancestors(entity)
                .any(|parent| parent == root)
    }

    /// The extent of the page's content and the window's size, once every root
    /// of the page has been laid out. The extent is each root's `content_size`:
    /// the right and bottom edges of everything the root holds, which exceed the
    /// root's own size when the content overflows it.
    pub fn fit(&self) -> Option<Fit> {
        let window = self.windows.single().ok()?;
        let window = Vec2::new(window.width(), window.height());
        let mut content = Vec2::ZERO;
        let mut found = false;
        for node in &self.roots {
            if node.is_empty() {
                return None;
            }
            found = true;
            content = content.max(node.content_size() * node.inverse_scale_factor());
        }
        found.then_some(Fit { content, window })
    }
}
