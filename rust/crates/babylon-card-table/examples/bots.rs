//! Plays the table many times and prints what the bots found.
//!
//! `cargo run --release -p babylon-card-table --example bots -- ends 200`
//! prints how each bot's games end; `early` prints how many are over in the first turns; `opens` prints which cards lead the first turns; `cards`
//! prints what each card is worth to a planner, or only the cards named after the count; `starts` compares the five starts. The word
//! `before` after the count runs the rules as they were before the starts and the halls.

use babylon_card_table::bots::{Bot, Player};
use babylon_card_table::{Act, CardId, End, Game, Hand, Move, Numbers, Origin, Setup};
use std::collections::BTreeMap;

/// The rules before a game had a start of its own, and before the fascists held a hall.
fn before() -> Numbers {
    Numbers {
        hall: 0,
        run_out: 2,
        run_odds: 55,
        run_proof: false,
        last_goes_home: false,
        origins: false,
        ..Numbers::default()
    }
}

fn play(bot: Bot, seed: &str, setup: &Setup, without: Option<CardId>) -> Game {
    let mut game = Game::new(seed, setup);
    game.stop_recording();
    Player::new(bot, seed, without).finish(&mut game);
    game
}

fn games(bot: Bot, count: u32, setup: &Setup, without: Option<CardId>) -> Vec<Game> {
    (0..count)
        .map(|at| play(bot, &format!("bot{at}"), setup, without))
        .collect()
}

fn share(part: usize, whole: usize) -> f64 {
    let small = |count: usize| f64::from(u32::try_from(count).unwrap_or(u32::MAX));
    100.0 * small(part) / small(whole.max(1))
}

fn ending(games: &[Game], end: End) -> f64 {
    let found = games
        .iter()
        .filter(|game| game.over.as_ref().is_some_and(|over| over.end == end))
        .count();
    share(found, games.len())
}

fn most(counts: &BTreeMap<&'static str, usize>) -> Vec<(&'static str, usize)> {
    let mut list: Vec<_> = counts.iter().map(|(name, count)| (*name, *count)).collect();
    list.sort_by_key(|(name, count)| (std::cmp::Reverse(*count), *name));
    list
}

