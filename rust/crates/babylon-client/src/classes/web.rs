//! The third side of the class plate, drawn: a place and its gates to every other (ADR522).
//!
//! The people of the place stand in the middle, one ball for each class. A gate at the rim leads
//! to each of the ten places it is tied to most, in the order a compass turns past them, and the
//! regions abroad and what stands in no one place come last. A line is as wide as what went both
//! ways. [`super::ties`] holds the numbers and [`super::ties_read`] reads them; this module draws
//! and names them and computes none.

use std::f32::consts::{PI, TAU};

use babylon_interface::kit::key::KeyKind;
use babylon_interface::kit::{
    card_table, key, TooltipAnchor, TooltipBodyRequested, TooltipKey, TooltipState, TooltipSystems,
};
use babylon_interface::theme::{
    text, ColorToken, InterfaceFonts, Theme, ThemedBackground, TypeStyle, SPACE_4, SPACE_8,
};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::observer_reader::ClassRelation;
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::SystemParam;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;
use bevy::window::PrimaryWindow;

use super::labels;
use super::scene::{self, ClassesCamera};
use super::standing::{self, FRONT, PLATE_REACH};
use super::ties::{BothWays, Gate, People, Ties, Use};
use super::ties_read::{self, TiesReading, WebCounty};
use super::{mapping, wells, ClassesCommand, ClassesScene};
use crate::atlas::CountyAtlas;
use crate::class_graph::read;
use crate::class_layout::LayoutPositions;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::human_numbers;
use crate::navigation::{ClassesPlate, Navigation};
use crate::observer_io::ObserverSet;
use crate::observer_map3d::money_map::rail;
use crate::observer_map3d::CLASSES_LAYER;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverViewport;
use crate::tooltip::{self, Composed, Span};

/// The words of the key that turns the plate to its next side.
const TURN_LABEL: &str = "The county's body [G]";
/// The words of the key that leads back to the player's own county.
const HOME_LABEL: &str = "Back to Wayne County";
/// The name of the box that says how to read the plate.
const HOW_TO: &str = "How to read this";
/// The gates of a list box, before it sums the rest.
const LISTED: usize = 12;

/// The largest ball of people, were every person of the place in it.
const EVERYONE_RADIUS: f32 = 1.5;
/// The least ball, so that no class of people is lost.
const LEAST_RADIUS: f32 = 0.12;
/// Where the lines of the gates begin, clear of the people.
const MIDDLE_REACH: f32 = 3.2;
/// The radius of the thinnest and of the widest line.
const LINE_RADIUS: (f32, f32) = (0.02, 0.24);
/// How far apart the line of the money and the line of the goods run.
const LINE_APART: f32 = 0.3;
/// Half the width of a gate, its height and the radius of its posts.
const GATE_HALF: f32 = 0.62;
const GATE_HEIGHT: f32 = 1.1;
const POST_RADIUS: f32 = 0.07;
/// The gap between a gate and its name, and between a name and the frame, in window pixels.
const NAME_GAP: f32 = 8.0;
const FRAME_GAP: f32 = 22.0;

/// The parent of every drawn part of this side of the plate.
#[derive(Component)]
struct WebRoot;

/// A drawn part. It leaves when another web is drawn.
#[derive(Component)]
struct WebPart;

/// The root of the words of this side of the plate.
#[derive(Component)]
struct WebOverlay;

/// A child of the overlay that leaves when the overlay shows something else.
#[derive(Component)]
struct OverlayPart;

/// The name of a gate, or of the place in the middle, and where it hangs on the plate.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
struct Hung {
    at: Vec3,
    /// Whether it hangs outside the rim, away from the middle, or under what it names.
    outward: bool,
}

/// Where the gate with this turn stands, on the plate: turn 0 is away from the camera, and the
/// turns run as a clock's do.
fn gate_place(turn: f32) -> Vec2 {
    Vec2::from_angle(FRONT + PI + turn * TAU) * PLATE_REACH
}

/// The way from one county to another on the map, in turns from north as a clock runs.
fn bearing(from: Vec2, to: Vec2) -> f32 {
    let along = to - from;
    (along.x.atan2(along.y) / TAU).rem_euclid(1.0)
}

fn centre(atlas: &CountyAtlas, county: CountyGeoid) -> Option<Vec2> {
    let index = atlas.index_of_fips(county.as_str())?;
    Some(atlas.county(index)?.centroid)
}

