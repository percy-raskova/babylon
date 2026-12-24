//! The rules play the games the first table played.
//!
//! The rules were worked out in a page, `rules.js`, and `games/games.txt` holds 29 games as that
//! page played them: each choice, and a digest of the whole game after it. The same seeds and the
//! same choices must give the same games here.

use babylon_card_table::{
    Board, Card, CardId, Facing, FashStep, Game, Group, Hand, Move, Setup, Stand, StateStep,
    Subject, Target, TieId, TieKind,
};

const GAMES: &str = include_str!("games/games.txt");

fn digest(text: &str) -> String {
    let mut found: u32 = 2_166_136_261;
    for byte in text.bytes() {
        found = (found ^ u32::from(byte)).wrapping_mul(16_777_619);
    }
    format!("{found:x}")
}

fn joined(parts: impl IntoIterator<Item = String>, with: &str) -> String {
    parts.into_iter().collect::<Vec<_>>().join(with)
}

fn groups(list: &[Group]) -> String {
    joined(list.iter().map(|group| (*group as usize).to_string()), "")
}

fn tie(tie: TieId) -> String {
    format!("t{}", tie.index())
}

fn board(board: &Board) -> String {
    let groups_of = Group::ALL.map(|group| {
        let state = board.at(group);
        let facing = match state.facing {
            Facing::Order => "order",
            Facing::Us => "us",
            Facing::Fash => "fash",
        };
        format!(
            "{}.{}.{}.{}.{}.{}.{}.{facing}.{}",
            state.pay,
            state.members,
            state.programs,
            state.recruits,
            u8::from(state.proof),
            u8::from(state.known),
            u8::from(state.bail),
            state.alone,
        )
    });
    let ties = TieId::ALL.map(|tie| match board.tie(tie) {
        TieKind::LivesOff => 'X',
        TieKind::SetAgainst => 'H',
        TieKind::FairTrade => 'E',
        TieKind::Solidarity => 'S',
    });
    format!(
        "{}|{}|{}",
        groups_of.join(" "),
        ties.iter().collect::<String>(),
        joined(board.assemblies.iter().map(|roof| groups(roof)), "/"),
    )
}

fn cards(list: &[Card]) -> String {
    joined(
        list.iter()
            .map(|card| format!("{}:{}", card.number, card.id.key())),
        ",",
    )
}

fn state_step(step: StateStep) -> String {
    let at = |name: &str, group: Group| format!("{name} {}", group as usize);
    match step {
        StateStep::Watch => "watch".to_owned(),
        StateStep::Grant(group) => at("grant", group),
        StateStep::Divide(on) => format!("divide {}", tie(on)),
        StateStep::Peel(group) => at("peel", group),
        StateStep::Raid(group) => at("raid", group),
        StateStep::RoundUp(first, second) => {
            at("roundup", first)
                + &second.map_or_else(String::new, |group| format!(" {}", group as usize))
        }
    }
}

fn fash_step(step: FashStep) -> String {
    let at = |name: &str, group: Group| format!("{name} {}", group as usize);
    match step {
        FashStep::Recruit(group) => at("recruit", group),
        FashStep::Jump(group) => at("jump", group),
        FashStep::Preach(group) => at("preach", group),
        FashStep::Poison(on) => format!("poison {}", tie(on)),
        FashStep::Burn(group) => at("burn", group),
    }
}