/// What the record calls a choice, with every answer under one name.
fn called(choice: Move, key: &'static str) -> &'static str {
    if choice == Move::Answer {
        "answer"
    } else {
        key
    }
}

fn is_a_card(choice: Move) -> bool {
    !matches!(choice, Move::End | Move::Take(_))
}

fn ends(count: u32, numbers: Numbers) {
    for hand in [Hand::Drawn, Hand::Loaded] {
        for bot in Bot::ALL {
            let setup = Setup {
                hand,
                numbers,
                ..Setup::default()
            };
            let games = games(bot, count, &setup, None);
            let row: Vec<String> = End::ALL
                .iter()
                .map(|end| format!("{} {:.0}%", end.key(), ending(&games, *end)))
                .collect();
            println!("{hand:?} {bot:?}: {}", row.join(", "));
        }
    }
}

fn opens(count: u32, numbers: Numbers) {
    for hand in [Hand::Drawn, Hand::Loaded] {
        let setup = Setup {
            hand,
            numbers,
            ..Setup::default()
        };
        let games = games(Bot::Planner, count, &setup, None);
        for turn in 1..=2 {
            let mut first: BTreeMap<&'static str, usize> = BTreeMap::new();
            for game in &games {
                let led = game
                    .record
                    .iter()
                    .find(|(at, choice, _)| *at == turn && is_a_card(*choice))
                    .map_or("nothing", |(_, choice, key)| called(*choice, key));
                *first.entry(led).or_default() += 1;
            }
            let list = most(&first);
            let top: usize = list.iter().take(3).map(|(_, count)| count).sum();
            let words: Vec<String> = list
                .iter()
                .take(6)
                .map(|(name, found)| format!("{name} {:.0}%", share(*found, games.len())))
                .collect();
            println!(
                "{hand:?} turn {turn}: the three most common lead {:.0}% of games, {} kinds lead: {}",
                share(top, games.len()),
                list.len(),
                words.join(", ")
            );
        }
        let played = games.iter().flat_map(|game| &game.record);
        let (mut cards, mut attacks) = (0, 0);
        for (_, choice, key) in played {
            if is_a_card(*choice) {
                cards += 1;
                let act = CardId::from_key(key).map(CardId::act);
                attacks += usize::from(act == Some(Act::Attack));
            }
        }
        println!(
            "{hand:?}: attacks are {:.1}% of what's played",
            share(attacks, cards)
        );
    }
}

fn starts(count: u32, numbers: Numbers) {
    for hand in [Hand::Drawn, Hand::Loaded] {
        for origin in Origin::ALL {
            let setup = Setup {
                hand,
                numbers,
                origin: Some(origin),
                ..Setup::default()
            };
            let games = games(Bot::Planner, count, &setup, None);
            println!(
                "{hand:?} {}: ours {:.0}%, theirs {:.0}%, broken {:.0}%",
                origin.key(),
                ending(&games, End::Ours),
                ending(&games, End::Theirs),
                ending(&games, End::Broken)
            );
        }
    }
}

fn cards(count: u32, numbers: Numbers, only: &[CardId]) {
    for hand in [Hand::Drawn, Hand::Loaded] {
        let base = Setup {
            hand,
            numbers,
            ..Setup::default()
        };
        let plain = ending(&games(Bot::Planner, count, &base, None), End::Ours);
        println!("{hand:?}: a planner's games end ours {plain:.0}%");
        for card in only {
            let with = Setup {
                extra: vec![*card],
                ..base.clone()
            };
            let given = games(Bot::Planner, count, &with, None);
            let refused = games(Bot::Planner, count, &with, Some(*card));
            let played = given
                .iter()
                .flat_map(|game| &game.record)
                .filter(|(_, _, key)| *key == card.key())
                .count();
            println!(
                "{hand:?} {}: played {:.1} times a game; ours {:+.0} with one more in the deck, {:+.0} when it's never played",
                card.key(),
                share(played, given.len()) / 100.0,
                ending(&given, End::Ours) - plain,
                ending(&refused, End::Ours) - plain
            );
        }
    }
}

/// Prints how many games are over before a player has seen one: by turn 1, 2 and 3.
fn early(count: u32, numbers: Numbers) {
    for hand in [Hand::Drawn, Hand::Loaded] {
        for bot in Bot::ALL {
            let setup = Setup {
                hand,
                numbers,
                ..Setup::default()
            };
            let games = games(bot, count, &setup, None);
            let by = |turn: u8| {
                let over = |game: &&Game| game.over.as_ref().is_some_and(|over| over.turn <= turn);
                share(games.iter().filter(over).count(), games.len())
            };
            println!(
                "{hand:?} {bot:?}: over by turn 1 {:.0}%, 2 {:.0}%, 3 {:.0}%, 5 {:.0}%",
                by(1),
                by(2),
                by(3),
                by(5)
            );
        }
    }
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let count = words
        .get(1)
        .and_then(|word| word.parse().ok())
        .unwrap_or(100);
    let mut numbers = if words.iter().any(|word| word == "before") {
        before()
    } else {
        Numbers::default()
    };
    // `name=value` tries another number.
    for (name, value) in words.iter().filter_map(|word| word.split_once('=')) {
        let Ok(value) = value.parse::<u8>() else {
            continue;
        };
        match name {
            "hall" => numbers.hall = value,
            "run_out" => numbers.run_out = value,
            "run_odds" => numbers.run_odds = value,
            "run_proof" => numbers.run_proof = value != 0,
            "last_goes_home" => numbers.last_goes_home = value != 0,
            "origins" => numbers.origins = value != 0,
            "fallen_recruit" => numbers.fallen_recruit = value,
            "hours" => numbers.hours = value,
            "hand" => numbers.hand = usize::from(value),
            "rest" => numbers.rest = value,
            "thaw" => numbers.thaw = value,
            "raise_costs" => numbers.raise_costs = value,
            "raid_cools" => numbers.raid_cools = value,
            _ => eprintln!("no such number: {name}"),
        }
    }
    match words.first().map(String::as_str) {
        Some("opens") => opens(count, numbers),
        Some("early") => early(count, numbers),
        Some("starts") => starts(count, numbers),
        Some("cards") => {
            let named: Vec<CardId> = words
                .iter()
                .skip(2)
                .filter_map(|word| CardId::from_key(word))
                .collect();
            let only = if named.is_empty() {
                CardId::ALL
            } else {
                &named
            };
            cards(count, numbers, only);
        }
        _ => ends(count, numbers),
    }
}
