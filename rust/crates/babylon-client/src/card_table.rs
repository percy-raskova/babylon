//! The card table: a hand and a turn, laid over the plate where the people stand.
//!
//! It is a window of its own, opened by `--card-table`, on made-up numbers. No campaign, runtime
//! or database stands behind it, and it saves nothing. It exists to find out whether a turn is
//! fun before the real cards are written.
//!
//! - `babylon-card-table` holds the rules. This module asks them and never works one out.
//! - The board is the plate of [`crate::classes`]. [`county`] writes the made-up groups as the
//!   reading a committed turn gives, so the made-up board and the real one are the same code.
//! - [`ground`] says where each group's pull puts it, and bends and inks the well of each side.
//! - [`play`] takes what the player asks and plays back what happened.
//! - [`aim`] points a card at a group or a tie, and moves the parts of the board after a play.
//! - [`hear`] sounds what happens, with the game's own recordings.
//! - [`lay`] lays the hand, and [`panels`] prints the situation and the next steps of the other
//!   side. Both print with [`press`].

mod aim;
mod county;
mod fit;
mod ground;
mod hear;
mod lay;
mod panels;
mod play;
mod press;
mod ties;
mod words;

use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::ui::UiSystems;
use bevy::window::PrimaryWindow;

use crate::class_graph::read::ClassGraphReading;
use crate::classes::standing::MadeUpPlate;
use crate::classes::ClassesPlugin;
use crate::kit_surface::KitClientPlugin;
use crate::navigation::NavigationPlugin;
use crate::observer_io::ObserverSet;
use crate::observer_ui::{self, ObserverViewport};
use crate::visual_assets::VisualAssetsPlugin;

/// The steps of the table in one frame.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum TableSet {
    /// The player's hands.
    Ask,
    /// The rules, and the next thing to show.
    Play,
    /// The cards and the words.
    Lay,
}

/// The room of the table's parts round the board, in logical pixels.
const LEFT: f32 = 258.0;
const RIGHT: f32 = 262.0;
const FOOT: f32 = 252.0;

/// The window the table is drawn for. A larger or a smaller one shows the same table, larger or
/// smaller, so what fits here fits everywhere.
const PAGE: Vec2 = Vec2::new(1600.0, 900.0);

/// The window, in the pixels of the page the table is laid out on.
#[derive(SystemParam)]
struct Page<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
}

impl Page<'_, '_> {
    /// How many times larger than the page the window shows it.
    fn times(&self) -> Option<f32> {
        let size = self.windows.single().ok()?.size();
        let times = (size / PAGE).min_element();
        (times > 0.0).then_some(times)
    }

    fn size(&self) -> Option<Vec2> {
        Some(self.windows.single().ok()?.size() / self.times()?)
    }

    fn pointer(&self) -> Option<Vec2> {
        Some(self.windows.single().ok()?.cursor_position()? / self.times()?)
    }
}

/// Installs the table in an app that has Bevy's own plugins.
pub fn install(app: &mut App, seed: Option<String>) {
    log::info!("babylon-client starting (card table)");
    app.configure_sets(
        Update,
        (
            ObserverSet::Input,
            ObserverSet::Receive,
            ObserverSet::Install,
            ObserverSet::Paint,
        )
            .chain(),
    )
    .configure_sets(
        Update,
        (TableSet::Ask, TableSet::Play, TableSet::Lay)
            .chain()
            .after(ObserverSet::Install)
            .before(ObserverSet::Paint),
    )
    .add_plugins((
        NavigationPlugin,
        KitClientPlugin::default(),
        VisualAssetsPlugin,
        ClassesPlugin,
    ));
    NavigationPlugin::start_on_the_plate(app);
    let table = play::Table::open(seed.unwrap_or_else(play::seed_from_the_clock));
    app.insert_resource(MadeUpPlate)
        .insert_resource(ClassGraphReading::made_up(county::graph(&table.board)))
        .insert_resource(ClearColor(crate::observer_theme::INK))
        .insert_resource(table)
        .add_systems(Startup, eye)
        .add_systems(Update, make_room.before(ObserverSet::Input))
        .add_systems(
            PostUpdate,
            observer_ui::apply_fonts.before(UiSystems::Content),
        );
    play::install(app);
    aim::install(app);
    ground::install(app);
    hear::install(app);
    lay::install(app);
}

/// The camera that draws the cards and the words, over the camera of the board.
fn eye(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Camera {
            order: 10,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        RenderLayers::layer(31),
        IsDefaultUiCamera,
    ));
}

/// Gives the board what the cards leave of the window.
fn make_room(page: Page, mut scale: ResMut<UiScale>, mut board: ResMut<ObserverViewport>) {
    let (Some(size), Some(times)) = (page.size(), page.times()) else {
        return;
    };
    if scale.0.to_bits() != times.to_bits() {
        scale.0 = times;
    }
    let room = Rect::new(LEFT, 0.0, size.x - RIGHT, size.y - FOOT);
    let room = Rect::from_corners(room.min * times, room.max * times);
    let next = (room.width() > 80.0 && room.height() > 80.0).then_some(room);
    if board.0 != next {
        board.0 = next;
    }
}
