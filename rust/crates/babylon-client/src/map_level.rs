//! How close the map stands: the whole country by state, or one state by county.
//!
//! The level itself is a state of the tree (`navigation::MapLevel`). This module says what it
//! means for the land: which counties stand together, how the camera frames them, and the names
//! on them.

use std::collections::BTreeMap;

use bevy::prelude::*;

use super::scene::{self, GeographicLabel, NameStyle, Seat};
use super::{CountySlab, MapGeometry, MapObservation, MapOrbit};
use super::{BASE_HEIGHT, METRES_TO_SCENE};
use crate::atlas::{Bbox, CountyAtlas};
use crate::county_palette;
use crate::map::{CountyMapScope, SelectedCounty, UsState};
use crate::navigation::{MapLevel, Navigate, Navigation, Workspace};
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::orbit::OrbitRig;

/// How far the land of a state that is not open steps back into the dark.
const STEP_BACK: f32 = 0.7;
/// How dark the line between two counties of one state is while the country shows by state.
const QUIET_SEAM: f32 = 0.22;
/// The room round the land in the view, in lengths of the land.
const VIEW_MARGIN: f32 = 1.08;

/// How a county stands at the level the map shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stand {
    /// In the land the player reads.
    Within,
    /// Under the pointer: the county itself in an open state, else its whole state.
    Pointed,
    /// In a state that is not open while another is.
    Outside,
}

impl Stand {
    /// The colour of the land as it stands.
    pub(super) fn shade(self, color: Color) -> Color {
        match self {
            Self::Outside => color.mix(&theme::INK, STEP_BACK),
            Self::Within | Self::Pointed => color,
        }
    }
}

/// The level of the map as the painter of the land reads it. Only the map has one: the
/// organizer's scene shows every county as itself.
pub(super) struct SceneLevel {
    level: Option<MapLevel>,
    pointed: Option<(usize, Option<UsState>)>,
    whole_states: bool,
}

impl SceneLevel {
    pub(super) fn new<'a>(
        input: &MapObservation,
        scene: Workspace,
        counties: impl IntoIterator<Item = &'a CountySlab>,
    ) -> Self {
        let level = (scene == Workspace::Map).then(|| input.view.map_level().unwrap_or_default());
        let pointed = input.hovered.0.map(|index| {
            let state = counties
                .into_iter()
                .find(|county| county.atlas_index == index)
                .and_then(|county| UsState::of_county(&county.fips));
            (index, state)
        });
        Self {
            level,
            pointed,
            whole_states: level == Some(MapLevel::Country),
        }
    }

    pub(super) fn stand(&self, county: &CountySlab) -> Stand {
        let itself = self
            .pointed
            .is_some_and(|(index, _)| index == county.atlas_index);
        let Some(level) = self.level else {
            return if itself {
                Stand::Pointed
            } else {
                Stand::Within
            };
        };
        let state = UsState::of_county(&county.fips);
        let open = level.state();
        if open.is_some() && state == open {
            return if itself {
                Stand::Pointed
            } else {
                Stand::Within
            };
        }
        // Off the open state a press opens the state under the pointer, so all of it answers.
        let pointed = self.pointed.and_then(|(_, state)| state);
        if itself || (pointed.is_some() && pointed == state) {
            Stand::Pointed
        } else if open.is_some() {
            Stand::Outside
        } else {
            Stand::Within
        }
    }

    /// The fill of plain geography: whole states over the country, counties closer in.
    pub(super) fn ground(&self, fips: &str) -> Color {
        UsState::of_county(fips)
            .filter(|_| self.whole_states)
            .map_or_else(|| county_palette::color(fips), county_palette::state_color)
    }

    /// The line round a county whose land has this colour.
    pub(super) fn seam(&self, land: Color) -> Color {
        if self.whole_states {
            land.mix(&theme::INK, QUIET_SEAM)
        } else {
            theme::INK
        }
    }
}

/// In how many directions the rim of a land is taken.
const RIM: u16 = 16;

/// The land the camera was framed for, and the pose that shows all of it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Framed {
    level: MapLevel,
    /// The outermost points of the land, one in each direction.
    rim: [Vec3; RIM as usize],
    pose: OrbitRig,
}

impl Framed {
    pub(super) const fn level(&self) -> MapLevel {
        self.level
    }

    /// How far off the framed pose has to stand to show the whole land in a view of this shape.
    pub(super) fn distance(&self, aspect: f32) -> f32 {
        distance_to_show(&self.pose, &self.rim, aspect)
    }
}

/// The half width and half height of the view at a distance of one, with a margin round the land.
fn half_view(aspect: f32) -> Vec2 {
    let half_height = (45.0_f32.to_radians() * 0.5).tan() / VIEW_MARGIN;
    Vec2::new(half_height * aspect, half_height)
}

