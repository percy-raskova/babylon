//! Two of the Director's rulings, held through whole games.

use babylon_card_table::bots::{Bot, Player};
use babylon_card_table::{CardId, Game, Hand, Move, Setup};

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

/// 24 December 2026: a strike costs the employer what the walkout stops, and luck decides none. A rent
/// strike has no roll either: it is won once the landlord can go without no longer (ADR430).
#[test]
fn a_strike_ends_the_way_it_is_weighed() {
    let mut fought = std::collections::BTreeMap::new();
    watch(Bot::Random, 200, |before, choice, after| {
        let Move::Play(number, target) = choice else {
            return;
        };
        let held = before.hand.iter().find(|card| card.number == number);
        let card = held.expect("a played card is in hand").id;
        let Some(weighs) = before.weighs(card, target) else {
            assert!(!matches!(card, CardId::Walkout | CardId::Refuse));
            return;
        };
        let wins = weighs.brings() >= weighs.needs;
        // A strike that is won brings money, and a lost one brings nothing.
        if before.money < before.numbers.max_money {
            assert_eq!(wins, after.money > before.money, "{weighs:?}");
        }
        let again = before.preview(number, target, wins);
        assert_eq!(again.expect("it is in hand").board, after.board);
        *fought.entry((card, wins)).or_insert(0) += 1;
    });
    for card in [CardId::Walkout, CardId::Refuse] {
        for wins in [true, false] {
            let count = fought.get(&(card, wins)).copied().unwrap_or(0);
            assert!(count > 5, "{card:?}, won {wins}: {count}");
        }
    }
}
