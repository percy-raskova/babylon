//! How a card moves: it is thrown, laid or lifted, and it lands where it belongs.
//!
//! Only the card's drawing moves. The node that takes the pointer keeps its place, so a card that lifts
//! never slides out from under the pointer, and nothing around it is laid out again.

use bevy::math::{Rot2, Vec2};
use bevy::prelude::{Commands, Component, Event, Query, Res, Resource, Time};
use bevy::ui::{UiTransform, Val2};

/// Whether things move, as the player set it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource)]
pub enum Motion {
    /// They move.
    #[default]
    Full,
    /// They stand where they belong at once.
    Reduced,
}

/// Where a card's drawing is, from the place the layout gave it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Pixels right and down.
    pub shift: Vec2,
    /// Degrees, clockwise.
    pub turn: f32,
    /// Times its size.
    pub scale: f32,
}

impl Pose {
    /// Flat in its place.
    pub const FLAT: Self = Self {
        shift: Vec2::ZERO,
        turn: 0.0,
        scale: 1.0,
    };

    /// This pose with another shift.
    #[must_use]
    pub const fn at(self, x: f32, y: f32) -> Self {
        Self {
            shift: Vec2::new(x, y),
            ..self
        }
    }

    /// This pose with another turn.
    #[must_use]
    pub const fn turned(self, turn: f32) -> Self {
        Self { turn, ..self }
    }

    /// This pose with another scale.
    #[must_use]
    pub const fn scaled(self, scale: f32) -> Self {
        Self { scale, ..self }
    }

    fn values(self) -> [f32; 4] {
        [self.shift.x, self.shift.y, self.turn, self.scale]
    }

    const fn from_values([x, y, turn, scale]: [f32; 4]) -> Self {
        Self {
            shift: Vec2::new(x, y),
            turn,
            scale,
        }
    }

    fn transform(self) -> UiTransform {
        UiTransform {
            translation: Val2::px(self.shift.x, self.shift.y),
            scale: Vec2::splat(self.scale),
            rotation: Rot2::degrees(self.turn),
        }
    }
}

/// How a card gets to where it belongs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gait {
    /// Thrown down by hand: quick, a little too far, then still.
    #[default]
    Thrown,
    /// Fed by a machine: one speed, a dead stop.
    Fed,
    /// Struck down on the table, as a stamp is.
    Stamped,
}

impl Gait {
    /// The seconds from when a card sets out to when it is heard to touch down.
    const fn touches_down(self) -> f32 {
        match self {
            Self::Thrown => 0.1,
            Self::Fed => FED_SECONDS,
            Self::Stamped => 0.07,
        }
    }
}

/// What a card is heard to do. The kit says when, and the game plays it.
#[derive(Clone, Copy, Debug, Event, PartialEq, Eq)]
pub enum CardCue {
    /// It touched down, as it was dealt.
    Landed(Gait),
    /// It was picked up from where it lay.
    Lifted,
}

/// The seconds a fed card takes.
const FED_SECONDS: f32 = 0.16;
/// The spring of a thrown card: its pull and what holds it back. The pair overshoots once.
const PULL: f32 = 520.0;
const DRAG: f32 = 30.0;
/// The longest step of the spring, in seconds. A slow frame is taken in several.
const STEP: f32 = 1.0 / 120.0;
/// The most steps one frame takes, so a stall never costs more than a tenth of a second of motion.
const MOST_STEPS: u8 = 12;
/// What each value may be off by when a card is taken to be there: pixels, pixels, degrees, size.
const CLOSE: [f32; 4] = [0.2, 0.2, 0.05, 0.002];

/// A card's drawing on its way from one pose to another.
#[derive(Clone, Component, Debug)]
#[require(UiTransform)]
pub struct CardMotion {
    now: [f32; 4],
    speed: [f32; 4],
    to: Pose,
    from: [f32; 4],
    wait: f32,
    run: f32,
    gait: Gait,
    settled: Settled,
    heard: Heard,
}

/// Whether a motion has anything left to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Settled {
    There,
    OnItsWay,
}

/// Whether a card's landing is still to be heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heard {
    Already,
    NotYet,
}

impl CardMotion {
    /// A card that lies at `pose`.
    #[must_use]
    pub fn lying(pose: Pose) -> Self {
        Self {
            now: pose.values(),
            speed: [0.0; 4],
            to: pose,
            from: pose.values(),
            wait: 0.0,
            run: 0.0,
            gait: Gait::default(),
            settled: Settled::OnItsWay,
            heard: Heard::Already,
        }
    }

    /// A card that goes from `from` to `to` after `wait` seconds.
    #[must_use]
    pub fn dealt(from: Pose, to: Pose, gait: Gait, wait: f32) -> Self {
        Self {
            to,
            wait,
            gait,
            heard: Heard::NotYet,
            ..Self::lying(from)
        }
    }

