//! Whole games by the bots, each board looked at as the player sees it: nobody leaves the window,
//! and the names keep clear.

use babylon_card_table::bots::{Bot, Player};
use babylon_card_table::{Board, Game, Group, Move, Setup};
use bevy::prelude::*;

use super::{at_side, clearest, names, shared, ROUND};
use crate::card_table::ground::{self, Sign};
use crate::card_table::{aim, county, FOOT, LEFT, PAGE, RIGHT};
use crate::class_layout::LayoutPositions;
use crate::classes::scene::{ClassesOrbit, FIELD_OF_VIEW};
use crate::classes::standing::{Standing, WellKind};
use crate::classes::wells;

/// The room of the board on the page, as the camera of the table sees it.
struct View {
    room: Rect,
    plate: Transform,
    eye: Transform,
}

impl View {
    fn of(page: Vec2) -> Self {
        let room = Rect::new(LEFT, 0.0, page.x - RIGHT, page.y - FOOT);
        let positions = LayoutPositions::default();
        let mut orbit = ClassesOrbit::default();
        orbit.frame(
            crate::classes::scene::layout_extent(&positions),
            room.width() / room.height(),
        );
        aim::hold_the_eye(&mut orbit, &positions);
        Self {
            room,
            plate: wells::plate_transform(&positions),
            eye: orbit.rig.transform(),
        }
    }

    fn see(&self, at: Vec3) -> Vec2 {
        let at = self
            .eye
            .compute_affine()
            .inverse()
            .transform_point3(self.plate.transform_point(at));
        let half = self.room.height() * 0.5 / (FIELD_OF_VIEW * 0.5).tan();
        self.room.center() + Vec2::new(at.x, -at.y) * half / -at.z
    }

    fn balls(&self, standing: &Standing) -> Vec<Rect> {
        standing
            .balls
            .iter()
            .map(|ball| {
                let middle = self.see(ball.at);
                let radius = middle.distance(self.see(ball.at + self.eye.up() * ball.radius));
                Rect::from_center_size(middle, Vec2::splat(radius * 2.0))
            })
            .collect()
    }

    fn signs(&self, standing: &Standing, balls: &[Rect]) -> Vec<Rect> {
        let depths = standing.depths();
        // As large as they are in the window: Φ's with its caption, and the signs of the wells.
        let phi = Vec2::new(92.0, 145.0);
        let at = self.see(ground::sign_places(Sign::Phi)[0]) - Vec2::Y * phi.y * 0.42;
        let mut signs = vec![ground::within(at, phi, self.room)];
        for (kind, wide) in WellKind::ALL.into_iter().zip([140.0, 146.0, 70.0]) {
            let places: Vec<Rect> = ground::sign_places(Sign::Well(kind))
                .into_iter()
                .map(|at| {
                    let at = Vec3::new(at.x, Standing::height(depths, at.xz()), at.z);
                    ground::within(self.see(at), Vec2::new(wide, 34.0), self.room)
                })
                .collect();
            let kept: Vec<Rect> = ground::kept(self.room)
                .into_iter()
                .chain(signs.iter().copied())
                .chain(balls.iter().copied())
                .collect();
            signs.extend(clearest(&places, &kept));
        }
        signs
    }
}

/// The size of a group's name as it is printed, from the letters in it: a little over what the
/// window shows, so what fits here fits there.
fn printed(game: &Game, group: Group) -> Vec2 {
    let long = |letters: usize, each: f32| f32::from(u16::try_from(letters).expect("few")) * each;
    let name = long(group.name().chars().count(), 7.0) + 74.0;
    let words = aim::holds(game, &game.board, group);
    if words.is_empty() {
        Vec2::new(name, 28.0)
    } else {
        Vec2::new(name.max(long(words.chars().count(), 5.9) + 8.0), 48.0)
    }
}

