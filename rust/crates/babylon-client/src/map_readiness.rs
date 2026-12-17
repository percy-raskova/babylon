//! The agitation readiness lens of the World map (PER-56, PER-403).
//!
//! The lens answers "Where are people ready to act with us, and how ready?". It reads the rows
//! of readiness on the committed organizer view of the live period: an H3 cell, the class the
//! agitation addressed, and the units standing, from 1 to 16. It draws each cell's hexagon over
//! the county slabs in one of five hard bands, by the highest class standing there.
//!
//! A cell the view names no row for holds no readiness in our book, so it gets no hexagon. A
//! campaign with no organizer's view, and a period the view is not of, are stated as not known
//! and draw nothing (UI-07).
use super::{MapGeometry, MapLegend, BASE_HEIGHT, MAP_LAYER};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::map_economy_lens::MapLens;
use crate::navigation::{Navigation, Workspace};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverUiState;
use crate::organizer::OrganizerClient;
use babylon_kernel::{transcendental, H3CellId};
use babylon_practice_contract::{
    OrganizerView, ReadinessRow, AGITATION_FADE_DIVISOR, AGITATION_NEIGHBOUR_UNITS,
    AGITATION_READINESS_CAP, AGITATION_SITE_UNITS,
};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::SystemParam;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The key that chooses the lens, as its control and its help text name it.
pub(crate) const KEY_LABEL: &str = "Readiness [8]";

/// What the lens shows and how to read it, for the lens help text.
pub(crate) fn help() -> String {
    format!(
        "OUR ORGANIZATION'S VIEW | agitation readiness | key 8\nEach hexagon is one H3 cell at resolution 7 that holds readiness, in the band of its highest class: 1, 2-3, 4-6, 7-9 or 10-{AGITATION_READINESS_CAP}. Agitating a cell adds {AGITATION_SITE_UNITS} there and {AGITATION_NEIGHBOUR_UNITS} at each neighbour. Each period a stock loses one part in {AGITATION_FADE_DIVISOR}, and never less than one unit. Nothing goes above {AGITATION_READINESS_CAP}. A cell with no hexagon holds none. Point at a cell or click it to read each class."
    )
}

/// One of the five hard bands of readiness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Band {
    One,
    TwoToThree,
    FourToSix,
    SevenToNine,
    TenToSixteen,
}

impl Band {
    pub(crate) const ALL: [Self; 5] = [
        Self::One,
        Self::TwoToThree,
        Self::FourToSix,
        Self::SevenToNine,
        Self::TenToSixteen,
    ];

    /// The band of `units`, or `None` for no units: a cell with none has no band.
    pub(crate) const fn of(units: u32) -> Option<Self> {
        match units {
            0 => None,
            1 => Some(Self::One),
            2..=3 => Some(Self::TwoToThree),
            4..=6 => Some(Self::FourToSix),
            7..=9 => Some(Self::SevenToNine),
            _ => Some(Self::TenToSixteen),
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::One => "1",
            Self::TwoToThree => "2-3",
            Self::FourToSix => "4-6",
            Self::SevenToNine => "7-9",
            Self::TenToSixteen => "10-16",
        }
    }

    pub(crate) const fn color(self) -> Color {
        theme::READINESS_BANDS[self as usize]
    }
}

/// A point of latitude and longitude, in degrees, as metres of the atlas's projection:
/// EPSG:5070, the Albers equal-area conic of the conterminous United States on GRS80.
#[allow(
    clippy::many_single_char_names,
    reason = "the names are those of the projection's published formulas"
)]
pub(crate) fn albers_conus(latitude: f64, longitude: f64) -> [f64; 2] {
    const SEMI_MAJOR: f64 = 6_378_137.0;
    const FLATTENING: f64 = 1.0 / 298.257_222_101;
    let e2 = FLATTENING * (2.0 - FLATTENING);
    let e = e2.sqrt();
    let q = |phi: f64| {
        let sin = phi.sin();
        (1.0 - e2)
            * (sin / (1.0 - e2 * sin * sin)
                - transcendental::ln((1.0 - e * sin) / (1.0 + e * sin)) / (2.0 * e))
    };
    let m = |phi: f64| phi.cos() / (1.0 - e2 * phi.sin().powi(2)).sqrt();
    let (first, second) = (29.5_f64.to_radians(), 45.5_f64.to_radians());
    let n = (m(first).powi(2) - m(second).powi(2)) / (q(second) - q(first));
    let c = m(first).powi(2) + n * q(first);
    let rho = |phi: f64| SEMI_MAJOR * (c - n * q(phi)).sqrt() / n;
    let theta = n * (longitude + 96.0).to_radians();
    let radius = rho(latitude.to_radians());
    [
        radius * theta.sin(),
        rho(23.0_f64.to_radians()) - radius * theta.cos(),
    ]
}