    /// Sends the card to `pose`, from wherever it is now.
    pub fn send(&mut self, pose: Pose) {
        if self.to == pose {
            return;
        }
        self.to = pose;
        self.from = self.now;
        self.run = 0.0;
        self.settled = Settled::OnItsWay;
    }

    /// Where the card is going.
    #[must_use]
    pub const fn destination(&self) -> Pose {
        self.to
    }

    /// What is heard now: a card that was dealt is heard once, as it touches down.
    fn cue(&mut self) -> Option<CardCue> {
        let down = self.settled == Settled::There || self.run >= self.gait.touches_down();
        (down && self.heard == Heard::NotYet).then(|| {
            self.heard = Heard::Already;
            CardCue::Landed(self.gait)
        })
    }

    fn land(&mut self) {
        self.now = self.to.values();
        self.speed = [0.0; 4];
        self.wait = 0.0;
        self.settled = Settled::There;
    }

    fn step(&mut self, seconds: f32) {
        let goal = self.to.values();
        self.run += seconds;
        if self.gait == Gait::Fed {
            let share = (self.run / FED_SECONDS).min(1.0);
            for ((now, from), goal) in self.now.iter_mut().zip(self.from).zip(goal) {
                *now = from + (goal - from) * share;
            }
            if share >= 1.0 {
                self.land();
            }
            return;
        }
        let mut left = seconds;
        for _ in 0..MOST_STEPS {
            if left <= 0.0 {
                break;
            }
            let dt = left.min(STEP);
            left -= dt;
            for ((now, speed), goal) in self.now.iter_mut().zip(&mut self.speed).zip(goal) {
                *speed += ((goal - *now) * PULL - *speed * DRAG) * dt;
                *now += *speed * dt;
            }
        }
        let there = self.now.iter().zip(goal).zip(self.speed).zip(CLOSE).all(
            |(((now, goal), speed), close)| {
                (goal - now).abs() < close && speed.abs() < close * 20.0
            },
        );
        if there {
            self.land();
        }
    }
}

/// Moves every card that is on its way. A card that is there costs nothing but the look.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub(super) fn move_cards(
    time: Res<Time>,
    motion: Res<Motion>,
    mut cards: Query<(&mut CardMotion, &mut UiTransform)>,
    mut commands: Commands,
) {
    for (mut card, mut transform) in &mut cards {
        if card.settled == Settled::There {
            continue;
        }
        if *motion == Motion::Reduced {
            card.land();
        } else {
            let mut seconds = time.delta_secs();
            if card.wait > 0.0 {
                let waited = card.wait.min(seconds);
                card.wait -= waited;
                seconds -= waited;
            }
            if seconds > 0.0 {
                card.step(seconds);
            }
        }
        *transform = Pose::from_values(card.now).transform();
        if let Some(cue) = card.cue() {
            commands.trigger(cue);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CardCue, CardMotion, Gait, Pose, Settled};

    fn run(card: &mut CardMotion) -> Vec<f32> {
        let mut path = Vec::new();
        for _ in 0..240 {
            if card.settled == Settled::There {
                break;
            }
            card.step(1.0 / 60.0);
            path.push(card.now[0]);
        }
        path
    }

    #[test]
    fn a_thrown_card_goes_a_little_too_far_and_lands_exactly() {
        let to = Pose::FLAT.at(100.0, 0.0);
        let mut card = CardMotion::dealt(Pose::FLAT, to, Gait::Thrown, 0.0);
        let path = run(&mut card);
        let furthest = path.iter().copied().fold(f32::MIN, f32::max);
        assert!(furthest > 101.0 && furthest < 125.0, "{furthest}");
        assert_eq!(Pose::from_values(card.now), to);
        assert!(path.len() < 60, "a card lands within a second");
    }

    #[test]
    fn a_fed_card_never_passes_its_place() {
        let to = Pose::FLAT.at(100.0, 0.0);
        let mut card = CardMotion::dealt(Pose::FLAT, to, Gait::Fed, 0.0);
        let path = run(&mut card);
        assert!(path.iter().all(|x| *x <= 100.0));
        assert!(path.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!(Pose::from_values(card.now), to);
    }

    #[test]
    fn a_dealt_card_is_heard_once_and_a_card_that_lies_never() {
        for gait in [Gait::Thrown, Gait::Fed, Gait::Stamped] {
            let mut card = CardMotion::dealt(Pose::FLAT.at(0.0, 200.0), Pose::FLAT, gait, 0.0);
            let mut heard = Vec::new();
            for _ in 0..120 {
                card.step(1.0 / 60.0);
                heard.extend(card.cue());
            }
            assert_eq!(heard, vec![CardCue::Landed(gait)]);
        }
        let mut card = CardMotion::lying(Pose::FLAT);
        card.send(Pose::FLAT.at(0.0, -10.0));
        run(&mut card);
        assert_eq!(card.cue(), None);
    }
}
