//! The figures of the class hypergraph as the eye takes them: widths, colours, particles,
//! tendrils, webs and the breath of a class.
//!
//! The economy view is a monster that draws the player in (ledger, 2026-12-17): beautiful at a
//! glance, horror on inspection, and every visual driven by the sim's own figures, never
//! decoration. So each function here maps a figure the reader returned to one visual
//! magnitude, and nothing moves that no figure moves:
//!
//! - A flow takes the colour of its medium ([`medium_colour`]): hours, money or commodities.
//!   Its width is its figure's share of the heaviest flow of the same medium ([`FlowScale`]),
//!   since no rate joins an hour to a dollar (ADR317 R1).
//! - Particles run along a flow; their number is the flow's share of the heaviest flow of its
//!   medium ([`particle_count`]), so a thick flow is also a dense one.
//! - A class's imperial rent (ADR365) is a tendril rooted beyond the edge of the layout
//!   ([`periphery_root`]). It is as wide where it meets its class as the rent is on the scale
//!   of hours, and it writhes as far as the rent's share of the heaviest flow of hours
//!   ([`tendril_points`]). A class with no rent has no tendril.
//! - The part of a class's won raise past the clock (ADR366), which its rent share already
//!   holds, is a gold tendril of money rooted beside its rent's ([`tendril_root`]), on the scale
//!   of money; the rest of the raise is an arrow of money out of production.
//! - A class is webbed to the groups and the owners it shares households with ([`class_webs`]):
//!   a translucent web in its colour, each spoke as strong as the share of the class's linked
//!   households on it.
//! - A class breathes by how far its figures moved since the period before ([`ClassPulse`]):
//!   its hull swells as far as it grew and sags as far as it shrank, and a sharp swing in any
//!   figure is a spasm at the start of each breath ([`breath_scale`]). A class whose figures did
//!   not move, or with no period before to set it against, is still.
//!
//! The Bevy systems in `scene` only place what these return.

use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

use babylon_persistence::observer_reader::{ClassNode, ClassRelation};
use bevy::prelude::*;

use super::mapping::{self, ClassScene, FlowAmount, FlowKind, FlowMedium, SceneFlow};
use crate::observer_theme as theme;

/// The radius of the shaft of the heaviest flow of hours in the scene.
///
/// Designed, for display only. Every other flow of hours takes its share of this radius.
pub(crate) const HOURS_RADIUS: f32 = 0.16;
/// The radius of the shaft of the heaviest flow of money in the scene.
///
/// Designed, for display only. Money is set against money alone; this radius is a little under
/// the hours' so the eye does not read the two scales as one.
pub(crate) const MONEY_RADIUS: f32 = 0.12;
/// The most particles that run along one flow: the heaviest flow of its medium has this many.
///
/// Designed, for display only.
pub(crate) const MOST_PARTICLES: u32 = 12;
/// The seconds one particle takes from the tail of its flow to the head.
///
/// Designed, for display only: every particle moves at one pace, so density, not speed, tells
/// the figure.
pub(crate) const PARTICLE_LAP_SECONDS: f32 = 3.0;
/// How far beyond the extent of the layout a tendril of imperial rent is rooted, as a multiple
/// of the extent. The camera fits the layout alone, so the root lies past
/// the edge of the sheet, also in a wide window.
pub(crate) const PERIPHERY_REACH: f32 = 3.0;
/// How far the root of a won raise's tendril is turned about the axis from the root of its
/// class's rent, in radians, so the gold tendril and the red one part.
///
/// Designed, for display only.
pub(crate) const WON_ROOT_TURN: f32 = 0.35;
/// The segments of one tendril.
pub(crate) const TENDRIL_SEGMENTS: usize = 14;
/// How far the heaviest tendril writhes to either side, as a share of its length.
///
/// Designed, for display only. A tendril writhes as far as its rent's share of the heaviest
/// flow of hours times this.
pub(crate) const WRITHE_SHARE: f32 = 0.08;
/// The waves along one tendril, and the seconds a wave takes to run its length.
const WRITHE_WAVES: f32 = 1.5;
const WRITHE_SECONDS: f32 = 4.0;
/// How much thicker a tendril is at its root than where it meets its class, as a multiple of
/// its width at the class. The width at the class is the figure; the root widens out of view.
const ROOT_FLARE: f32 = 2.5;
/// The thinnest and the thickest strand of a class's web.
pub(crate) const WEB_RADIUS: (f32, f32) = (0.006, 0.035);
/// The seconds of one breath of the graph.
pub(crate) const BREATH_SECONDS: f32 = 5.0;
/// The most a hull swells or sags, as a share of its radius: a larger swing is drawn at this.
pub(crate) const MOST_SWELL: f32 = 0.35;
/// A swing in any figure of a class at least this share of its value before is a spasm.
///
/// Designed, for display only.
pub(crate) const SPASM_SHARE: f32 = 0.10;
/// How far a spasm jolts the hull, as a share of its radius, how fast it shudders and how fast
/// it dies away, in the seconds after the start of a breath.
const SPASM_DEPTH: f32 = 0.12;
const SPASM_HERTZ: f32 = 7.0;
const SPASM_DECAY: f32 = 4.0;

