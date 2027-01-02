//! Where the eyes and the teeth of the head stand on its plate, and how large each is.
//!
//! The picture under them is `design/bevy-assets/cards/card_head.py`, which holds the same sockets and the same mouth.
//! Nothing here is chosen for its look alone. A ring's area is the hours its people gave. The light inside it is what
//! comes back of them, and the light round it is what those paid past their hours get beyond them. A tooth's area is its
//! hours on one scale for both jaws.

use bevy::math::{Rect, Vec2};

use super::reading::HOUR;
use super::{Head, Sight, Tooth};

/// The plate, in the units everything on it is placed in.
pub(super) const PLATE: Vec2 = Vec2::new(1326.0, 688.0);
/// The part of the plate the engraved head covers.
pub(super) const ENGRAVED: Rect = Rect {
    min: Vec2::new(315.0, 16.0),
    max: Vec2::new(1011.0, 632.0),
};
/// How many times the radius of its ring half the picture of Φ is, with its glow.
const GLOW: f32 = 2.55;
/// The radius of Φ's ring: in the great socket, and between the teeth.
const RINGS: (f32, f32) = (56.0, 40.0);
/// The socket of the one great eye.
const GREAT: Vec2 = Vec2::new(663.0, 214.0);
/// The great eye the jaws hold.
const BITTEN: Vec2 = Vec2::new(480.0, 470.0);
/// The sockets on the crown, from the left.
const CROWN: [Vec2; 4] = [
    Vec2::new(366.9, 197.1),
    Vec2::new(469.2, 97.3),
    Vec2::new(856.8, 97.3),
    Vec2::new(959.1, 197.1),
];
/// Where the rivals stand, outside the head: the eye of the first, and the step to the next.
const RIVALS: (Vec2, Vec2) = (Vec2::new(1071.0, 557.0), Vec2::new(0.0, 58.0));
/// The row of small eyes between the jaws: its first, and its last.
const GRIP: (Vec2, Vec2) = (Vec2::new(664.0, 450.0), Vec2::new(853.0, 502.0));
/// How far apart two eyes of the row stand when each has its whole size.
const APART: f32 = 37.5;
/// The mouth: its middle, and half its width and its height.
const MOUTH: (Vec2, Vec2) = (Vec2::new(663.0, 474.0), Vec2::new(250.0, 118.0));
/// Where the upper row of teeth starts, and how wide it is.
const ROW: (f32, f32) = (453.0, 420.0);
/// How many times as long as it is wide a tooth is.
pub(super) const LONG: f32 = 1.75;
/// The longest a tooth may be, so that a jaw of a few teeth still bites inside the mouth.
const LONGEST: f32 = 140.0;

/// How wide the tooth of a billion hours is.
const BILLION: f32 = 6.5;
/// The gap a tooth leaves in the gum.
const GAP: f32 = 16.0;

/// How an eye is drawn: the hour it is held against, and how much white and iris stand around it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rank {
    ring: f32,
    iris: f32,
    white: f32,
}

const ON_THE_CROWN: Rank = Rank {
    ring: 11.5,
    iris: 3.2,
    white: 2.6,
};
const IN_THE_GRIP: Rank = Rank {
    ring: 11.0,
    ..ON_THE_CROWN
};

/// One eye: its middle, and the radius of each of its circles from the outside in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Eye {
    pub(super) middle: Vec2,
    pub(super) white: f32,
    pub(super) iris: f32,
    /// The hours that come back of those given, nobody counted for more than they gave.
    pub(super) pupil: f32,
    /// The hours given.
    pub(super) ring: f32,
    /// Those and the hours that some get beyond their own: the light round the ring. No wider than the ring where
    /// nobody does.
    pub(super) past: f32,
}

/// The small eyes of a head.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Eyes {
    pub(super) crown: Vec<Eye>,
    pub(super) grip: Vec<Eye>,
    pub(super) rivals: Vec<Eye>,
}

/// One tooth: the box it fills. A tooth of the upper jaw points down, and one of the lower jaw up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Set {
    pub(super) place: Rect,
}

/// Where Φ stands in the great socket, and the third world's between the teeth.
pub(super) fn signs() -> (Rect, Rect) {
    let sign =
        |middle: Vec2, ring: f32| Rect::from_center_half_size(middle, Vec2::splat(ring * GLOW));
    (sign(GREAT, RINGS.0), sign(BITTEN, RINGS.1))
}