/// The drawn gates, each with its turn around the rim. They stand evenly, none straight behind the
/// middle or in front of it. The places of the country keep the order of their bearings and stand as
/// near to them as an even ring lets them, and the rest keep together in the room left.
fn around(ties: &Ties, atlas: &CountyAtlas) -> Vec<(Gate, f32)> {
    let home = centre(atlas, ties.place);
    let there = |gate: &Gate| match gate.end {
        Some(EconomicLocation::County(county)) => home
            .zip(centre(atlas, county.geoid()))
            .map(|(here, there)| bearing(here, there)),
        _ => None,
    };
    let (mut near, far): (Vec<_>, Vec<_>) = ties
        .drawn()
        .iter()
        .map(|gate| (gate.clone(), there(gate)))
        .partition(|(_, bearing)| bearing.is_some());
    near.sort_by(|(_, a), (_, b)| a.unwrap_or(0.0).total_cmp(&b.unwrap_or(0.0)));
    let count = near.len() + far.len();
    let off = |ring: &[(Gate, Option<f32>)], first: usize| -> f32 {
        ring.iter()
            .enumerate()
            .filter_map(|(at, (_, bearing))| {
                let apart = (spread(first + at, count) - (*bearing)?).abs().fract();
                Some(apart.min(1.0 - apart).powi(2))
            })
            .sum()
    };
    (0..near.len().max(1))
        .map(|cut| {
            let (before, after) = near.split_at(cut);
            [before, &far, after].concat()
        })
        .flat_map(|ring| (0..count).map(move |first| (ring.clone(), first)))
        .min_by(|(a, first), (b, other)| off(a, *first).total_cmp(&off(b, *other)))
        .map_or_else(Vec::new, |(ring, first)| {
            ring.into_iter()
                .enumerate()
                .map(|(at, (gate, _))| (gate, spread(first + at, count).fract()))
                .collect()
        })
}

/// The turn of the gate at `index` of `count`, evenly spread from half a step past the far side.
#[allow(clippy::cast_precision_loss, reason = "there are ten gates at most")]
fn spread(index: usize, count: usize) -> f32 {
    (index as f32 + 0.5) / count.max(1) as f32
}

/// The name of a place: its county, and how many more share its books.
fn place_name(county: CountyGeoid, counties: usize, atlas: &CountyAtlas) -> String {
    let name = rail::location(Some(&format!("county:{}", county.as_str())), atlas);
    match counties {
        0 | 1 => name,
        more => format!("{name}, and {} more", more - 1),
    }
}

/// The name on a gate: the county's short name, and under it how many more share its books.
fn gate_label(ties: &Ties, gate: &Gate, atlas: &CountyAtlas) -> (String, Option<String>) {
    let Some(EconomicLocation::County(county)) = gate.end else {
        return (gate_name(ties, gate, atlas), None);
    };
    let name = atlas
        .index_of_fips(county.geoid().as_str())
        .and_then(|index| atlas.county(index))
        .map_or_else(
            || gate_name(ties, gate, atlas),
            |county| county.name.to_owned(),
        );
    let more = ties.behind(gate).len().saturating_sub(1);
    let shared = (more > 0).then(|| match more {
        1 => "and 1 more county".to_owned(),
        more => format!("and {more} more counties"),
    });
    (name, shared)
}

fn gate_name(ties: &Ties, gate: &Gate, atlas: &CountyAtlas) -> String {
    match gate.end {
        Some(EconomicLocation::County(county)) => {
            place_name(county.geoid(), ties.behind(gate).len(), atlas)
        }
        Some(elsewhere) => rail::location(Some(&elsewhere.to_string()), atlas),
        None => "Companies in many places".to_owned(),
    }
}

fn dollars(micros: u128) -> String {
    i128::try_from(micros).map_or_else(
        |_| "more than can be told".into(),
        human_numbers::currency_at_a_glance,
    )
}

/// An amount of goods by its weight.
fn weight(grams: u128) -> String {
    const TONNE: u128 = 1_000_000;
    match grams {
        0 => "none".to_owned(),
        1..TONNE => "under a tonne".to_owned(),
        _ => tooltip::counted(grams / TONNE, "tonne", "tonnes"),
    }
}

/// The lines under the name of a gate: the money each way with what most of it is for, and the goods.
fn glance(gate: &Gate) -> Vec<String> {
    let mut lines: Vec<String> = [
        ("out", (|ways: BothWays| ways.out) as fn(BothWays) -> u128),
        ("in", |ways: BothWays| ways.into),
    ]
    .into_iter()
    .filter(|(_, of)| of(gate.money) != 0)
    .map(|(side, of)| {
        let amount = dollars(of(gate.money));
        match gate.mostly(of) {
            Some((name, true)) => format!("Money {side} {amount}, {name}"),
            Some((name, false)) => format!("Money {side} {amount}, mostly {name}"),
            None => format!("Money {side} {amount}"),
        }
    })
    .collect();
    if lines.is_empty() {
        lines.push("No money either way".to_owned());
    }
    lines.push(match gate.goods {
        BothWays { out: 0, into: 0 } => "No goods sent either way".to_owned(),
        BothWays { out, into: 0 } => format!("Goods out {}", weight(out)),
        BothWays { out: 0, into } => format!("Goods in {}", weight(into)),
        BothWays { out, into } => format!("Goods out {}, in {}", weight(out), weight(into)),
    });
    lines
}