/// The least distance from the target of `pose` at which each of these points is in view.
fn distance_to_show(pose: &OrbitRig, points: &[Vec3], aspect: f32) -> f32 {
    let camera = pose.transform();
    let half = half_view(aspect);
    points
        .iter()
        .map(|point| {
            let from_target = *point - pose.target;
            let across = from_target.dot(*camera.right()).abs() / half.x;
            let up = from_target.dot(*camera.up()).abs() / half.y;
            across.max(up) - from_target.dot(*camera.forward())
        })
        .fold(0.0, f32::max)
}

/// Moves the target of `pose` over the ground until the points stand in the middle of the view.
fn center(pose: &mut OrbitRig, points: &[Vec3], aspect: f32) {
    // Each round halves what is left many times over; the view settles in a few.
    for _ in 0..8 {
        pose.distance = distance_to_show(pose, points, aspect);
        let camera = pose.transform();
        let (low, high) = points.iter().fold(
            (Vec2::INFINITY, Vec2::NEG_INFINITY),
            |(low, high), point| {
                let from_camera = *point - camera.translation;
                let depth = from_camera.dot(*camera.forward()).max(f32::EPSILON);
                let seen = Vec2::new(
                    from_camera.dot(*camera.right()),
                    from_camera.dot(*camera.up()),
                ) / depth;
                (low.min(seen), high.max(seen))
            },
        );
        let off = low.midpoint(high) * pose.distance;
        let north = Vec3::new(-pose.yaw.sin(), 0.0, -pose.yaw.cos());
        pose.target += *camera.right() * off.x + north * (off.y / pose.pitch.sin());
    }
    pose.distance = distance_to_show(pose, points, aspect);
}

/// The camera over the land of a level; `None` while the campaign has no land there.
pub(super) fn frame(
    atlas: &CountyAtlas,
    scope: &CountyMapScope,
    geometry: &MapGeometry,
    level: MapLevel,
    aspect: f32,
) -> Option<MapOrbit> {
    if !aspect.is_finite() || aspect <= 0.0 {
        return None;
    }
    let corners: Vec<Vec2> = scope
        .counties_of(atlas, level.state())
        .filter_map(|index| atlas.county(index))
        .flat_map(|county| {
            let Bbox { min, max } = county.bbox;
            [min, max, Vec2::new(min.x, max.y), Vec2::new(max.x, min.y)]
        })
        .collect();
    let first = *corners.first()?;
    let bounds = corners
        .iter()
        .fold(Rect::from_corners(first, first), |land, corner| {
            land.union_point(*corner)
        });
    let mut turns = 0..RIM;
    let rim = std::array::from_fn(|_| {
        let side = turns.next().unwrap_or_default();
        let outward = Rot2::turn_fraction(f32::from(side) / f32::from(RIM)) * Vec2::X;
        let outermost = corners
            .iter()
            .copied()
            .max_by(|a, b| a.dot(outward).total_cmp(&b.dot(outward)))
            .unwrap_or(first);
        super::scene_point(outermost, geometry.origin, BASE_HEIGHT)
    });
    let mut orbit = MapOrbit::new((bounds.size() * METRES_TO_SCENE).max_element());
    orbit.rig.target = super::scene_point(bounds.center(), geometry.origin, 0.0);
    center(&mut orbit.rig, &rim, aspect);
    orbit.fitted_distance = orbit.rig.distance;
    orbit.framed = Some(Framed {
        level,
        rim,
        pose: orbit.rig,
    });
    Some(orbit)
}

/// Keeps the open state and the selected county together.
///
/// A state that opens lets go of a county that is not in it. A county selected elsewhere, by a
/// link, a trading partner or another workspace, opens its own state.
pub(super) fn keep_selection_in_the_open_state(
    atlas: Option<Res<CountyAtlas>>,
    navigation: Navigation,
    mut selected: ResMut<SelectedCounty>,
    mut navigate: MessageWriter<Navigate>,
    mut settled: Local<Option<UsState>>,
) {
    let (Some(atlas), Some(open)) = (atlas, navigation.open_state()) else {
        *settled = None;
        return;
    };
    let elsewhere = selected
        .0
        .and_then(|index| atlas.county(index))
        .and_then(|county| UsState::of_county(county.fips))
        .filter(|state| *state != open);
    match elsewhere {
        Some(state) if *settled == Some(open) => {
            if navigation.world_takes_input() {
                navigate.write(Navigate::OpenState(state));
            }
        }
        Some(_) => {
            selected.0 = None;
            *settled = Some(open);
        }
        None => *settled = Some(open),
    }
}

/// A name of the level that shows: the states over the country, the counties of an open state.
#[derive(Component)]
pub(super) struct LevelName;