fn eye(middle: Vec2, rank: Rank, scale: f32, sight: &Sight) -> Eye {
    let ring = rank.ring * scale;
    let of_an_hour = |hours: u64| {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a radius on screen needs no more digits than a float holds"
        )]
        let share = sight.of_an_hour(hours) as f32 / HOUR as f32;
        share
    };
    let pupil = ring * of_an_hour(sight.back).sqrt();
    let past = ring * (1.0 + of_an_hour(sight.beyond)).sqrt();
    let iris = past + rank.iris * scale;
    Eye {
        middle,
        white: iris + rank.white * scale,
        iris,
        pupil,
        ring,
        past,
    }
}

/// `count` as a length. A plate holds a dozen eyes and two dozen teeth.
fn steps(count: usize) -> f32 {
    u16::try_from(count).map_or(f32::from(u16::MAX), f32::from)
}

/// Where every eye stands. The crown has four sockets; a fifth country there would share the row with the others, so
/// the row is spread anew along the crown.
pub(super) fn eyes(head: &Head) -> Eyes {
    let on_the_crown = |at: usize| {
        CROWN
            .get(at)
            .filter(|_| head.crown.len() <= CROWN.len())
            .copied()
            .unwrap_or_else(|| {
                let turn = (196.0 + 148.0 * steps(at) / steps(head.crown.len() - 1)).to_radians();
                Vec2::new(663.0 + 308.0 * turn.cos(), 252.0 + 199.0 * turn.sin())
            })
    };
    let (first, last) = GRIP;
    let (outside, below) = RIVALS;
    let gaps = steps(head.grip.len().saturating_sub(1)).max(1.0);
    let step = ((last - first) / gaps).clamp_length_max(APART * 1.04);
    let scale = (step.length() / APART).min(1.0);
    Eyes {
        crown: head
            .crown
            .iter()
            .enumerate()
            .map(|(at, sight)| eye(on_the_crown(at), ON_THE_CROWN, 1.0, sight))
            .collect(),
        grip: head
            .grip
            .iter()
            .enumerate()
            .map(|(at, sight)| eye(first + step * steps(at), IN_THE_GRIP, scale, sight))
            .collect(),
        rivals: head
            .rivals
            .iter()
            .enumerate()
            .map(|(at, sight)| eye(outside + below * steps(at), ON_THE_CROWN, 1.0, sight))
            .collect(),
    }
}

/// The edge of the mouth at `x`: its upper lip, or its lower.
fn lip(x: f32, upper: bool) -> f32 {
    let (middle, half) = MOUTH;
    let along = ((x - middle.x) / half.x).clamp(-1.0, 1.0);
    let rise = half.y * (1.0 - along * along).sqrt() * 0.985;
    if upper {
        middle.y - rise - 3.0
    } else {
        middle.y + rise + 3.0
    }
}

/// Where the teeth of both jaws stand. Both rows take one scale, the same in every period, so equal hours are equal
/// areas wherever they stand and a jaw that takes less has less in it. Only a row too long for its gum, or a tooth too
/// long for the mouth, draws the whole of them smaller. A tooth with no hours leaves a gap.
pub(super) fn teeth(head: &Head) -> (Vec<Set>, Vec<Set>) {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a width on screen needs no more digits than a float holds"
    )]
    let side = |tooth: &Tooth| (tooth.hours as f32 / 1.0e9).sqrt() * BILLION;
    let widths = |jaw: &[Tooth]| -> Vec<f32> { jaw.iter().map(side).collect() };
    let (upper, lower) = (widths(&head.upper), widths(&head.lower));
    let gaps = |jaw: &[f32]| GAP * steps(jaw.iter().filter(|width| **width <= 0.0).count());
    let (start, gum) = ROW;
    let mut scale = 1.0_f32;
    for jaw in [&upper, &lower] {
        let whole: f32 = jaw.iter().sum();
        let largest = jaw.iter().copied().fold(0.0, f32::max);
        if whole > 0.0 {
            scale = scale
                .min((gum - gaps(jaw)) / whole)
                .min(LONGEST / (LONG * largest));
        }
    }
    let row = |jaw: &[f32], from: f32, to: f32, downward: bool| {
        let whole = jaw.iter().sum::<f32>() * scale + gaps(jaw);
        let mut x = from + (to - from - whole) * 0.5;
        jaw.iter()
            .map(|width| {
                let width = width * scale;
                let (middle, long) = (x + width * 0.5, width * LONG);
                x += if width > 0.0 { width } else { GAP };
                let gum = lip(middle, downward);
                let top = if downward { gum } else { gum - long };
                Set {
                    place: Rect::new(middle - width * 0.5, top, middle + width * 0.5, top + long),
                }
            })
            .collect()
    };
    (
        row(&upper, start, start + gum, true),
        row(&lower, start, start + gum, false),
    )
}