/// The colour of a medium. Hours are arterial red, money gold, commodities verdigris.
pub(crate) const fn medium_colour(medium: FlowMedium) -> Color {
    match medium {
        FlowMedium::Hours => theme::FLOW_HOURS,
        FlowMedium::Money => theme::FLOW_MONEY,
        FlowMedium::Commodities => theme::FLOW_COMMODITIES,
    }
}

/// The heaviest flow of each medium in one scene: the scales the widths are set on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FlowScale {
    hours: u128,
    money: u128,
}

impl FlowScale {
    /// The heaviest flow of hours and of money in `flows`.
    pub(crate) fn of<'a>(flows: impl IntoIterator<Item = &'a SceneFlow>) -> Self {
        flows
            .into_iter()
            .fold(Self::default(), |scale, flow| match flow.amount {
                FlowAmount::Hours(figure) => Self {
                    hours: scale.hours.max(figure),
                    ..scale
                },
                FlowAmount::Money(figure) => Self {
                    money: scale.money.max(u128::from(figure)),
                    ..scale
                },
            })
    }

    /// The figure's share of the heaviest flow of its medium, from 0 to 1; 0 when no flow of
    /// that medium carries anything.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "a display share needs no more than the 24 bits of an f32, and it lies in 0..=1"
    )]
    pub(crate) fn share(self, amount: FlowAmount) -> f32 {
        let heaviest = match amount.medium() {
            FlowMedium::Hours => self.hours,
            FlowMedium::Money => self.money,
            FlowMedium::Commodities => 0,
        };
        if heaviest == 0 {
            return 0.0;
        }
        (amount.figure().min(heaviest) as f64 / heaviest as f64) as f32
    }

    /// The radius of the shaft of a flow of `amount`: its share of the radius of the heaviest
    /// flow of its medium, so the radii keep the figures' proportion within a medium.
    pub(crate) fn radius(self, amount: FlowAmount) -> f32 {
        let heaviest = match amount.medium() {
            FlowMedium::Hours => HOURS_RADIUS,
            FlowMedium::Money | FlowMedium::Commodities => MONEY_RADIUS,
        };
        heaviest * self.share(amount)
    }
}

/// The particles that run along a flow whose figure is `share` of the heaviest of its medium:
/// none for an empty flow, at least one for any other, and [`MOST_PARTICLES`] for the heaviest.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the count is at most MOST_PARTICLES, and the share lies in 0..=1"
)]
pub(crate) fn particle_count(share: f32) -> u32 {
    if share.is_nan() || share <= 0.0 {
        return 0;
    }
    ((share.min(1.0) * MOST_PARTICLES as f32).ceil() as u32).clamp(1, MOST_PARTICLES)
}

/// How far along its flow, from 0 at the tail to under 1 at the head, particle `index` of
/// `count` is `seconds` into the scene. The particles of one flow stand evenly spaced.
#[expect(
    clippy::cast_precision_loss,
    reason = "index and count are at most MOST_PARTICLES"
)]
pub(crate) fn particle_place(seconds: f32, index: u32, count: u32) -> f32 {
    let spacing = if count == 0 {
        0.0
    } else {
        index as f32 / count as f32
    };
    (seconds / PARTICLE_LAP_SECONDS + spacing).rem_euclid(1.0)
}

