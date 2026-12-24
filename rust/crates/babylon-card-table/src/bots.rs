//! Bots that play the table many times, to find a dull card or one that can't be beaten.
//!
//! They measure whether choices matter. Whether it is fun, only a person can say.

use crate::board::{Facing, Group, TieId, TieKind};
use crate::cards::{Act, CardId};
use crate::dice::{Dice, Stream};
use crate::game::{Game, Move};
use crate::other_side::StateStep;

/// How a bot plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Bot {
    /// Any choice that is allowed.
    Random,
    /// The best next card, one at a time.
    Greedy,
    /// The best next card, with a loose hand.
    Loose,
    /// Greedy, and leans on aid and on keeping ourselves going.
    Feeder,
    /// Greedy, and leans on strikes and marches.
    Striker,
    /// Greedy, and leans on study.
    Teacher,
    /// Greedy, and leans on talks and campaigns.
    Talker,
    /// Greedy, and leans on attacks and moves.
    Fighter,
    /// Looks several cards ahead inside a turn.
    Planner,
}

impl Bot {
    /// Every bot.
    pub const ALL: [Self; 9] = [
        Self::Random,
        Self::Greedy,
        Self::Loose,
        Self::Feeder,
        Self::Striker,
        Self::Teacher,
        Self::Talker,
        Self::Fighter,
        Self::Planner,
    ];

    const fn leans_on(self) -> &'static [Act] {
        match self {
            Self::Feeder => &[Act::Aid, Act::Reproduce],
            Self::Striker => &[Act::Mobilize],
            Self::Teacher => &[Act::Educate, Act::Investigate],
            Self::Talker => &[Act::Negotiate, Act::Campaign],
            Self::Fighter => &[Act::Attack, Act::Move],
            Self::Random | Self::Greedy | Self::Loose | Self::Planner => &[],
        }
    }
}

/// Every choice open now, but for ending the turn.
#[must_use]
pub fn choices(game: &Game) -> Vec<Move> {
    let mut found = Vec::new();
    let mut seen: Vec<CardId> = Vec::new();
    for card in &game.hand {
        if !seen.contains(&card.id) {
            seen.push(card.id);
            let targets = game.targets(card.id);
            found.extend(
                targets
                    .into_iter()
                    .map(|target| Move::Play(card.number, target)),
            );
        }
    }
    // Legwork costs any card, so a bot puts down its cheapest.
    if let Some(card) = game
        .hand
        .iter()
        .min_by_key(|card| card.id.printed_cost().hours)
    {
        found.extend(
            Group::ALL
                .into_iter()
                .filter(|group| game.can_do_legwork(*group).is_ok())
                .map(|group| Move::Legwork(card.number, group)),
        );
    }
    if game.can_answer().is_ok() {
        found.push(Move::Answer);
    }
    found
}

