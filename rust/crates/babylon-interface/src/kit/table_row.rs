//! A row of a table that can be pressed.

use bevy::input_focus::tab_navigation::TabIndex;
use bevy::input_focus::{InputFocus, InputFocusVisible};
use bevy::picking::hover::Hovered;
use bevy::picking::Pickable;
use bevy::prelude::{
    AlignItems, Commands, Component, Entity, Has, Node, Outline, Query, Res, UiRect, Val, With,
};
use bevy::text::{LineBreak, TextLayout};
use bevy::ui::{FocusPolicy, Overflow, Pressed};
use bevy::ui_widgets::Button;

use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, ThemedBackground, ThemedBorder, ThemedOutline,
    TypeStyle, SPACE_2, SPACE_8, STROKE_FRAME, STROKE_HAIR,
};

/// The marker of a row.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct TableRow;

/// Put on the row whose subject shows beside the table.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct RowChosen;

/// The room that a cell takes in its row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CellRoom {
    /// This many pixels, so that the cells of a table stand under one another.
    Px(f32),
    /// What the other cells leave.
    Rest,
    /// As much as its words need.
    Words,
    /// As much as its words need where the row has it. In a narrower row they are cut at the edge.
    WordsCut,
}

/// One cell of a row, or of the heading over a table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableCell<'a> {
    /// How wide it is.
    pub room: CellRoom,
    /// How its words are set.
    pub style: TypeStyle,
    /// Their colour.
    pub ink: ColorToken,
    /// Its words.
    pub words: &'a str,
}

/// The entities of a spawned row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRowSlots {
    /// The row itself.
    pub root: Entity,
    /// The text of each cell, in the order given. The caller changes its `Text` and its `ThemedText`.
    pub cells: Vec<Entity>,
}

/// What a row stands on: the face of its table, seen at rest.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub(super) struct Ground(ColorToken);