/// Each use of a gate's money on a line of its own, the most first.
fn uses(gate: &Gate) -> Vec<String> {
    gate.uses
        .iter()
        .map(|(what, amount)| {
            let name = match what {
                Use::Services(Some(trade)) => format!("services ({})", trade.to_lowercase()),
                other => other.name().to_owned(),
            };
            let sides: Vec<String> = [(amount.out, "out"), (amount.into, "in")]
                .into_iter()
                .filter(|(moved, _)| *moved != 0)
                .map(|(moved, side)| format!("{} {side}", dollars(moved)))
                .collect();
            format!("For {name}: {}", sides.join(", "))
        })
        .collect()
}

/// What a box of this side of the plate stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum WebTip {
    /// A gate, by the key of where it leads; empty for what stands in no one place.
    Gate(String),
    /// The gates the plate doesn't draw.
    Rest,
    /// The place in the middle.
    Middle,
    HowTo,
}

const KEY_PREFIX: &str = "classes/ties/";

fn end_key(gate: &Gate) -> String {
    gate.end.map_or_else(String::new, |end| end.to_string())
}

impl WebTip {
    fn key(&self) -> TooltipKey {
        TooltipKey::new(match self {
            Self::Gate(end) => format!("{KEY_PREFIX}gate/{end}"),
            Self::Rest => format!("{KEY_PREFIX}rest"),
            Self::Middle => format!("{KEY_PREFIX}middle"),
            Self::HowTo => format!("{KEY_PREFIX}how-to"),
        })
    }

    /// The tip a key spells, or `None` for a key this module did not write.
    fn from_key(key: &TooltipKey) -> Option<Self> {
        let rest = key.as_str().strip_prefix(KEY_PREFIX)?;
        match rest {
            "rest" => Some(Self::Rest),
            "middle" => Some(Self::Middle),
            "how-to" => Some(Self::HowTo),
            _ => rest
                .strip_prefix("gate/")
                .map(|end| Self::Gate(end.to_owned())),
        }
    }
}

/// Why goods and the money for them do not show together.
const ON_ARRIVAL: &str =
    "Goods are paid for when they arrive, a turn or more after they are sent. So they can come \
     in while no money for them goes out yet. Services weigh nothing, so they show as money alone.";
/// Who the gate is that leads to no one place.
const COMPANIES: &str =
    "Companies in many places are the accounts a company holds for all its workplaces together. \
     Profits made here go in, and what its owners who live here draw comes out.";
/// How the plate reads, one line for each thing drawn on it.
const READING: [&str; 9] = [
    "The balls in the middle are the people here, one for each class, as large as they are many.",
    "A gate at the rim leads to another place. Press its name to stand there.",
    "The gates are the ten places the most money goes to and comes from. The rest are in a list.",
    "Places in this country stand by the compass, north at the back. Regions abroad and companies \
     fill the rest.",
    "A gold line is money and a teal line is goods sent, each as wide as what went both ways this \
     turn.",
    ON_ARRIVAL,
    "Most places are several counties with one set of books, so their figures can't be told apart.",
    COMPANIES,
    "Work isn't here: the game doesn't know yet who lives in one place and works in another.",
];

/// The counties of a place, in one line; `None` for a county with books of its own.
fn shared(counties: &[CountyGeoid], atlas: &CountyAtlas) -> Option<String> {
    (counties.len() > 1).then(|| {
        let names: Vec<String> = counties
            .iter()
            .map(|county| {
                atlas
                    .index_of_fips(county.as_str())
                    .and_then(|index| atlas.county(index))
                    .map_or_else(
                        || county.as_str().to_owned(),
                        |county| county.name.to_owned(),
                    )
            })
            .collect();
        format!(
            "One set of books for {} counties, so the figures are all of theirs together: {}.",
            counties.len(),
            names.join("; ")
        )
    })
}

/// Composes a box from the web on screen; what it does not hold is said, not made up.
fn compose(tip: &WebTip, ties: Option<&Ties>, atlas: &CountyAtlas) -> Composed {
    let written = |heading: &str, lines: Vec<String>| Composed {
        heading: heading.to_owned(),
        lines: lines
            .into_iter()
            .map(|line| vec![Span::Words(line)])
            .collect(),
    };
    if *tip == WebTip::HowTo {
        return written(HOW_TO, READING.map(str::to_owned).to_vec());
    }
    let missing = || {
        written(
            "Not in this reading",
            vec!["The plate on screen holds no such part.".to_owned()],
        )
    };
    let Some(ties) = ties else {
        return missing();
    };
    match tip {
        WebTip::Gate(end) => ties
            .gates
            .iter()
            .find(|gate| end_key(gate) == *end)
            .map_or_else(missing, |gate| {
                let mut lines = uses(gate);
                lines.extend(glance(gate).pop());
                if gate.goods.both() != 0 {
                    lines.push(ON_ARRIVAL.to_owned());
                }
                lines.extend(shared(ties.behind(gate), atlas));
                if gate.end.is_none() {
                    lines.push(COMPANIES.to_owned());
                }
                written(&gate_name(ties, gate, atlas), lines)
            }),
        WebTip::Rest => {
            let listed = ties.listed();
            let mut lines: Vec<String> = listed
                .iter()
                .take(LISTED)
                .map(|gate| {
                    format!(
                        "{}. {}.",
                        gate_name(ties, gate, atlas),
                        glance(gate).join(". ")
                    )
                })
                .collect();
            let more = listed.get(LISTED..).unwrap_or_default();
            if !more.is_empty() {
                let money = more
                    .iter()
                    .fold(0_u128, |sum, gate| sum.saturating_add(gate.money.both()));
                lines.push(format!(
                    "And {} more, with {} both ways together.",
                    more.len(),
                    dollars(money)
                ));
            }
            written("The other places", lines)
        }
        WebTip::Middle => {
            let mut lines: Vec<String> = ties
                .people
                .classes()
                .iter()
                .filter(|(_, persons)| *persons != 0)
                .map(|(class, persons)| {
                    format!(
                        "{}: {} people",
                        mapping::class_name(*class),
                        human_numbers::grouped((*persons).into())
                    )
                })
                .collect();
            if let People::Unread(words) = &ties.people {
                lines.push(words.clone());
            }
            lines.push(format!(
                "{} changed hands inside, and {} went in or out.",
                dollars(ties.inside),
                dollars(ties.crossing())
            ));
            lines.extend(shared(ties.counties(), atlas));
            written(&place_name(ties.place, ties.counties().len(), atlas), lines)
        }
        WebTip::HowTo => missing(),
    }
}