/// A plain reading of how the crisis would find us, as a bot weighs a board.
#[must_use]
pub fn value(game: &Game) -> f64 {
    let board = &game.board;
    let mut value = 0.0;
    for group in Group::ALL {
        let state = board.at(group);
        let pull = board.pull(group);
        let easing = if game.turn < 4 { 1.0 } else { 1.6 };
        let order = (f64::from(pull.order()) - easing).max(0.0);
        let fash = f64::from(pull.fash());
        value += 2.2 * (f64::from(pull.us()) - order.max(fash)).min(2.0) - 0.8 * fash;
        value += 0.5 * f64::from(state.programs.min(1));
        value += match state.facing {
            Facing::Us => 1.6,
            Facing::Fash => -2.0,
            Facing::Order => 0.0,
        };
        for (held, worth) in [
            (state.proof, 0.8),
            (state.known, 0.35),
            (state.members > 0, 1.2),
            (state.bail && state.members > 0, 0.3),
            (game.hall(group), -1.0),
        ] {
            if held {
                value += worth;
            }
        }
        if game.falls.contains(&group) {
            let met = state.members > 0 || pull.solidarity > 0 || pull.assembly > 0;
            value += if met { 1.5 } else { -1.5 };
        }
    }
    for tie in TieId::ALL {
        value += match board.tie(tie) {
            TieKind::Solidarity => 3.2,
            TieKind::FairTrade => 0.9,
            TieKind::LivesOff => -0.6,
            TieKind::SetAgainst => -1.2,
        };
    }
    value += 2.5 * small(board.assemblies.len()) + 1.6 * small(board.web().len());
    value += 0.45 * f64::from(game.money.min(5)) + 0.02 * f64::from(game.hours);
    value += 0.5 * (f64::from(game.base) - 4.0) * (9.0 - f64::from(game.turn));
    // A cold page comes back, so it is worth a little less than one the State never had.
    value -= 0.1 * f64::from(game.exposure) + 0.25 * f64::from(game.warm());
    value -= if game.warm() > 5 { 1.0 } else { 0.0 };
    if game.off.state && game.plan.state != StateStep::Watch {
        value += 1.5;
    }
    // Stopping the goods picks the moment: good with a line that holds, and bad without one.
    if game.goods_stopped && game.turn >= game.numbers.break_from {
        value += if board.web().len() >= game.numbers.web_to_win {
            8.0
        } else {
            -6.0
        };
    }
    let steps = std::iter::once(game.plan.fash).chain(game.plan.fash_too);
    value + small(steps.filter(|step| game.is_called_off(*step)).count())
}

fn small(count: usize) -> f64 {
    f64::from(u8::try_from(count).unwrap_or(u8::MAX))
}

fn hours_of(game: &Game, choice: Move) -> u8 {
    match choice {
        Move::Play(number, target) => {
            card_of(game, number).map_or(0, |card| card.cost(&game.board, target).hours)
        }
        Move::Legwork(..) => 1,
        Move::Answer => game.situation.sit.cost().hours,
        Move::End | Move::Take(_) => 0,
    }
}

fn card_of(game: &Game, number: u16) -> Option<CardId> {
    game.hand
        .iter()
        .find(|card| card.number == number)
        .map(|card| card.id)
}

/// What a choice can lead to: each game with the odds of it.
fn outcomes(game: &Game, choice: Move) -> Vec<(f64, Game)> {
    if let Move::Play(number, target) = choice {
        let odds = card_of(game, number).map_or(100, |card| game.odds(card, target));
        if odds < 100 {
            let share = f64::from(odds) / 100.0;
            return [(share, true), (1.0 - share, false)]
                .into_iter()
                .filter(|(share, _)| *share > 0.0)
                .filter_map(|(share, won)| Some((share, game.preview(number, target, won)?)))
                .collect();
        }
    }
    let mut next = game.clone_to_try();
    match next.choose(choice) {
        Ok(_) => vec![(1.0, next)],
        Err(_) => Vec::new(),
    }
}

/// One line of play inside a turn, as a planner weighs it.
#[derive(Clone)]
struct Line {
    game: Game,
    /// The odds that every fight so far was won, and the worth of the lines where one wasn't.
    odds: f64,
    sunk: f64,
    first: Option<Move>,
    /// Its worth, and what its hours left could still bring.
    hope: f64,
}

const BEAM: usize = 5;
const DEEP: usize = 6;

/// The next choice of a planner: the first of the best line it finds, or the end of the turn.
#[must_use]
pub fn plan(game: &Game) -> Move {
    plan_without(game, None)
}

