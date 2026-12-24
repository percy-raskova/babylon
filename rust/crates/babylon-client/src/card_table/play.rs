//! What the player asks, and the playing back of what happened.

use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

use babylon_card_table::{
    Aim, Board, CardId, Event, Game, Group, Hand, Move, Mover, Setup, Target, TieId,
};
use bevy::prelude::*;

use super::{county, words, TableSet};
use crate::class_graph::read;
use crate::classes::standing::Standing;
use crate::classes::wells::StandingModel;

/// The seconds one event stands before the next, and while the player hurries it on.
const BEAT: f32 = 0.7;
const HURRIED: f32 = 0.12;
/// The lines of the story that stay in sight.
const STORY: usize = 7;

/// What the player asks of the table.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ask {
    /// Hold the card at this place in the hand, or put it back.
    Hold(usize),
    /// Point what is held at a target, or at nothing.
    Point(Option<Target>),
    /// Point at the next target it can go to.
    PointNext,
    /// Put the held card down as legwork, or as itself.
    Legwork,
    /// Play what is held where it points.
    Play,
    /// Let go.
    LetGo,
    /// Answer the situation.
    Answer,
    /// End the turn.
    End,
    /// Take the offered card at this place, or none.
    Take(Option<usize>),
    /// Show what is waiting faster.
    Hurry,
    /// Open another game.
    Again(Hand),
}

/// The card in the player's hand that is up, and what it is put down as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Held {
    pub(super) number: u16,
    pub(super) id: CardId,
    pub(super) legwork: bool,
}

/// One line of the story.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Told {
    pub(super) mover: Mover,
    pub(super) words: String,
}

/// The table: the game, and how much of it was shown.
#[derive(Resource, Debug)]
pub(super) struct Table {
    pub(super) game: Game,
    /// The board on show, which follows the events one by one.
    pub(super) board: Board,
    waiting: VecDeque<Event>,
    left: f32,
    /// The event on show, for the parts it touched.
    pub(super) now: Option<Event>,
    pub(super) story: VecDeque<Told>,
    pub(super) held: Option<Held>,
    pub(super) aim: Option<Target>,
    /// Why the last thing asked can't be done.
    pub(super) refused: Option<String>,
    /// A count of the changes that lay the cards again.
    pub(super) laid: u64,
    /// The count at which the event on show was laid.
    shown_at: u64,
    games: u32,
}

/// A seed no two sittings share.
pub(super) fn seed_from_the_clock() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or_else(|_| "table".to_owned(), |now| now.as_millis().to_string())
}

impl Table {
    pub(super) fn open(seed: String) -> Self {
        Self::with(&seed, Hand::Drawn, 0)
    }

    fn with(seed: &str, hand: Hand, games: u32) -> Self {
        let mut game = Game::new(
            seed,
            &Setup {
                hand,
                ..Setup::default()
            },
        );
        let waiting: VecDeque<Event> = std::mem::take(&mut game.events).into();
        let board = waiting
            .front()
            .map_or_else(|| game.board.clone(), |event| event.board.clone());
        let mut story = VecDeque::new();
        if let Some(origin) = game.origin {
            story.push_back(Told {
                mover: Mover::Us,
                words: format!("{}. {}", origin.name(), origin.text()),
            });
        }
        Self {
            game,
            board,
            waiting,
            left: BEAT,
            now: None,
            story,
            held: None,
            aim: None,
            refused: None,
            laid: 1,
            shown_at: 0,
            games,
        }
    }