/// What one cell holds: each class standing there, and the most units of any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CellReading {
    pub(crate) rows: Vec<ReadinessRow>,
    pub(crate) top: u32,
}

/// The rows by cell, in cell order.
pub(crate) fn cell_readings(rows: &[ReadinessRow]) -> BTreeMap<u64, CellReading> {
    let mut cells: BTreeMap<u64, CellReading> = BTreeMap::new();
    for row in rows {
        let reading = cells.entry(row.cell).or_insert(CellReading {
            rows: Vec::new(),
            top: 0,
        });
        reading.top = reading.top.max(row.units);
        reading.rows.push(*row);
    }
    cells
}

/// Why the lens has no rows to read.
enum NotKnown {
    NoView,
    OtherPeriod { viewed: u64, of: u64 },
}

/// Our organization's view of the viewed period, or why the lens cannot read one.
fn our_view<'a>(
    organizer: Option<&'a OrganizerClient>,
    session: &ObserverSession,
) -> Result<&'a OrganizerView, NotKnown> {
    let view = organizer
        .and_then(|client| client.view_in(session))
        .ok_or(NotKnown::NoView)?;
    if view.period == session.viewed_tick {
        Ok(view)
    } else {
        Err(NotKnown::OtherPeriod {
            viewed: session.viewed_tick,
            of: view.period,
        })
    }
}

/// The first line of the legend: what the lens reads, or why it reads nothing.
pub(crate) fn legend_words(
    organizer: Option<&OrganizerClient>,
    session: &ObserverSession,
) -> String {
    match our_view(organizer, session) {
        Ok(view) => format!(
            "Agitation readiness | our organization | read at period {} | units of {AGITATION_READINESS_CAP}, the highest class in each cell\nBands: ",
            view.period
        ),
        Err(NotKnown::NoView) => "Agitation readiness | not known: this campaign has no organizer's view, so no organization's readiness is disclosed here.".into(),
        Err(NotKnown::OtherPeriod { viewed, of }) => format!(
            "Agitation readiness | not known for period {viewed}: our organization's view is of period {of}. Return Live to read it."
        ),
    }
}

/// The cell the pointer is on and the cell that was clicked.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReadinessFocus {
    pub(crate) hovered: Option<u64>,
    pub(crate) selected: Option<u64>,
}

fn class_words(target: [u8; 32]) -> String {
    format!(
        "class {:02x}{:02x}{:02x}{:02x}",
        target[0], target[1], target[2], target[3]
    )
}

/// The last line of the legend: the cell that is read, with each class standing there. The
/// view names a class only by its identity, so the line gives its first four bytes.
pub(crate) fn readout(
    organizer: Option<&OrganizerClient>,
    session: &ObserverSession,
    focus: &ReadinessFocus,
) -> String {
    let Ok(view) = our_view(organizer, session) else {
        return String::new();
    };
    let cells = cell_readings(&view.agitation_readiness);
    if cells.is_empty() {
        return "\nNo readiness stands in any cell: our agitation has raised none, or it has faded.".into();
    }
    let read = focus
        .hovered
        .or(focus.selected)
        .and_then(|cell| Some((cell, cells.get(&cell)?)));
    let Some((cell, reading)) = read else {
        return format!(
            "\n{} {} readiness. Point at a cell or click it to read it. A cell with no hexagon holds none.",
            cells.len(),
            if cells.len() == 1 { "cell holds" } else { "cells hold" }
        );
    };
    let mut text = match H3CellId::try_from(cell) {
        Ok(id) => format!("\nCELL {id} · H3 resolution {}", id.resolution()),
        Err(_) => format!("\nCELL {cell:x} · not a canonical H3 cell"),
    };
    for row in &reading.rows {
        let _ = write!(
            text,
            " · {}: {} of {AGITATION_READINESS_CAP}",
            class_words(row.target),
            row.units
        );
    }
    text
}

/// One drawn cell: its H3 identity and the material of its boundary.
#[derive(Component)]
pub(crate) struct ReadinessCell {
    pub(crate) cell: u64,
    outline: Handle<StandardMaterial>,
}

/// A band's label, or the readout, as a span of the legend.
#[derive(Component)]
enum LegendSpan {
    Band,
    Readout,
}