fn plan_without(game: &Game, without: Option<CardId>) -> Move {
    let now = value(game);
    let mut best = (now + 0.01, Move::End);
    let mut beam = vec![Line {
        game: game.clone_to_try(),
        odds: 1.0,
        sunk: 0.0,
        first: None,
        hope: now,
    }];
    for _ in 0..DEEP {
        let mut next: Vec<Line> = Vec::new();
        for line in &beam {
            for choice in choices(&line.game) {
                if refuses(&line.game, choice, without) {
                    continue;
                }
                let mut found = outcomes(&line.game, choice).into_iter();
                let Some((share, good)) = found.next() else {
                    continue;
                };
                let lost: f64 = found.map(|(share, bad)| share * value(&bad)).sum();
                let odds = line.odds * share;
                let sunk = line.sunk + line.odds * lost;
                let worth = odds * value(&good) + sunk;
                let first = line.first.unwrap_or(choice);
                if next.iter().any(|seen| {
                    seen.game.board == good.board
                        && seen.game.hours == good.hours
                        && seen.game.money == good.money
                        && seen.game.exposure == good.exposure
                        && seen.game.cold == good.cold
                        && seen.game.off == good.off
                }) {
                    continue;
                }
                if worth > best.0 {
                    best = (worth, first);
                }
                next.push(Line {
                    hope: worth + 0.9 * odds * f64::from(good.hours),
                    game: good,
                    odds,
                    sunk,
                    first: Some(first),
                });
            }
        }
        next.sort_by(|a, b| b.hope.total_cmp(&a.hope));
        next.truncate(BEAM);
        if next.is_empty() {
            break;
        }
        beam = next;
    }
    best.1
}

fn refuses(game: &Game, choice: Move, without: Option<CardId>) -> bool {
    matches!(choice, Move::Play(number, _) if without.is_some() && card_of(game, number) == without)
}

/// Plays one bot through whole games.
#[derive(Debug)]
pub struct Player {
    bot: Bot,
    dice: Dice,
    /// A card it never plays or takes, to see what the card is worth.
    without: Option<CardId>,
}

impl Player {
    /// A bot for the game of `seed`.
    #[must_use]
    pub fn new(bot: Bot, seed: &str, without: Option<CardId>) -> Self {
        Self {
            bot,
            dice: Dice::new(seed),
            without,
        }
    }

    /// The next choice.
    pub fn choose(&mut self, game: &Game) -> Move {
        if let Some(offered) = &game.reward {
            return Move::Take(self.take(offered));
        }
        match self.bot {
            Bot::Random => {
                let open = choices(game);
                if self.dice.roll(Stream::Bot) < 0.06 {
                    return Move::End;
                }
                self.dice.any(Stream::Bot, &open).unwrap_or(Move::End)
            }
            Bot::Planner => plan_without(game, self.without),
            _ => self.next_best(game),
        }
    }

    fn take(&mut self, offered: &[CardId]) -> Option<CardId> {
        let open: Vec<CardId> = offered
            .iter()
            .copied()
            .filter(|card| Some(*card) != self.without)
            .collect();
        let leans = self.bot.leans_on();
        open.iter()
            .copied()
            .find(|card| leans.contains(&card.act()))
            .or_else(|| self.dice.any(Stream::Bot, &open))
    }

    fn next_best(&mut self, game: &Game) -> Move {
        let now = value(game);
        let mut best = (0.25, Move::End);
        for choice in choices(game) {
            if refuses(game, choice, self.without) {
                continue;
            }
            let worth: f64 = outcomes(game, choice)
                .iter()
                .map(|(share, next)| share * value(next))
                .sum();
            let mut worth = worth - now;
            if let Move::Play(number, _) = choice {
                let act = card_of(game, number).map(CardId::act);
                if act.is_some_and(|act| self.bot.leans_on().contains(&act)) {
                    worth += 2.2;
                }
            }
            let hours = f64::from(hours_of(game, choice));
            if hours > 1.0 {
                worth /= hours.sqrt();
            }
            if self.bot == Bot::Loose {
                worth += self.dice.roll(Stream::Bot) * 3.0;
            }
            if worth > best.0 {
                best = (worth, choice);
            }
        }
        best.1
    }

    /// Plays a game to its end.
    pub fn finish(&mut self, game: &mut Game) {
        while game.over.is_none() {
            let choice = self.choose(game);
            if game.choose(choice).is_err() {
                // No bot asks for what isn't allowed, but a game must end.
                let otherwise = if game.reward.is_some() {
                    Move::Take(None)
                } else {
                    Move::End
                };
                if game.choose(otherwise).is_err() {
                    return;
                }
            }
        }
    }
}