    /// Whether something still plays back. The player's cards wait for it.
    pub(super) fn plays_back(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The event on show, while it is new: the last one too, until the player asks something.
    pub(super) fn fresh(&self) -> Option<&Event> {
        self.now.as_ref().filter(|_| self.shown_at == self.laid)
    }

    /// Whether the player can choose now.
    pub(super) fn listens(&self) -> bool {
        !self.plays_back() && self.game.takes_moves()
    }

    /// Where the held card can go.
    pub(super) fn targets(&self) -> Vec<Target> {
        let Some(held) = self.held.filter(|_| self.listens()) else {
            return Vec::new();
        };
        if held.legwork {
            return Group::ALL
                .into_iter()
                .filter(|group| self.game.can_do_legwork(*group).is_ok())
                .map(Target::Group)
                .collect();
        }
        self.game.targets(held.id)
    }

    fn hold(&mut self, at: usize) {
        let Some(card) = self.game.hand.get(at).copied() else {
            return;
        };
        if self.held.is_some_and(|held| held.number == card.number) {
            self.let_go();
            return;
        }
        self.held = Some(Held {
            number: card.number,
            id: card.id,
            legwork: false,
        });
        self.aim = None;
        self.refused = None;
        self.point_at_the_only_one();
        self.laid += 1;
    }

    /// One place to go needs no pointing. A card that goes nowhere is pointed already.
    fn point_at_the_only_one(&mut self) {
        let targets = self.targets();
        self.aim = match targets.as_slice() {
            [only] => Some(*only),
            _ => None,
        };
        if targets.is_empty() {
            self.refused = self.why_nowhere();
        }
    }

    /// Why the held card can go nowhere: what it lacks, or what every target lacks.
    fn why_nowhere(&self) -> Option<String> {
        let held = self.held?;
        if held.legwork {
            return Some("Nobody is there to do the legwork, or no hours are left.".to_owned());
        }
        let anywhere = match held.id.aim() {
            Aim::Nowhere => return self.game.can_play(held.id, Target::Nowhere).err(),
            Aim::Group => Target::Group(Group::Homeowners),
            Aim::Tie => Target::Tie(TieId::RENT),
        };
        self.game
            .can_pay(held.id.cost(&self.game.board, anywhere))
            .err()
            .or_else(|| Some("Nowhere on the board can take it now.".to_owned()))
    }

    fn let_go(&mut self) {
        if self.held.is_some() {
            self.laid += 1;
        }
        self.held = None;
        self.aim = None;
        self.refused = None;
    }

    fn point_next(&mut self) {
        let targets = self.targets();
        if targets.is_empty() {
            return;
        }
        let next = self
            .aim
            .and_then(|aim| targets.iter().position(|target| *target == aim))
            .map_or(0, |at| (at + 1) % targets.len());
        self.aim = Some(targets[next]);
    }

    /// The choice the held card makes where it points.
    pub(super) fn choice(&self) -> Option<Move> {
        let held = self.held?;
        match (held.legwork, self.aim?) {
            (true, Target::Group(group)) => Some(Move::Legwork(held.number, group)),
            (true, _) => None,
            (false, target) => Some(Move::Play(held.number, target)),
        }
    }

    fn choose(&mut self, choice: Move) {
        match self.game.choose(choice) {
            Ok(_) => {
                self.waiting.extend(self.game.events.drain(..));
                self.left = 0.0;
                self.let_go();
                self.laid += 1;
            }
            Err(why) => self.refused = Some(why),
        }
    }

    fn obey(&mut self, ask: Ask) {
        match ask {
            Ask::Again(hand) => {
                let games = self.games + 1;
                let laid = self.laid;
                *self = Self::with(&format!("{}-{games}", self.game.seed()), hand, games);
                self.laid = laid + 1;
            }
            Ask::Hurry => self.left = self.left.min(HURRIED),
            Ask::Take(at) if !self.plays_back() => {
                let card = at.and_then(|at| self.game.reward.as_ref()?.get(at).copied());
                if self.game.reward.is_some() {
                    self.choose(Move::Take(card));
                }
            }
            _ if !self.listens() => {}
            Ask::Hold(at) => self.hold(at),
            Ask::Point(aim) => {
                let aim = aim.filter(|aim| self.targets().contains(aim));
                if self.aim != aim {
                    self.aim = aim;
                }
            }
            Ask::PointNext => self.point_next(),
            Ask::Legwork => {
                if let Some(held) = &mut self.held {
                    held.legwork = !held.legwork;
                    self.point_at_the_only_one();
                    self.laid += 1;
                }
            }
            Ask::Play => {
                if let Some(choice) = self.choice() {
                    self.choose(choice);
                }
            }
            Ask::LetGo => self.let_go(),
            Ask::Answer => self.choose(Move::Answer),
            Ask::End => self.choose(Move::End),
            Ask::Take(_) => {}
        }
    }

    /// Shows the next thing that happened.
    fn show_next(&mut self) {
        let Some(event) = self.waiting.pop_front() else {
            return;
        };
        self.board = event.board.clone();
        self.story.push_back(Told {
            mover: event.mover,
            words: words::told(&event),
        });
        while self.story.len() > STORY {
            self.story.pop_front();
        }
        self.now = Some(event);
        self.left = BEAT;
        self.laid += 1;
        self.shown_at = self.laid;
    }
}

const DIGITS: [KeyCode; 10] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
    KeyCode::Digit0,
];