/// Where the tendril of imperial rent into a class at `class` is rooted: beyond the edge of a
/// layout of `extent`, out from the centre through the class, in the plane square to `axis`
/// (the plane of the class ring), so the tendril reaches in across the view and not at the
/// camera.
pub(crate) fn periphery_root(class: Vec3, extent: f32, axis: Vec3) -> Vec3 {
    let axis = axis.try_normalize().unwrap_or(Vec3::Y);
    let flat = class - axis * class.dot(axis);
    let out = flat
        .try_normalize()
        .unwrap_or_else(|| axis.any_orthonormal_vector());
    out * extent.max(f32::EPSILON) * PERIPHERY_REACH
}

/// Where a tendril of `kind` into a class at `class` is rooted: a rent's at
/// [`periphery_root`]; a won raise's past the clock as far out, turned [`WON_ROOT_TURN`] about
/// `axis`, so it reaches in beside the rent that pays it and not along it.
pub(crate) fn tendril_root(kind: FlowKind, class: Vec3, extent: f32, axis: Vec3) -> Vec3 {
    let root = periphery_root(class, extent, axis);
    match kind {
        FlowKind::WonFromRent => {
            Quat::from_axis_angle(axis.try_normalize().unwrap_or(Vec3::Y), WON_ROOT_TURN) * root
        }
        _ => root,
    }
}

/// The points of a tendril from its `root` to its `tip`, [`TENDRIL_SEGMENTS`] segments,
/// `seconds` into the scene. It writhes to the side square to `axis`, as far as `share` (the
/// rent's share of the heaviest flow of hours) times [`WRITHE_SHARE`] of its length; its ends
/// hold still. A share of 0 is a straight tendril.
#[expect(clippy::cast_precision_loss, reason = "the segments are few")]
pub(crate) fn tendril_points(
    root: Vec3,
    tip: Vec3,
    axis: Vec3,
    share: f32,
    seconds: f32,
) -> Vec<Vec3> {
    let span = tip - root;
    let length = span.length();
    let direction = span.try_normalize().unwrap_or(Vec3::X);
    let side = direction
        .cross(axis)
        .try_normalize()
        .unwrap_or_else(|| direction.any_orthonormal_vector());
    let reach = length * WRITHE_SHARE * share.clamp(0.0, 1.0);
    (0..=TENDRIL_SEGMENTS)
        .map(|step| {
            let along = step as f32 / TENDRIL_SEGMENTS as f32;
            let envelope = (PI * along).sin();
            let wave = (TAU * (along * WRITHE_WAVES - seconds / WRITHE_SECONDS)).sin();
            root + span * along + side * (reach * envelope * wave)
        })
        .collect()
}

/// The radius of segment `along` (0 at the root, 1 at the class) of a tendril whose width at
/// its class is `radius`: the figure where it meets the class, flaring towards the root.
pub(crate) fn tendril_radius(radius: f32, along: f32) -> f32 {
    radius * (1.0 + (ROOT_FLARE - 1.0) * (1.0 - along.clamp(0.0, 1.0)))
}

/// One strand of a class's web.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WebStrand {
    /// The class whose web it is.
    pub(crate) class: ClassRelation,
    /// The ids of the two nodes it joins.
    pub(crate) from: String,
    pub(crate) to: String,
    /// The strength of the strand, from 0 to 1: the households the class shares with the
    /// node, as a share of its most shared node. A strand of the rim takes the weaker of the
    /// two spokes it joins.
    pub(crate) share: f32,
}

/// The web of each class: a spoke from the class to each group or owner it shares households
/// with, and a rim through those nodes from the most shared to the least, closed when it holds
/// three or more. In class order, then spokes before rim.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a display share needs no more than the 24 bits of an f32, and it lies in 0..=1"
)]
pub(crate) fn class_webs(scene: &ClassScene) -> Vec<WebStrand> {
    // Each class's linked nodes and the households it shares with each.
    let mut linked: BTreeMap<ClassRelation, Vec<(String, u64)>> = BTreeMap::new();
    for edge in &scene.edges {
        let Some((anchor, members)) = edge.spokes.split_first() else {
            continue;
        };
        for member in members {
            let class = scene
                .nodes
                .iter()
                .find(|node| node.id == member.node)
                .and_then(|node| node.class);
            if let Some(class) = class {
                if member.households > 0 {
                    linked
                        .entry(class)
                        .or_default()
                        .push((anchor.node.clone(), member.households));
                }
            }
        }
    }
    let mut strands = Vec::new();
    for (class, mut anchors) in linked {
        anchors.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let most = anchors.first().map_or(0, |anchor| anchor.1);
        let share = |households: u64| -> f32 {
            if most == 0 {
                0.0
            } else {
                (households as f64 / most as f64) as f32
            }
        };
        let id = mapping::class_id(class);
        for (anchor, households) in &anchors {
            strands.push(WebStrand {
                class,
                from: id.clone(),
                to: anchor.clone(),
                share: share(*households),
            });
        }
        let rim: Vec<(usize, usize)> = match anchors.len() {
            0 | 1 => Vec::new(),
            2 => vec![(0, 1)],
            count => (0..count)
                .map(|index| (index, (index + 1) % count))
                .collect(),
        };
        for (a, b) in rim {
            strands.push(WebStrand {
                class,
                from: anchors[a].0.clone(),
                to: anchors[b].0.clone(),
                share: share(anchors[a].1.min(anchors[b].1)),
            });
        }
    }
    strands
}