#[derive(SystemParam)]
struct LensInput<'w> {
    ui: Res<'w, ObserverUiState>,
    organizer: Option<Res<'w, OrganizerClient>>,
    session: Res<'w, ObserverSession>,
    geometry: Res<'w, MapGeometry>,
    view: Navigation<'w>,
}

impl LensInput<'_> {
    fn shows(&self) -> bool {
        self.ui.lens == MapLens::Readiness && self.view.workspace() == Some(Workspace::Map)
    }

    fn changed(&self) -> bool {
        self.ui.is_changed()
            || self.session.is_changed()
            || self.geometry.is_changed()
            || self.view.is_changed()
            || self
                .organizer
                .as_ref()
                .is_some_and(DetectChanges::is_changed)
    }
}

/// The cell's boundary on the scene, with its centre.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the cast feeds display geometry: a metre of the atlas is far below a pixel"
)]
fn hexagon(cell: H3CellId, origin: Vec2) -> (Vec3, Vec<Vec3>) {
    let corners: Vec<Vec3> = cell
        .boundary_degrees()
        .as_slice()
        .iter()
        .map(|[latitude, longitude]| {
            let [x, y] = albers_conus(*latitude, *longitude);
            super::scene_point(Vec2::new(x as f32, y as f32), origin, 0.0)
        })
        .collect();
    let centre = corners.iter().sum::<Vec3>()
        / f32::from(u8::try_from(corners.len().max(1)).unwrap_or(u8::MAX));
    (
        centre,
        corners.into_iter().map(|corner| corner - centre).collect(),
    )
}

/// The filled cell as a fan about its centre, and its boundary as line segments.
#[allow(
    clippy::cast_possible_truncation,
    reason = "a cell has at most ten corners"
)]
fn hexagon_meshes(corners: &[Vec3]) -> (Mesh, Mesh) {
    let count = corners.len() as u32;
    let mut positions = vec![[0.0, 0.0, 0.0]];
    positions.extend(corners.iter().map(Vec3::to_array));
    let mut fan = Vec::new();
    let mut edges = Vec::new();
    for index in 0..count {
        let next = (index + 1) % count;
        fan.extend([0, index + 1, next + 1]);
        edges.extend([corners[index as usize], corners[next as usize]]);
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    let fill = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(fan));
    let outline = Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            edges
                .into_iter()
                .map(|point| (point + Vec3::Y * 0.2).to_array())
                .collect::<Vec<_>>(),
        );
    (fill, outline)
}

#[derive(SystemParam)]
struct Drawing<'w, 's> {
    commands: Commands<'w, 's>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    focus: ResMut<'w, ReadinessFocus>,
    cells: Query<'w, 's, Entity, With<ReadinessCell>>,
}