/// The meshes and the materials of this side of the plate.
#[derive(Resource)]
struct WebAssets {
    ball: Handle<Mesh>,
    rod: Handle<Mesh>,
    lines: Handle<StandardMaterial>,
    surface: Handle<StandardMaterial>,
    contour: Handle<StandardMaterial>,
    /// The solid of each class, in declaration order.
    classes: [Handle<StandardMaterial>; 6],
    money: Handle<StandardMaterial>,
    goods: Handle<StandardMaterial>,
    gate: Handle<StandardMaterial>,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(WebAssets {
        ball: meshes.add(Sphere::new(1.0).mesh().uv(48, 24)),
        rod: meshes.add(Cylinder::new(1.0, 1.0)),
        lines: materials.add(scene::flow(theme::PRINT_MUTED, 0.35)),
        surface: materials.add(StandardMaterial {
            base_color: theme::SHEET,
            cull_mode: None,
            unlit: true,
            ..default()
        }),
        contour: materials.add(scene::shell(theme::PRINT)),
        classes: ClassRelation::ALL
            .map(|relation| materials.add(scene::solid(scene::class_colour(relation)))),
        money: materials.add(scene::solid(theme::FLOW_MONEY)),
        goods: materials.add(scene::solid(theme::FLOW_COMMODITIES)),
        gate: materials.add(scene::solid(theme::PRINT)),
    });
}

/// Hangs the root under the scene of the workspace, once.
fn hang(
    mut commands: Commands,
    scenes: Query<Entity, With<ClassesScene>>,
    roots: Query<(), With<WebRoot>>,
) {
    if roots.is_empty() {
        if let Ok(scene) = scenes.single() {
            commands.spawn((
                WebRoot,
                Transform::default(),
                Visibility::Hidden,
                RenderLayers::layer(CLASSES_LAYER),
                ChildOf(scene),
            ));
        }
    }
}

/// What every drawn part carries.
fn part(root: Entity, at: Transform) -> impl Bundle {
    (
        WebPart,
        DeclaredSurface::new(SurfaceId::ClassHypergraph),
        at,
        RenderLayers::layer(CLASSES_LAYER),
        ChildOf(root),
    )
}

/// The balls of the people: the class, where it stands and how large it is, the largest first.
fn people(ties: &Ties) -> Vec<(ClassRelation, Vec2, f32)> {
    let classes = ties.people.classes();
    let everyone: u64 = classes.iter().map(|(_, persons)| persons).sum();
    let mut classes: Vec<(ClassRelation, u64)> = classes
        .iter()
        .copied()
        .filter(|(_, persons)| *persons != 0)
        .collect();
    classes.sort_by_key(|(_, persons)| std::cmp::Reverse(*persons));
    let mut stood: Vec<(Vec2, f32)> = Vec::new();
    classes
        .into_iter()
        .map(|(class, persons)| {
            let part = standing::share(persons.into(), everyone.into());
            let radius = (part.cbrt() * EVERYONE_RADIUS).max(LEAST_RADIUS);
            let at = standing::free_point(&stood, radius);
            stood.push((at, radius));
            (class, at, radius)
        })
        .collect()
}