/// The keys: a number holds a card, Tab points it, Enter plays it, and each control names its
/// own key.
fn keys(keys: Res<ButtonInput<KeyCode>>, table: Res<Table>, mut asks: MessageWriter<Ask>) {
    let pressed = |key| keys.just_pressed(key);
    if table.plays_back() {
        if keys.get_just_pressed().next().is_some() {
            asks.write(Ask::Hurry);
        }
        return;
    }
    let digit = DIGITS.into_iter().position(pressed);
    if table.game.over.is_some() {
        if pressed(KeyCode::KeyN) || pressed(KeyCode::Enter) {
            asks.write(Ask::Again(table.game.mode));
        }
        return;
    }
    if table.game.reward.is_some() {
        if let Some(at) = digit.filter(|at| *at < 3) {
            asks.write(Ask::Take(Some(at)));
        } else if pressed(KeyCode::Escape) {
            asks.write(Ask::Take(None));
        }
        return;
    }
    if let Some(at) = digit {
        asks.write(Ask::Hold(at));
    }
    for (key, ask) in [
        (KeyCode::Tab, Ask::PointNext),
        (KeyCode::Enter, Ask::Play),
        (KeyCode::Escape, Ask::LetGo),
        (KeyCode::KeyL, Ask::Legwork),
        (KeyCode::KeyR, Ask::Answer),
        (KeyCode::KeyE, Ask::End),
    ] {
        if pressed(key) {
            asks.write(ask);
        }
    }
}

fn obey(mut asks: MessageReader<Ask>, mut table: ResMut<Table>) {
    for ask in asks.read() {
        table.obey(*ask);
    }
}

fn play_back(time: Res<Time>, mut table: ResMut<Table>) {
    if !table.plays_back() {
        return;
    }
    let left = table.left - time.delta_secs();
    table.left = left;
    if left <= 0.0 {
        table.show_next();
    }
}

/// Puts the board on show in front of the plate that draws it.
fn show_the_board(
    table: Res<Table>,
    mut model: ResMut<StandingModel>,
    mut on: Local<Option<(Board, Standing)>>,
) {
    // The board's own reading of the made-up county comes once, after the table's.
    let shows = |(board, standing): &(Board, Standing)| {
        *board == table.board && model.standing() == Some(standing)
    };
    if on.as_ref().is_some_and(shows) {
        return;
    }
    let standing = county::standing(&table.board);
    model.take(
        read::made_up_campaign(),
        table.game.turn.into(),
        standing.clone(),
    );
    *on = Some((table.board.clone(), standing));
}

pub(super) fn install(app: &mut App) {
    app.add_message::<Ask>()
        .add_systems(Update, keys.in_set(TableSet::Ask))
        .add_systems(Update, (obey, play_back).chain().in_set(TableSet::Play));
    // The board's own reading is taken in `ObserverSet::Paint`; the table's comes before it
    // and again whenever the board on show changes.
    app.add_systems(Update, show_the_board.in_set(TableSet::Lay));
}

#[cfg(test)]
mod tests {
    use super::{Ask, Table};
    use babylon_card_table::Target;

    fn shown(table: &mut Table) {
        while table.plays_back() {
            table.show_next();
        }
    }

    #[test]
    fn a_card_is_held_pointed_and_played() {
        let mut table = Table::open("hands".to_owned());
        shown(&mut table);
        let at = (0..table.game.hand.len())
            .find(|at| {
                let id = table.game.hand[*at].id;
                table.game.targets(id).len() > 1
            })
            .expect("a first hand holds a card with two places to go");
        let held = table.game.hand[at];
        table.obey(Ask::Hold(at));
        assert_eq!(table.aim, None, "two places to go: the player points");
        table.obey(Ask::PointNext);
        assert!(matches!(table.aim, Some(Target::Group(_) | Target::Tie(_))));
        table.obey(Ask::Play);
        assert!(table.held.is_none());
        assert!(!table.game.hand.contains(&held));
        assert!(table.plays_back(), "what it did waits to be shown");
    }

    #[test]
    fn nothing_is_asked_of_the_rules_while_something_plays_back() {
        let mut table = Table::open("wait".to_owned());
        shown(&mut table);
        table.obey(Ask::End);
        assert!(table.plays_back());
        let record = table.game.record.len();
        table.obey(Ask::End);
        table.obey(Ask::Hold(0));
        assert_eq!(table.game.record.len(), record);
        assert!(table.held.is_none());
    }

    #[test]
    fn the_board_on_show_ends_where_the_game_stands() {
        let mut table = Table::open("ends".to_owned());
        for _ in 0..3 {
            shown(&mut table);
            table.obey(if table.game.reward.is_some() {
                Ask::Take(Some(0))
            } else {
                Ask::End
            });
        }
        shown(&mut table);
        assert_eq!(table.board, table.game.board);
    }
}