/// Names the land for the level that shows. The larger land takes its place first.
pub(super) fn name_the_land(
    mut commands: Commands,
    atlas: Option<Res<CountyAtlas>>,
    scope: Res<CountyMapScope>,
    geometry: Res<MapGeometry>,
    navigation: Navigation,
    old: Query<Entity, With<LevelName>>,
    mut shown: Local<Option<(CountyMapScope, MapLevel)>>,
) {
    let (Some(atlas), Some(level)) = (atlas, navigation.map_level()) else {
        return;
    };
    if shown
        .as_ref()
        .is_some_and(|(land, at)| *land == *scope && *at == level)
    {
        return;
    }
    *shown = Some((scope.clone(), level));
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let mut names = match level {
        MapLevel::Country => state_names(&atlas, &scope),
        MapLevel::State(state) => scope
            .counties_of(&atlas, Some(state))
            .filter_map(|index| atlas.county(index))
            .map(|county| {
                let size = county.bbox.max - county.bbox.min;
                (size.x * size.y, short_name(county.name), county.centroid)
            })
            .collect(),
    };
    names.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let size = match level {
        MapLevel::Country => 14.0,
        MapLevel::State(_) => 13.0,
    };
    // The captions of the insets take rank 0.
    for (rank, (_, name, center)) in (1..).zip(names) {
        commands.spawn((
            scene::geographic_label(
                name,
                NameStyle {
                    size,
                    color: theme::PAPER,
                    role: ObserverFontRole::Display,
                    ground: theme::INK.with_alpha(0.62),
                    pad: UiRect::axes(px(4), px(1)),
                },
                GeographicLabel {
                    anchor: super::scene_point(center, geometry.origin, BASE_HEIGHT),
                    view: Workspace::Map,
                    seat: Seat::On,
                    rank,
                },
            ),
            LevelName,
        ));
    }
}

/// The name of a county inside its own state: "Wayne" for "Wayne County, MI". A parish, a borough
/// and a city keep what they are.
fn short_name(name: &str) -> String {
    let name = name.split_once(", ").map_or(name, |(name, _)| name);
    name.strip_suffix(" County").unwrap_or(name).to_owned()
}

/// Each state of the campaign: how much land, its name and the county nearest the middle of it, so
/// that the name stands on the state's own land.
fn state_names(atlas: &CountyAtlas, scope: &CountyMapScope) -> Vec<(f32, String, Vec2)> {
    let mut states: BTreeMap<UsState, Vec<(f32, Vec2)>> = BTreeMap::new();
    for county in scope
        .counties()
        .iter()
        .filter_map(|&index| atlas.county(index))
    {
        if let Some(state) = UsState::of_county(county.fips) {
            let size = county.bbox.max - county.bbox.min;
            let land = (size.x * size.y, county.centroid);
            states.entry(state).or_default().push(land);
        }
    }
    states
        .into_iter()
        .filter_map(|(state, counties)| {
            let area: f32 = counties.iter().map(|(area, _)| area).sum();
            let middle: Vec2 = counties.iter().map(|(size, at)| *at * (size / area)).sum();
            let (_, on_land) = counties.into_iter().min_by(|(_, a), (_, b)| {
                a.distance_squared(middle)
                    .total_cmp(&b.distance_squared(middle))
            })?;
            Some((area, state.name().to_owned(), on_land))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_land_stands_in_the_middle_of_a_view_of_any_shape() {
        let land = [
            Vec3::new(300.0, 0.0, -120.0),
            Vec3::new(980.0, 0.0, -40.0),
            Vec3::new(610.0, 0.0, 420.0),
            Vec3::new(320.0, 0.0, 90.0),
        ];
        for aspect in [0.6, 1.0, 1.6, 2.4] {
            let mut pose = MapOrbit::new(700.0).rig;
            center(&mut pose, &land, aspect);
            let view = pose.transform().to_matrix().inverse();
            let projection =
                bevy::math::proj::perspective(45.0_f32.to_radians(), aspect, 0.5, 9000.0);
            let seen = land.map(|point| {
                let clip = projection * view * point.extend(1.0);
                clip.truncate().truncate() / clip.w
            });
            let low = seen.into_iter().fold(Vec2::INFINITY, Vec2::min);
            let high = seen.into_iter().fold(Vec2::NEG_INFINITY, Vec2::max);
            assert!(
                (low + high).abs().max_element() < 0.02,
                "{aspect}: {low} {high}"
            );
            let reach = high.max_element();
            assert!((0.85..=1.0).contains(&reach), "{aspect}: fills to {reach}");
        }
    }

    #[test]
    fn the_name_of_a_state_stands_on_one_of_its_own_counties() {
        let atlas = CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("the committed atlas");
        let every: Vec<usize> = (0..atlas.len()).collect();
        let scope = CountyMapScope::holding(every.clone());
        let names = state_names(&atlas, &scope);
        assert_eq!(names.len(), UsState::COUNT);
        for (_, name, at) in names {
            let home = every
                .iter()
                .filter_map(|&index| atlas.county(index))
                .find(|county| {
                    county.centroid == at
                        && UsState::of_county(county.fips).is_some_and(|state| state.name() == name)
                });
            assert!(home.is_some(), "{name} stands off its land");
        }
    }

    #[test]
    fn a_county_goes_by_its_short_name_in_its_own_state() {
        for (name, short) in [
            ("Wayne County, MI", "Wayne"),
            ("Orleans Parish, LA", "Orleans Parish"),
            ("Richmond city, VA", "Richmond city"),
            ("District of Columbia, DC", "District of Columbia"),
        ] {
            assert_eq!(short_name(name), short);
        }
    }
}