/// Draws the web on screen, when it changes. Nothing is drawn before this side first shows.
fn rebuild(
    mut commands: Commands,
    (position, reading): (Navigation, Res<TiesReading>),
    (assets, atlas): (Res<WebAssets>, Res<CountyAtlas>),
    mut meshes: ResMut<Assets<Mesh>>,
    roots: Query<Entity, With<WebRoot>>,
    parts: Query<Entity, With<WebPart>>,
    mut drawn: Local<u64>,
) {
    let (Ok(root), Some(ties)) = (roots.single(), reading.ties()) else {
        return;
    };
    if *drawn == reading.revision() || position.classes_plate() != Some(ClassesPlate::Ties) {
        return;
    }
    *drawn = reading.revision();
    for part in &parts {
        commands.entity(part).despawn();
    }
    let flat = [0.0; 3];
    for (topology, points, material) in [
        (
            PrimitiveTopology::LineList,
            wells::plate_lines(flat),
            &assets.lines,
        ),
        (
            PrimitiveTopology::TriangleList,
            wells::plate_surface(flat),
            &assets.surface,
        ),
    ] {
        commands.spawn((
            part(root, Transform::default()),
            Mesh3d(meshes.add(wells::mesh_of(topology, &points))),
            MeshMaterial3d(material.clone()),
        ));
    }
    for (class, at, radius) in people(ties) {
        let index = ClassRelation::ALL
            .iter()
            .position(|other| *other == class)
            .expect("ALL holds every relation");
        commands
            .spawn((
                part(
                    root,
                    Transform::from_xyz(at.x, radius, at.y).with_scale(Vec3::splat(radius)),
                ),
                Mesh3d(assets.ball.clone()),
                MeshMaterial3d(assets.classes[index].clone()),
            ))
            .with_child((
                DeclaredSurface::new(SurfaceId::ClassHypergraph),
                Mesh3d(assets.ball.clone()),
                MeshMaterial3d(assets.contour.clone()),
                Transform::from_scale(Vec3::splat(scene::ORGAN_CONTOUR)),
                RenderLayers::layer(CLASSES_LAYER),
            ));
    }
    spawn_gates(&mut commands, root, ties, &around(ties, &atlas), &assets);
}

/// Spawns each gate and the lines that run to it.
fn spawn_gates(
    commands: &mut Commands,
    root: Entity,
    ties: &Ties,
    gates: &[(Gate, f32)],
    assets: &WebAssets,
) {
    let most = |of: fn(&Gate) -> u128| ties.drawn().iter().map(of).max().unwrap_or(0);
    let most_money = most(|gate| gate.money.both());
    let most_goods = most(|gate| gate.goods.both());
    let mut rod = |from: Vec3, to: Vec3, radius: f32, material: &Handle<StandardMaterial>| {
        if let Some(at) = scene::rod_transform(from, to, radius) {
            commands.spawn((
                part(root, at),
                Mesh3d(assets.rod.clone()),
                MeshMaterial3d(material.clone()),
            ));
        }
    };
    let up = |at: Vec2, height: f32| Vec3::new(at.x, height, at.y);
    for (gate, turn) in gates {
        let at = gate_place(*turn);
        let outward = at.normalize();
        let across = outward.perp();
        for side in [-GATE_HALF, GATE_HALF] {
            let foot = at + across * side;
            rod(
                up(foot, 0.0),
                up(foot, GATE_HEIGHT),
                POST_RADIUS,
                &assets.gate,
            );
        }
        rod(
            up(at - across * GATE_HALF, GATE_HEIGHT),
            up(at + across * GATE_HALF, GATE_HEIGHT),
            POST_RADIUS,
            &assets.gate,
        );
        for (both, largest, side, material) in [
            (gate.money.both(), most_money, -LINE_APART, &assets.money),
            (gate.goods.both(), most_goods, LINE_APART, &assets.goods),
        ] {
            if both != 0 {
                let radius = wells::between(LINE_RADIUS, standing::share(both, largest).sqrt());
                let aside = across * side;
                rod(
                    up(outward * MIDDLE_REACH + aside, radius),
                    up(at + aside, radius),
                    radius,
                    material,
                );
            }
        }
    }
}

/// Shows the picture only on its own side of the plate, as large as the camera expects.
fn show(
    position: Navigation,
    reading: Res<TiesReading>,
    positions: Res<LayoutPositions>,
    mut roots: Query<(&mut Visibility, &mut Transform), With<WebRoot>>,
) {
    let next = if position.classes_plate() == Some(ClassesPlate::Ties) && reading.ties().is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for (mut shown, mut transform) in &mut roots {
        shown.set_if_neq(next);
        transform.set_if_neq(wells::plate_transform(&positions));
    }
}

/// The revision of the reading whose words the overlay holds; none before it is first filled.
#[derive(Component, Default)]
struct Shown(Option<u64>);

fn open(mut commands: Commands) {
    commands.spawn((
        WebOverlay,
        Shown::default(),
        labels::overlay(SurfaceId::ClassHypergraph, ClassesPlate::Ties),
    ));
}

/// The look of the words.
#[derive(SystemParam)]
struct Look<'w> {
    theme: Res<'w, Theme>,
    fonts: Res<'w, InterfaceFonts>,
}

impl Look<'_> {
    fn words(&self, style: TypeStyle, ink: ColorToken, words: &str) -> impl Bundle {
        text::text(&self.theme, &self.fonts, style, ink, words)
    }

    /// Words on a slip of the plate's own paper, so that no line runs through them.
    fn slip(&self, style: TypeStyle, ink: ColorToken, words: &str) -> impl Bundle {
        (
            self.words(style, ink, words),
            BackgroundColor(self.theme.color(ColorToken::Paper)),
            ThemedBackground(ColorToken::Paper),
        )
    }
}