fn cells(
    commands: &mut Commands,
    (theme, fonts): (&Theme, &InterfaceFonts),
    row: Entity,
    cells: &[TableCell<'_>],
) -> Vec<Entity> {
    cells
        .iter()
        .map(|cell| {
            let words = commands
                .spawn((
                    text::text(theme, fonts, cell.style, cell.ink, cell.words),
                    // A cell is one line: what has no room is cut at its edge and never pushes the next row down.
                    TextLayout::linebreak(LineBreak::NoWrap),
                    Pickable::IGNORE,
                    FocusPolicy::Pass,
                ))
                .id();
            let (basis, grow, shrink) = match cell.room {
                CellRoom::Px(width) => (Val::Px(width), 0.0, 0.0),
                CellRoom::Rest => (Val::Px(0.0), 1.0, 0.0),
                CellRoom::Words => (Val::Auto, 0.0, 0.0),
                CellRoom::WordsCut => (Val::Auto, 0.0, 1.0),
            };
            let place = commands
                .spawn((
                    Node {
                        flex_basis: basis,
                        flex_grow: grow,
                        flex_shrink: shrink,
                        min_width: Val::Px(0.0),
                        overflow: Overflow::clip(),
                        ..Node::default()
                    },
                    Pickable::IGNORE,
                    FocusPolicy::Pass,
                ))
                .add_child(words)
                .id();
            commands.entity(row).add_child(place);
            words
        })
        .collect()
}

fn line(height: f32) -> Node {
    Node {
        height: Val::Px(height),
        padding: UiRect::horizontal(Val::Px(SPACE_8)),
        border: UiRect::bottom(Val::Px(STROKE_HAIR)),
        column_gap: Val::Px(SPACE_8),
        align_items: AlignItems::Center,
        flex_shrink: 0.0,
        ..Node::default()
    }
}

/// Spawns a row `height` pixels high over a table's face of `ground` and returns its slots.
///
/// The row is Bevy's headless `Button`, as the key is: it sends `Activate` on a click, on Enter and on Space, and it
/// takes keyboard focus where an ancestor carries a `TabGroup`. A hair line divides it from the next one. It lights up
/// under the pointer, and [`RowChosen`] keeps it lit with a gold line under it.
pub fn table_row(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    (height, ground): (f32, ColorToken),
    content: &[TableCell<'_>],
) -> TableRowSlots {
    let root = commands
        .spawn((
            TableRow,
            Ground(ground),
            Button,
            Hovered::default(),
            TabIndex(0),
            line(height),
            themed::background(theme, ground),
            themed::border(theme, ThemedBorder::all(ColorToken::Chrome4)),
        ))
        .id();
    let cells = cells(commands, (theme, fonts), root, content);
    TableRowSlots { root, cells }
}

/// Spawns the heading over a table, its cells as wide as the rows' under it, and returns its slots. It cannot be
/// pressed.
pub fn table_heading(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    height: f32,
    content: &[TableCell<'_>],
) -> TableRowSlots {
    let root = commands
        .spawn((
            line(height),
            themed::border(theme, ThemedBorder::all(ColorToken::Chrome4)),
            Pickable::IGNORE,
        ))
        .id();
    let cells = cells(commands, (theme, fonts), root, content);
    TableRowSlots { root, cells }
}

/// What the look system reads and paints of a row.
type RowItem = (
    Entity,
    &'static Ground,
    &'static Hovered,
    Has<Pressed>,
    Has<RowChosen>,
    Has<ThemedOutline>,
    &'static mut ThemedBackground,
    &'static mut ThemedBorder,
);

/// Sets every row's look from its hover, press, focus and choice in one frame.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub(super) fn apply_row_looks(
    mut commands: Commands,
    theme: Res<Theme>,
    focus: Res<InputFocus>,
    focus_visible: Res<InputFocusVisible>,
    mut rows: Query<RowItem, With<TableRow>>,
) {
    for (entity, ground, hovered, pressed, chosen, ringed, mut face, mut edge) in &mut rows {
        let next = if pressed {
            ColorToken::Well
        } else if chosen || hovered.get() {
            ColorToken::PlateRaised
        } else {
            ground.0
        };
        if face.0 != next {
            face.0 = next;
        }
        let next = ThemedBorder::all(if chosen {
            ColorToken::Gold
        } else {
            ColorToken::Chrome4
        });
        if *edge != next {
            *edge = next;
        }
        let ring = focus_visible.0 && focus.get() == Some(entity);
        if ring && !ringed {
            // The ring stands inside the row, which its neighbours touch. A page may lay its rows anew in the same frame.
            commands.entity(entity).try_insert(themed::outline(
                &theme,
                ColorToken::Gold,
                STROKE_FRAME,
                -SPACE_2,
            ));
        } else if !ring && ringed {
            commands
                .entity(entity)
                .try_remove::<(ThemedOutline, Outline)>();
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::input_focus::{InputFocus, InputFocusVisible};
    use bevy::picking::hover::Hovered;
    use bevy::prelude::{App, ChildOf, Entity, On, Outline, ResMut, Resource, Val};
    use bevy::ui::Pressed;
    use bevy::ui_widgets::Activate;

    use super::{table_heading, table_row, CellRoom, RowChosen, TableCell, TableRowSlots};
    use crate::kit::test_support;
    use crate::theme::{ColorToken, ThemedBackground, ThemedBorder, TypeStyle};

    const CELLS: [TableCell<'static>; 2] = [
        TableCell {
            room: CellRoom::Px(80.0),
            style: TypeStyle::ReadoutXs,
            ink: ColorToken::Ink,
            words: "$1.2tn",
        },
        TableCell {
            room: CellRoom::Rest,
            style: TypeStyle::BodySm,
            ink: ColorToken::InkMuted,
            words: "Sold more",
        },
    ];

    fn row(app: &mut App) -> TableRowSlots {
        test_support::spawn_with(app, |commands, theme, fonts| {
            table_row(commands, theme, fonts, (30.0, ColorToken::Plate), &CELLS)
        })
    }

    fn face(app: &App, row: &TableRowSlots) -> (ColorToken, ColorToken) {
        let row = app.world().entity(row.root);
        (
            row.get::<ThemedBackground>().expect("a face").0,
            row.get::<ThemedBorder>().expect("a line").bottom,
        )
    }

    #[test]
    fn a_row_lights_up_under_the_pointer_and_stays_lit_while_it_is_the_choice() {
        let mut app = test_support::kit_plugin_app();
        let slots = row(&mut app);
        app.update();
        assert_eq!(face(&app, &slots), (ColorToken::Plate, ColorToken::Chrome4));
        app.world_mut().entity_mut(slots.root).insert(Hovered(true));
        app.update();
        assert_eq!(
            face(&app, &slots),
            (ColorToken::PlateRaised, ColorToken::Chrome4)
        );
        app.world_mut().entity_mut(slots.root).insert(Pressed);
        app.update();
        assert_eq!(face(&app, &slots).0, ColorToken::Well);
        app.world_mut()
            .entity_mut(slots.root)
            .remove::<Pressed>()
            .insert((Hovered(false), RowChosen));
        app.update();
        assert_eq!(
            face(&app, &slots),
            (ColorToken::PlateRaised, ColorToken::Gold)
        );
    }

    #[test]
    fn the_ring_shows_only_while_the_keyboard_is_on_the_row() {
        let mut app = test_support::kit_plugin_app();
        let slots = row(&mut app);
        let ringed = |app: &App| app.world().entity(slots.root).contains::<Outline>();
        app.update();
        assert!(!ringed(&app));
        app.world_mut()
            .insert_resource(InputFocus::from_entity(slots.root));
        app.world_mut().insert_resource(InputFocusVisible(true));
        app.update();
        app.update();
        assert!(ringed(&app));
        app.world_mut().insert_resource(InputFocusVisible(false));
        app.update();
        app.update();
        assert!(!ringed(&app));
    }

    #[derive(Resource, Default)]
    struct Heard(usize);

    #[test]
    fn a_heading_and_its_rows_have_cells_of_one_width_and_only_the_row_answers() {
        let mut app = test_support::kit_plugin_app();
        app.init_resource::<Heard>();
        let slots = row(&mut app);
        let heading = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            table_heading(commands, theme, fonts, 22.0, &CELLS)
        });
        app.world_mut().entity_mut(slots.root).observe(
            |_: On<Activate>, mut heard: ResMut<Heard>| {
                heard.0 += 1;
            },
        );
        let world = app.world();
        for (own, over) in slots.cells.iter().zip(&heading.cells) {
            let place = |words: Entity| {
                let parent = world
                    .entity(words)
                    .get::<ChildOf>()
                    .expect("a cell")
                    .parent();
                let node = test_support::node_of(world, parent);
                (node.width, node.flex_grow)
            };
            assert_eq!(place(*own), place(*over));
        }
        assert_eq!(
            test_support::node_of(world, slots.root).height,
            Val::Px(30.0)
        );
        app.world_mut().trigger(Activate { entity: slots.root });
        assert_eq!(app.world().resource::<Heard>().0, 1);
    }
}
