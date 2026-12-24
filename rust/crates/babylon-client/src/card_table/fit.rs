//! Fitting the names round the people, so that no name covers a person, a sign or another name.
//!
//! Six names have sixteen places each beside their balls. The names are placed together: a name
//! that takes the best place for itself can leave none for the next one.

use bevy::prelude::*;

/// The gap between a ball and its name, in pixels.
const GAP: f32 = 3.0;
/// What a name pays for leaving the place it has.
const STAY: f32 = 20.0;
/// How much of a ball's box counts as the ball: its corners are empty.
const ROUND: f32 = 0.86;
/// The places looked at before the best one found so far is taken.
const LOOKS: u32 = 100_000;

/// The room two boxes share.
pub(super) fn shared(first: Rect, second: Rect) -> f32 {
    let both = first.intersect(second);
    if both.is_empty() {
        0.0
    } else {
        both.width() * both.height()
    }
}

/// The boxes a name of `size` can take beside a ball, the best first: over it, under it, at each
/// side, and round its corners.
fn beside(ball: Rect, size: Vec2) -> [Rect; 16] {
    let middle = ball.center();
    let half = size * 0.5;
    let (over, under) = (ball.min.y - half.y - GAP, ball.max.y + half.y + GAP);
    let (left, right) = (ball.min.x - half.x - GAP, ball.max.x + half.x + GAP);
    let (high, low) = (middle.y - half.y, middle.y + half.y);
    let (west, east) = (middle.x - half.x * 0.6, middle.x + half.x * 0.6);
    [
        (middle.x, over),
        (middle.x, under),
        (right, middle.y),
        (left, middle.y),
        (right, over),
        (left, over),
        (right, under),
        (left, under),
        (right, high),
        (left, high),
        (right, low),
        (left, low),
        (east, over),
        (west, over),
        (east, under),
        (west, under),
    ]
    .map(|at| Rect::from_center_size(at.into(), size))
}

/// A place a name can take: what it costs by itself, which place it is, and where.
#[derive(Clone, Copy, Debug)]
struct Seat {
    cost: f32,
    side: usize,
    at: Rect,
}

/// The names being placed, one after the other.
struct Search {
    seats: Vec<Vec<Seat>>,
    /// The least that the names from each one on can cost.
    rest: Vec<f32>,
    best: (f32, Vec<usize>),
    looks: u32,
}

impl Search {
    fn go(&mut self, taken: &mut Vec<usize>, cost: f32) {
        let name = taken.len();
        if name == self.seats.len() {
            self.best = (cost, taken.clone());
            return;
        }
        for seat in 0..self.seats[name].len() {
            let Seat { cost: own, at, .. } = self.seats[name][seat];
            // The seats are in the order of their cost, so no later one can do better.
            if cost + own + self.rest[name + 1] >= self.best.0 || self.looks == 0 {
                return;
            }
            self.looks -= 1;
            let covers: f32 = taken
                .iter()
                .enumerate()
                .map(|(other, seat)| shared(at, self.seats[other][*seat].at))
                .sum();
            let cost = cost + own + covers * 3.0;
            if cost + self.rest[name + 1] < self.best.0 {
                taken.push(seat);
                self.go(taken, cost);
                taken.pop();
            }
        }
    }
}

/// The side of its ball each name takes. `kept` are the boxes that no name may cover, `room` is
/// the board, and `last` are the sides the names have now.
pub(super) fn names(
    balls: &[Rect],
    sizes: &[Vec2],
    kept: &[Rect],
    room: Rect,
    last: &[usize],
) -> Vec<usize> {
    let round: Vec<Rect> = balls
        .iter()
        .map(|ball| Rect::from_center_size(ball.center(), ball.size() * ROUND))
        .collect();
    let seats: Vec<Vec<Seat>> = balls
        .iter()
        .zip(sizes)
        .enumerate()
        .map(|(name, (ball, size))| {
            let mut order = 0.0;
            let mut seats: Vec<Seat> = beside(*ball, *size)
                .into_iter()
                .enumerate()
                .map(|(side, at)| {
                    let covers: f32 = kept
                        .iter()
                        .chain(&round)
                        .map(|box_| shared(at, *box_))
                        .sum();
                    let outside = size.x * size.y - shared(at, room);
                    let moves = if last.get(name) == Some(&side) {
                        0.0
                    } else {
                        STAY
                    };
                    order += 1.0;
                    Seat {
                        cost: covers * 2.0 + outside * 4.0 + moves + order,
                        side,
                        at,
                    }
                })
                .collect();
            seats.sort_by(|a, b| a.cost.total_cmp(&b.cost));
            seats
        })
        .collect();
    let mut rest = vec![0.0];
    for seats in seats.iter().rev() {
        let lowest = seats.first().map_or(0.0, |seat| seat.cost);
        rest.insert(0, rest[0] + lowest);
    }
    let mut search = Search {
        best: (f32::INFINITY, vec![0; seats.len()]),
        seats,
        rest,
        looks: LOOKS,
    };
    search.go(&mut Vec::new(), 0.0);
    search
        .best
        .1
        .iter()
        .zip(&search.seats)
        .map(|(seat, seats)| seats[*seat].side)
        .collect()
}

/// The box a name of `size` takes at this side of a ball.
pub(super) fn at_side(ball: Rect, size: Vec2, which: usize) -> Rect {
    beside(ball, size)[which]
}

/// The first of `places` that covers the least of `kept`.
pub(super) fn clearest(places: &[Rect], kept: &[Rect]) -> Option<Rect> {
    let covers = |place: &Rect| kept.iter().map(|other| shared(*place, *other)).sum::<f32>();
    places.iter().copied().reduce(|best, next| {
        if covers(&next) < covers(&best) - 1.0 {
            next
        } else {
            best
        }
    })
}

#[cfg(test)]
#[path = "fit_tests.rs"]
mod tests;