/// A key that opens the web of `county`.
fn web_key(commands: &mut Commands, look: &Look, words: &str, county: CountyGeoid) -> Entity {
    let key = key::key(commands, &look.theme, &look.fonts, KeyKind::Plain, words);
    commands.entity(key).observe(
        move |_: On<Activate>, mut commands: MessageWriter<ClassesCommand>| {
            commands.write(ClassesCommand::Web(county));
        },
    );
    key
}

/// The box that holds the name of a gate or of the middle.
fn hung(commands: &mut Commands, root: Entity, at: Vec3, outward: bool) -> Entity {
    let mut node = card_table::headed(card_table::file(SPACE_4), 0.0);
    node.align_items = AlignItems::Center;
    commands
        .spawn((
            OverlayPart,
            Hung { at, outward },
            node,
            Visibility::Hidden,
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id()
}

fn spawn_gate_name(
    commands: &mut Commands,
    root: Entity,
    (ties, gate, turn): (&Ties, &Gate, f32),
    atlas: &CountyAtlas,
    look: &Look,
) {
    let at = gate_place(turn);
    let holder = hung(commands, root, Vec3::new(at.x, 0.0, at.y), true);
    let (name, shared) = gate_label(ties, gate, atlas);
    if let Some(EconomicLocation::County(county)) = gate.end {
        let key = web_key(commands, look, &name, county.geoid());
        commands.entity(key).insert(ChildOf(holder));
    } else {
        commands.spawn((
            look.slip(TypeStyle::BodySmStrong, ColorToken::Print, &name),
            TooltipAnchor(WebTip::Gate(end_key(gate)).key()),
            ChildOf(holder),
        ));
    }
    commands.spawn((
        look.slip(
            TypeStyle::Caption,
            ColorToken::Print,
            &shared
                .into_iter()
                .chain(glance(gate))
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        TextLayout::justify(Justify::Center),
        TooltipAnchor(WebTip::Gate(end_key(gate)).key()),
        ChildOf(holder),
    ));
}

/// A box of words that stays in a corner of the plate, and which: right or left, low or high. The
/// names of the gates keep off it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct Corner {
    right: bool,
    low: bool,
}

/// Prints the name of the plate at its upper left, and under it the ink of each line.
fn spawn_title(
    commands: &mut Commands,
    root: Entity,
    ties: &Ties,
    atlas: &CountyAtlas,
    look: &Look,
) {
    let counties = ties.counties().len();
    let place = place_name(ties.place, counties, atlas);
    // One web of many counties says so before it says anything else.
    let (title, shared) = if counties > 1 {
        (
            format!("What ties {counties} counties to others"),
            Some(format!("{place}, with one set of books")),
        )
    } else {
        (format!("What ties {place} to others"), None)
    };
    commands
        .spawn((
            OverlayPart,
            Corner {
                right: false,
                low: false,
            },
            card_table::headed(card_table::file(SPACE_4), labels::PLATE_MARGIN),
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .with_children(|lines| {
            lines.spawn((
                look.words(TypeStyle::CardHeading, ColorToken::Print, &title),
                TooltipAnchor(WebTip::Middle.key()),
            ));
            if let Some(shared) = shared {
                lines.spawn((
                    look.words(TypeStyle::BodySmStrong, ColorToken::PrintRed, &shared),
                    TooltipAnchor(WebTip::Middle.key()),
                ));
            }
            for (ink, words) in [
                (theme::FLOW_MONEY, "Money"),
                (
                    theme::FLOW_COMMODITIES,
                    "Goods sent, by weight. They're paid for on arrival",
                ),
            ] {
                lines
                    .spawn((card_table::rank(SPACE_8), Pickable::IGNORE))
                    .with_children(|line| {
                        line.spawn((
                            card_table::high(
                                card_table::wide(Node::default(), labels::KEY_WIDTH),
                                labels::KEY_HEIGHT,
                            ),
                            BackgroundColor(ink),
                            Pickable::IGNORE,
                        ));
                        line.spawn((
                            look.words(TypeStyle::BodySmStrong, ColorToken::Print, words),
                            Pickable::IGNORE,
                        ));
                    });
            }
        });
}

/// The words at the lower left: how much the drawn gates carry, the list of the others, and how
/// the plate reads.
fn spawn_note(commands: &mut Commands, root: Entity, ties: &Ties, look: &Look) {
    let part = ties
        .drawn_part()
        .filter(|_| !ties.listed().is_empty())
        .map(|part| {
            format!(
                "These {} carry {part}% of the money that goes in and out.",
                ties.drawn().len()
            )
        });
    commands
        .spawn((
            OverlayPart,
            Corner {
                right: false,
                low: true,
            },
            card_table::cornered(card_table::file(SPACE_4), labels::PLATE_MARGIN),
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .with_children(|lines| {
            if let Some(part) = part {
                lines.spawn((
                    look.words(TypeStyle::Caption, ColorToken::PrintMuted, &part),
                    Pickable::IGNORE,
                ));
                lines.spawn((
                    look.words(
                        TypeStyle::BodySmStrong,
                        ColorToken::PrintRed,
                        &format!("{} other places", ties.listed().len()),
                    ),
                    TooltipAnchor(WebTip::Rest.key()),
                ));
            }
            lines.spawn((
                look.words(TypeStyle::BodySmStrong, ColorToken::PrintRed, HOW_TO),
                TooltipAnchor(WebTip::HowTo.key()),
            ));
        });
}

/// Fills the overlay with the names of the web, or with the words in its place.
fn fill(
    mut commands: Commands,
    (reading, atlas): (Res<TiesReading>, Res<CountyAtlas>),
    look: Look,
    county: Res<WebCounty>,
    mut overlays: Query<(Entity, &mut Shown), With<WebOverlay>>,
    parts: Query<Entity, With<OverlayPart>>,
) {
    let Ok((root, mut shown)) = overlays.single_mut() else {
        return;
    };
    if shown.0 == Some(reading.revision()) {
        return;
    }
    shown.0 = Some(reading.revision());
    for part in &parts {
        commands.entity(part).despawn();
    }
    let corner = labels::spawn_turn_key(&mut commands, root, *look.theme, &look.fonts, TURN_LABEL);
    commands.entity(corner).insert((
        OverlayPart,
        Corner {
            right: true,
            low: false,
        },
    ));
    if county.0 != read::wayne() {
        let home = web_key(&mut commands, &look, HOME_LABEL, read::wayne());
        commands.entity(corner).insert_children(0, &[home]);
    }
    if let Some(words) = reading.words() {
        let kind = format!("What ties {} to others", place_name(county.0, 1, &atlas));
        let frame = labels::stand_in(
            &mut commands,
            root,
            *look.theme,
            &look.fonts,
            (&kind, &words),
        );
        commands.entity(frame).insert(OverlayPart);
    }
    let Some(ties) = reading.ties() else { return };
    for (gate, turn) in &around(ties, &atlas) {
        spawn_gate_name(&mut commands, root, (ties, gate, *turn), &atlas, &look);
    }
    let front = Vec2::from_angle(FRONT) * MIDDLE_REACH;
    let middle = hung(&mut commands, root, Vec3::new(front.x, 0.0, front.y), false);
    commands.spawn((
        look.slip(
            TypeStyle::Caption,
            ColorToken::Print,
            &format!(
                "{} changed hands inside{}",
                dollars(ties.inside),
                match ties.people {
                    People::Awaited => "\nReading who lives here…",
                    People::Here(_) => "",
                    People::Unread(_) => "\nWho lives here wasn't read",
                }
            ),
        ),
        TooltipAnchor(WebTip::Middle.key()),
        ChildOf(middle),
    ));
    spawn_title(&mut commands, root, ties, &atlas, &look);
    spawn_note(&mut commands, root, ties, &look);
}

/// Moves each of `free` off the others and off `kept`, by the shorter way out, inside `bounds`. What
/// overlaps still after `ROUNDS` stays so.
fn apart(free: &mut [Rect], kept: &[Rect], bounds: Vec2) {
    const ROUNDS: usize = 24;
    let way_out = |a: Rect, b: Rect| {
        let over = a.inflate(NAME_GAP * 0.5).intersect(b);
        (!over.is_empty()).then(|| {
            let from = a.center() - b.center();
            if over.width() < over.height() {
                Vec2::new(over.width().copysign(from.x), 0.0)
            } else {
                Vec2::new(0.0, over.height().copysign(from.y))
            }
        })
    };
    let inside = |at: Rect| {
        let frame = Vec2::splat(FRAME_GAP);
        let corner = at.min.clamp(frame, (bounds - at.size() - frame).max(frame));
        Rect::from_corners(corner, corner + at.size())
    };
    let moved = |at: Rect, by: Vec2| Rect::from_corners(at.min + by, at.max + by);
    for _ in 0..ROUNDS {
        let mut still = true;
        for one in 0..free.len() {
            for other in 0..one {
                if let Some(way) = way_out(free[one], free[other]) {
                    free[one] = inside(moved(free[one], way * 0.5));
                    free[other] = inside(moved(free[other], -way * 0.5));
                    still = false;
                }
            }
            for fixed in kept {
                if let Some(way) = way_out(free[one], *fixed) {
                    free[one] = inside(moved(free[one], way));
                    still = false;
                }
            }
        }
        if still {
            return;
        }
    }
}

/// The corner of a name of `size` that hangs from `anchor`, away from `middle` or under it, kept
/// inside `bounds`.
fn name_corner(anchor: Vec2, middle: Vec2, size: Vec2, outward: bool, bounds: Vec2) -> Vec2 {
    let away = if outward {
        (anchor - middle).normalize_or(Vec2::NEG_Y)
    } else {
        Vec2::Y
    };
    let half = size * 0.5;
    // How far along `away` the middle of the name stands for its edge to touch the anchor.
    let reach =
        (half.x / away.x.abs().max(f32::EPSILON)).min(half.y / away.y.abs().max(f32::EPSILON));
    let corner = anchor + away * (reach + NAME_GAP) - half;
    let frame = Vec2::splat(FRAME_GAP);
    corner.clamp(frame, (bounds - size - frame).max(frame))
}

/// What the camera of the scene sees.
#[derive(SystemParam)]
struct View<'w, 's> {
    viewport: Res<'w, ObserverViewport>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static Transform), With<ClassesCamera>>,
    positions: Res<'w, LayoutPositions>,
}

/// Keeps the overlay on the scene, and each name by its gate.
fn place(
    view: View,
    scale: Option<Res<UiScale>>,
    mut overlays: Query<&mut Node, With<WebOverlay>>,
    corners: Query<(&Corner, &ComputedNode)>,
    mut names: Query<(&Hung, &ComputedNode, &mut Node, &mut Visibility), Without<WebOverlay>>,
) {
    let Ok(mut overlay) = overlays.single_mut() else {
        return;
    };
    let (Some(bounds), Ok(window), Ok((camera, transform))) = (
        view.viewport.0,
        view.windows.single(),
        view.cameras.single(),
    ) else {
        return;
    };
    let ui = scale.map_or(1.0, |scale| scale.0);
    labels::set_box(&mut overlay, bounds.min / ui, Some(bounds.size() / ui));
    let eye = GlobalTransform::from(*transform);
    let plate = wells::plate_transform(&view.positions);
    let seen = |at: Vec3| {
        camera
            .world_to_viewport(&eye, plate.transform_point(at))
            .ok()
            .map(|point| point - bounds.min)
    };
    let Some(middle) = seen(Vec3::ZERO) else {
        return;
    };
    let size_of = |computed: &ComputedNode| computed.size() / window.scale_factor();
    let kept: Vec<Rect> = corners
        .iter()
        .map(|(corner, computed)| {
            let (size, margin) = (size_of(computed), labels::PLATE_MARGIN * ui);
            let far = bounds.size() - size - margin;
            let at = Vec2::new(
                if corner.right { far.x } else { margin },
                if corner.low { far.y } else { margin },
            );
            Rect::from_corners(at, at + size)
        })
        .collect();
    let mut hung = Vec::new();
    for (name, computed, node, mut shown) in &mut names {
        let size = size_of(computed);
        let anchor = seen(name.at).filter(|_| size.min_element() > 0.0);
        shown.set_if_neq(anchor.map_or(Visibility::Hidden, |_| Visibility::Inherited));
        if let Some(anchor) = anchor {
            let corner = name_corner(anchor, middle, size, name.outward, bounds.size());
            hung.push((Rect::from_corners(corner, corner + size), node));
        }
    }
    let mut boxes: Vec<Rect> = hung.iter().map(|(at, _)| *at).collect();
    apart(&mut boxes, &kept, bounds.size());
    for ((_, node), at) in hung.iter_mut().zip(boxes) {
        labels::set_box(node, at.min / ui, None);
    }
}

/// Closes every box when the web leaves the screen, so no figure of the full view stays open in
/// the known-only view (UI-09).
fn close_with_the_picture(
    mut commands: Commands,
    position: Navigation,
    reading: Res<TiesReading>,
    mut state: ResMut<TooltipState>,
    mut was: Local<Option<u64>>,
) {
    let now = (position.classes_plate() == Some(ClassesPlate::Ties) && reading.ties().is_some())
        .then(|| reading.revision());
    if was.is_some() && *was != now {
        state.close_all(&mut commands);
    }
    *was = now;
}

fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    (reading, atlas): (Res<TiesReading>, Res<CountyAtlas>),
    look: Look,
) {
    for request in requests.read() {
        if let Some(tip) = WebTip::from_key(&request.key) {
            let composed = compose(&tip, reading.ties(), &atlas);
            tooltip::spawn_body(
                &mut commands,
                *look.theme,
                &look.fonts,
                request.body,
                &composed,
            );
        }
    }
}

/// The plate comes back to the player's own county when this side of it leaves the screen.
fn forget_the_place(mut county: ResMut<WebCounty>) {
    county.set_if_neq(WebCounty::default());
}

/// Registers this side of the plate and its reading.
pub(super) fn install(app: &mut App) {
    ties_read::install(app);
    app.add_systems(Startup, setup)
        .add_systems(OnEnter(ClassesPlate::Ties), open)
        .add_systems(OnExit(ClassesPlate::Ties), forget_the_place)
        .add_systems(
            Update,
            (hang, rebuild, show, fill)
                .chain()
                .in_set(ObserverSet::Paint)
                .after(scene::ScenePaint)
                .run_if(resource_exists::<CountyAtlas>),
        )
        .add_systems(Update, place.after(scene::ScenePose))
        .add_systems(
            Update,
            (
                close_with_the_picture.before(TooltipSystems::Step),
                fill_bodies
                    .after(TooltipSystems::Step)
                    .run_if(resource_exists::<CountyAtlas>),
            ),
        );
}

#[cfg(test)]
#[path = "web_tests.rs"]
mod tests;