fn spawn_cell(drawing: &mut Drawing, cell: H3CellId, band: Band, origin: Vec2) {
    let (centre, corners) = hexagon(cell, origin);
    let (fill, edge) = hexagon_meshes(&corners);
    let outline = drawing.materials.add(StandardMaterial {
        base_color: theme::INK,
        unlit: true,
        ..default()
    });
    let fill_material = drawing.materials.add(StandardMaterial {
        base_color: band.color(),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    drawing
        .commands
        .spawn((
            Mesh3d(drawing.meshes.add(fill)),
            MeshMaterial3d(fill_material),
            Transform::from_translation(centre + Vec3::Y * (BASE_HEIGHT + 0.6)),
            RenderLayers::layer(MAP_LAYER),
            ReadinessCell {
                cell: cell.as_u64(),
                outline: outline.clone(),
            },
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ))
        .with_child((
            Mesh3d(drawing.meshes.add(edge)),
            MeshMaterial3d(outline),
            RenderLayers::layer(MAP_LAYER),
            Pickable::IGNORE,
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ))
        .observe(hover_cell)
        .observe(leave_cell)
        .observe(select_cell);
}

/// Draws the cells of the view when the lens shows, and removes them when it does not or when
/// the rows or the scene change.
fn sync_cells(
    input: LensInput,
    mut drawing: Drawing,
    mut drawn: Local<Option<(Vec<ReadinessRow>, Vec2)>>,
) {
    if !input.changed() {
        return;
    }
    let wanted = input
        .shows()
        .then(|| our_view(input.organizer.as_deref(), &input.session).ok())
        .flatten()
        .map(|view| (view.agitation_readiness.clone(), input.geometry.origin));
    if *drawn == wanted {
        return;
    }
    for entity in &drawing.cells {
        drawing.commands.entity(entity).despawn();
    }
    let cells = wanted
        .as_ref()
        .map(|(rows, _)| cell_readings(rows))
        .unwrap_or_default();
    for (cell, reading) in &cells {
        let (Ok(id), Some(band)) = (H3CellId::try_from(*cell), Band::of(reading.top)) else {
            continue;
        };
        spawn_cell(&mut drawing, id, band, input.geometry.origin);
    }
    let kept = |cell: Option<u64>| cell.filter(|cell| cells.contains_key(cell));
    let focus = ReadinessFocus {
        hovered: kept(drawing.focus.hovered),
        selected: kept(drawing.focus.selected),
    };
    drawing.focus.set_if_neq(focus);
    *drawn = wanted;
}

fn hover_cell(
    over: On<PointerOver>,
    cells: Query<&ReadinessCell>,
    navigation: Navigation,
    mut focus: ResMut<ReadinessFocus>,
) {
    if !navigation.world_takes_input() {
        return;
    }
    if let Ok(cell) = cells.get(over.entity) {
        if focus.hovered != Some(cell.cell) {
            focus.hovered = Some(cell.cell);
        }
    }
}

fn leave_cell(
    out: On<PointerOut>,
    cells: Query<&ReadinessCell>,
    mut focus: ResMut<ReadinessFocus>,
) {
    if cells
        .get(out.entity)
        .is_ok_and(|cell| focus.hovered == Some(cell.cell))
    {
        focus.hovered = None;
    }
}

fn select_cell(
    click: On<PointerClick>,
    cells: Query<&ReadinessCell>,
    navigation: Navigation,
    mut focus: ResMut<ReadinessFocus>,
) {
    if click.button != PointerButton::Primary || !navigation.world_takes_input() {
        return;
    }
    if let Ok(cell) = cells.get(click.entity) {
        if focus.selected != Some(cell.cell) {
            focus.selected = Some(cell.cell);
        }
    }
}

/// The boundary of the clicked cell and of the cell under the pointer stand out.
fn paint_focus(
    focus: Res<ReadinessFocus>,
    cells: Query<&ReadinessCell>,
    added: Query<(), Added<ReadinessCell>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !focus.is_changed() && added.is_empty() {
        return;
    }
    for cell in &cells {
        let color = if focus.selected == Some(cell.cell) {
            theme::PAPER
        } else if focus.hovered == Some(cell.cell) {
            theme::BLUE
        } else {
            theme::INK
        };
        if let Some(mut material) = materials.get_mut(&cell.outline) {
            if material.base_color != color {
                material.base_color = color;
            }
        }
    }
}

type Legends<'w, 's> =
    Query<'w, 's, (Entity, &'static mut Text, &'static TextFont), With<MapLegend>>;

/// Writes the legend while the lens is chosen: its first line, one span for each band in the
/// band's colour, and the readout. The spans leave with the lens.
fn paint_legend(
    input: LensInput,
    focus: Res<ReadinessFocus>,
    mut commands: Commands,
    mut legends: Legends,
    mut spans: Query<(Entity, &LegendSpan, &mut TextSpan, &ChildOf)>,
    new_legends: Query<(), Added<MapLegend>>,
) {
    if !input.changed() && !focus.is_changed() && new_legends.is_empty() {
        return;
    }
    if input.ui.lens != MapLens::Readiness {
        for (entity, ..) in &spans {
            commands.entity(entity).despawn();
        }
        return;
    }
    let organizer = input.organizer.as_deref();
    let known = our_view(organizer, &input.session).is_ok();
    let words = readout(organizer, &input.session, &focus);
    for (legend, mut text, font) in &mut legends {
        text.set_if_neq(Text::new(legend_words(organizer, &input.session)));
        let mut has_spans = false;
        for (entity, span, mut content, parent) in &mut spans {
            if parent.parent() != legend {
                continue;
            }
            has_spans = true;
            if !known {
                commands.entity(entity).despawn();
            } else if matches!(span, LegendSpan::Readout) && content.0 != words {
                content.0.clone_from(&words);
            }
        }
        if has_spans || !known {
            continue;
        }
        commands.entity(legend).with_children(|line| {
            for band in Band::ALL {
                line.spawn((
                    TextSpan::new(format!("{}  ", band.label())),
                    font.clone(),
                    TextColor(band.color()),
                    LegendSpan::Band,
                ));
            }
            line.spawn((
                TextSpan::new(words.clone()),
                font.clone(),
                TextColor(theme::PAPER),
                LegendSpan::Readout,
            ));
        });
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<ReadinessFocus>().add_systems(
        Update,
        (sync_cells, paint_focus, paint_legend)
            .chain()
            .in_set(ObserverSet::Paint)
            .after(super::update_observation),
    );
}

#[cfg(test)]
#[path = "map_readiness_tests.rs"]
mod tests;