/// The whole game in one line, as the page wrote it.
fn written(game: &Game) -> String {
    let resting = joined(
        game.resting
            .iter()
            .map(|(card, back)| format!("{}:{}:{back}", card.number, card.id.key())),
        ",",
    );
    let situation = &game.situation;
    let falls = if game.takes_moves() {
        groups(&game.falls)
    } else {
        String::new()
    };
    let parts = [
        game.turn.to_string(),
        game.hours.to_string(),
        game.base.to_string(),
        game.money.to_string(),
        game.exposure.to_string(),
        game.cold.to_string(),
        u8::from(game.won).to_string(),
        board(&game.board),
        cards(&game.hand),
        cards(&game.deck),
        cards(&game.gone),
        resting,
        state_step(game.plan.state),
        fash_step(game.plan.fash),
        game.plan.fash_too.map_or_else(|| "-".to_owned(), fash_step),
        format!(
            "{}{}{}",
            u8::from(game.off.state),
            u8::from(game.off.fash),
            groups(&game.off.at)
        ),
        falls,
        situation.sit.key().to_owned(),
        match situation.subject {
            Subject::Group(group) => (group as usize).to_string(),
            Subject::Tie(on) => tie(on),
        },
        match situation.first {
            Stand::Us => "us",
            Stand::Fash => "fash",
            Stand::Order | Stand::Torn => "order",
        }
        .to_owned(),
        format!(
            "{}{}",
            u8::from(situation.answered),
            u8::from(situation.passed)
        ),
        game.reward.as_ref().map_or_else(String::new, |offered| {
            joined(offered.iter().map(|card| card.key().to_owned()), ",")
        }),
        game.over.as_ref().map_or_else(String::new, |over| {
            format!("{}{}", over.end.key(), groups(&over.web))
        }),
    ];
    parts.join("|")
}

fn group(word: &str) -> Group {
    let at: usize = word[1..].parse().expect("a group is g and its place");
    Group::ALL[at]
}

fn choice(line: &str) -> Move {
    let words: Vec<&str> = line.split(' ').collect();
    let number = || words[1].parse().expect("a card is named by its number");
    match words[0] {
        "play" => Move::Play(
            number(),
            match &words[2][..1] {
                "-" => Target::Nowhere,
                "g" => Target::Group(group(words[2])),
                _ => {
                    let at: usize = words[2][1..].parse().expect("a tie is t and its place");
                    Target::Tie(TieId::ALL[at])
                }
            },
        ),
        "leg" => Move::Legwork(number(), group(words[2])),
        "answer" => Move::Answer,
        "end" => Move::End,
        _ => Move::Take(CardId::from_key(words[1])),
    }
}

#[test]
fn the_same_seeds_and_choices_give_the_same_games() {
    let mut game: Option<Game> = None;
    let mut played = 0;
    let mut cards = std::collections::BTreeSet::new();
    for (at, line) in GAMES.lines().enumerate() {
        let (choice_made, expected) = line.split_once(" = ").expect("a line has a digest");
        if let Some(opening) = choice_made.strip_prefix("game ") {
            assert!(
                game.as_ref().is_none_or(|game| game.over.is_some()),
                "the game before line {at} ended"
            );
            let (seed, hand) = opening.split_once(' ').expect("a seed and a hand");
            game = Some(Game::new(
                seed,
                &Setup {
                    hand: if hand == "loaded" {
                        Hand::Loaded
                    } else {
                        Hand::Drawn
                    },
                    ..Setup::default()
                },
            ));
            played += 1;
        } else {
            let game = game
                .as_mut()
                .expect("a game opened before its first choice");
            game.choose(choice(choice_made))
                .unwrap_or_else(|why| panic!("line {}: {choice_made}: {why}", at + 1));
            cards.extend(
                game.record
                    .last()
                    .filter(|(_, choice, _)| matches!(choice, Move::Play(..)))
                    .map(|(_, _, card)| *card),
            );
        }
        let found = written(game.as_ref().expect("a game is open"));
        assert_eq!(
            digest(&found),
            expected,
            "line {}: after {choice_made} the game is {found}",
            at + 1
        );
    }
    assert_eq!(played, 29);
    let missing: Vec<_> = CardId::ALL
        .iter()
        .map(|card| card.key())
        .filter(|card| !cards.contains(card))
        .collect();
    assert!(missing.is_empty(), "no game plays {missing:?}");
}