/// Every board of these games.
fn boards(bot: Bot, games: u32) -> Vec<Game> {
    let mut boards: Vec<Game> = Vec::new();
    for at in 0..games {
        let seed = format!("fit{at}");
        let mut game = Game::new(&seed, &Setup::default());
        game.stop_recording();
        let mut player = Player::new(bot, &seed, None);
        let mut last: Option<Board> = None;
        while game.over.is_none() {
            if last.as_ref() != Some(&game.board) {
                last = Some(game.board.clone());
                boards.push(game.clone());
            }
            let choice = player.choose(&game);
            if game.choose(choice).is_err() {
                game.choose(Move::End).expect("a turn can end");
            }
        }
        boards.push(game);
    }
    boards
}

/// What the player would see go wrong on this board, in pixels covered.
fn faults(view: &View, game: &Game) -> f32 {
    let standing = county::standing(&game.board);
    let balls = view.balls(&standing);
    let signs = view.signs(&standing, &balls);
    let sizes: Vec<Vec2> = Group::ALL.map(|group| printed(game, group)).to_vec();
    let kept: Vec<Rect> = signs
        .iter()
        .copied()
        .chain(ground::kept(view.room))
        .collect();
    let chosen = names(&balls, &sizes, &kept, view.room, &[]);
    let named: Vec<Rect> = (0..balls.len())
        .map(|at| at_side(balls[at], sizes[at], chosen[at]))
        .collect();
    let round: Vec<Rect> = balls
        .iter()
        .map(|ball| Rect::from_center_size(ball.center(), ball.size() * ROUND))
        .collect();
    let mut wrong = 0.0;
    for (at, name) in named.iter().enumerate() {
        let others = named[at + 1..].iter().chain(&round).chain(&kept);
        wrong += others.map(|other| shared(*name, *other)).sum::<f32>();
        wrong += name.width() * name.height() - shared(*name, view.room);
    }
    for (at, ball) in round.iter().enumerate() {
        wrong += signs.iter().map(|sign| shared(*ball, *sign)).sum::<f32>();
        wrong += ball.width() * ball.height() - shared(*ball, view.room);
        for other in &balls[at + 1..] {
            let far = balls[at].center().distance(other.center());
            let whole = f32::midpoint(balls[at].width(), other.width());
            // A deep well brings the balls behind its near wall a little closer.
            assert!(
                far > whole * 0.85,
                "{far} of {whole}: one group hides another"
            );
        }
    }
    wrong
}

#[test]
fn names_people_and_signs_keep_clear_of_each_other_through_whole_games() {
    let mut boards_seen = boards(Bot::Loose, 30);
    boards_seen.extend(boards(Bot::Planner, 8));
    boards_seen.extend(boards(Bot::Random, 12));
    assert!(boards_seen.len() > 1_000, "{} boards", boards_seen.len());
    for page in [
        PAGE,
        Vec2::new(1_600.0, 1_000.0),
        Vec2::new(1_600.0, 1_200.0),
        Vec2::new(2_133.0, 900.0),
    ] {
        let view = View::of(page);
        let faults: Vec<f32> = boards_seen
            .iter()
            .map(|game| faults(&view, game))
            .filter(|covered| *covered > 6.0)
            .collect();
        let worst = faults.iter().copied().fold(0.0, f32::max);
        println!(
            "{page}: {} of {}, worst {worst}",
            faults.len(),
            boards_seen.len()
        );
        assert!(
            faults.len() * 100 <= boards_seen.len(),
            "{page}: something is covered on {} of {} boards",
            faults.len(),
            boards_seen.len()
        );
        // A name is some 150 pixels wide and 28 high, so this is less than a tenth of one.
        assert!(worst < 420.0, "{page}: {worst} pixels are covered on one");
    }
}

#[test]
fn a_name_stays_where_it_is_while_that_place_is_as_good() {
    let room = Rect::new(0.0, 0.0, 800.0, 600.0);
    let balls = [Rect::from_center_size(
        Vec2::new(400.0, 300.0),
        Vec2::splat(80.0),
    )];
    let sizes = [Vec2::new(150.0, 28.0)];
    assert_eq!(names(&balls, &sizes, &[], room, &[]), [0]);
    assert_eq!(names(&balls, &sizes, &[], room, &[3]), [3]);
    let left = Rect::new(200.0, 250.0, 350.0, 350.0);
    assert_ne!(names(&balls, &sizes, &[left], room, &[3]), [3]);
}