/// The radius of a strand of this share.
pub(crate) fn web_radius(share: f32) -> f32 {
    WEB_RADIUS.0 + (WEB_RADIUS.1 - WEB_RADIUS.0) * share.clamp(0.0, 1.0).sqrt()
}

/// How a class breathes this period, from its figures and those of the period before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ClassPulse {
    /// How far the class grew (above 0) or shrank (below 0), as a share of its size before,
    /// held to [`MOST_SWELL`] either way. Its size is its persons, or for a class of money with
    /// no person its income.
    pub(crate) swell: f32,
    /// Whether some figure of the class swung by [`SPASM_SHARE`] or more.
    pub(crate) spasm: bool,
}

/// The change from `before` to `now` as a share of `before`; a figure that rose from nothing
/// counts as a whole share, and one that stayed at nothing as none.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a display share needs no more than the 24 bits of an f32"
)]
fn change(before: u64, now: u64) -> f32 {
    match (before, now) {
        (0, 0) => 0.0,
        (0, _) => 1.0,
        _ => ((now as f64 - before as f64) / before as f64) as f32,
    }
}

impl ClassPulse {
    /// The pulse of a class read as `now` after it was read as `before` in the period before.
    pub(crate) fn between(before: &ClassNode, now: &ClassNode) -> Self {
        let size = if now.persons > 0 || before.persons > 0 {
            change(before.persons, now.persons)
        } else {
            change(before.income_micros, now.income_micros)
        };
        let swings = [
            change(before.persons, now.persons),
            change(before.hours, now.hours),
            change(before.hours_commanded_micros, now.hours_commanded_micros),
            change(before.income_micros, now.income_micros),
            change(
                before.imperial_rent_micros.unwrap_or(0),
                now.imperial_rent_micros.unwrap_or(0),
            ),
        ];
        Self {
            swell: size.clamp(-MOST_SWELL, MOST_SWELL),
            spasm: swings.iter().any(|swing| swing.abs() >= SPASM_SHARE),
        }
    }
}

/// The pulse of each class that stands in both readings, by class. A class read in one period
/// alone has no pulse, and is still.
pub(crate) fn class_pulses(
    before: &[ClassNode],
    now: &[ClassNode],
) -> BTreeMap<ClassRelation, ClassPulse> {
    now.iter()
        .filter(|class| class.households > 0)
        .filter_map(|class| {
            let earlier = before
                .iter()
                .find(|earlier| earlier.relation == class.relation && earlier.households > 0)?;
            Some((class.relation, ClassPulse::between(earlier, class)))
        })
        .collect()
}

/// The scale of a class's hull `seconds` into the scene, as a multiple of its laid-out radius.
///
/// Over each breath of [`BREATH_SECONDS`] the hull swells to `1 + swell` and back: out for a
/// class that grew, in for one that shrank. A spasm adds a shudder that dies away at the start
/// of each breath. A still class is drawn at 1.
pub(crate) fn breath_scale(pulse: ClassPulse, seconds: f32) -> f32 {
    let phase = seconds.rem_euclid(BREATH_SECONDS);
    let breath = 0.5 - 0.5 * (TAU * phase / BREATH_SECONDS).cos();
    let jolt = if pulse.spasm {
        SPASM_DEPTH * (-SPASM_DECAY * phase).exp() * (TAU * SPASM_HERTZ * phase).sin()
    } else {
        0.0
    };
    (1.0 + pulse.swell * breath + jolt).max(0.05)
}

#[cfg(test)]
#[path = "visuals_tests.rs"]
mod tests;
