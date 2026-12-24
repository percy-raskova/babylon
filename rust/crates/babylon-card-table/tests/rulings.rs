//! Two of the Director's rulings, held through whole games.

use babylon_card_table::bots::{Bot, Player};
use babylon_card_table::{CardId, Game, Hand, Move, Setup, Target};

/// Plays a bot's games choice by choice and hands each choice over with the game before and after.
fn watch(bot: Bot, count: u32, mut check: impl FnMut(&Game, Move, &Game)) {
    for at in 0..count {
        let seed = format!("ruling{at}");
        let setup = Setup {
            hand: if at % 2 == 0 {
                Hand::Drawn
            } else {
                Hand::Loaded
            },
            extra: vec![CardId::Quiet, CardId::Leak, CardId::Walkout],
            ..Setup::default()
        };
        let mut game = Game::new(&seed, &setup);
        let mut player = Player::new(bot, &seed, None);
        while game.over.is_none() {
            let choice = player.choose(&game);
            let before = game.clone();
            game.choose(choice).expect("a bot asks for what is allowed");
            check(&before, choice, &game);
        }
    }
}

/// 17 December 2026: a growing file alone brings in the federal tier, because files never shrink.
#[test]
fn the_file_never_shrinks_and_cold_pages_come_back() {
    let (mut sent_cold, mut came_back) = (0, 0);
    for bot in [Bot::Loose, Bot::Random] {
        watch(bot, 40, |before, _, after| {
            assert!(after.exposure >= before.exposure, "the file shrank");
            assert!(after.cold <= after.exposure);
            sent_cold += u32::from(after.cold > before.cold);
            came_back += u32::from(after.cold < before.cold);
        });
    }
    assert!(sent_cold > 20 && came_back > 20, "{sent_cold}, {came_back}");
}

/// 24 December 2026: a strike costs the employer what the walkout stops, and luck decides none.
#[test]
fn a_walkout_ends_the_way_the_boss_weighs_it() {
    let (mut won, mut lost) = (0, 0);
    watch(Bot::Random, 200, |before, choice, after| {
        let Move::Play(number, Target::Group(group)) = choice else {
            return;
        };
        let card = before.hand.iter().find(|card| card.number == number);
        if card.is_none_or(|card| card.id != CardId::Walkout) {
            return;
        }
        let weighs = before.weighs(group);
        assert_eq!(weighs.gives_in(), weighs.walkout() >= weighs.raise);
        // A raise brings $3, and a lost walkout brings nothing.
        if before.money < before.numbers.max_money {
            let paid = after.money > before.money;
            assert_eq!(weighs.gives_in(), paid, "{weighs:?}");
        }
        if weighs.gives_in() {
            won += 1;
        } else {
            lost += 1;
        }
        let again = before.preview(number, Target::Group(group), weighs.gives_in());
        assert_eq!(again.expect("it is in hand").board, after.board);
    });
    assert!(won > 5 && lost > 5, "{won} won, {lost} lost");
}
