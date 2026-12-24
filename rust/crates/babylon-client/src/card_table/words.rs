//! What the table says in words, and which paper and picture a card is printed with.

use babylon_card_table::{
    Act, Board, CardId, Cost, End, Event, EventKind, Game, Group, Sit, Stand, Target, TieId, Weighs,
};
use babylon_interface::kit::Stroke;
use babylon_interface::theme::{CardStock, Glyph};

/// What fits at the foot of a card.
pub(super) const fn short(card: CardId) -> &'static str {
    match card {
        CardId::Doors => "One more member nearby",
        CardId::Relief => "Stop their pay cut",
        CardId::Paper => "One recruit less with you",
        CardId::Breakfast => "A program, and proof",
        CardId::Clinic => "A program anywhere",
        CardId::Kitchen => "Ends a grudge, with proof",
        CardId::Bail => "Brings the next one home",
        CardId::Study => "Turns them to face you",
        CardId::TeachIn => "Recruits walk out on them",
        CardId::School => "Turns a whole line",
        CardId::Walkout => "$3 and 2 members",
        CardId::Refuse => "Ends living off them",
        CardId::March => "Makes solidarity",
        CardId::General => "All fair trades turn",
        CardId::Assembly => "Three groups, one roof",
        CardId::RunOut => "Clears a hall, with proof",
        CardId::Leak => "The State's step is off",
        CardId::Blockade => "Cuts the best paid",
        CardId::Send => "One more, anywhere",
        CardId::Scatter => "A raid finds nobody",
        CardId::Quiet => "3 of their pages go cold",
        CardId::Ask => "Know where it hurts",
        CardId::Inside => "The fascists do nothing",
        CardId::Hat => "$2, and $1 a group",
        CardId::Raise => "An hour more every turn",
        CardId::Childcare => "Two more hours now",
        CardId::Truce => "Ends a grudge",
        CardId::Deal => "Ends it, and pays both",
        CardId::Favors => "A member for 2 hours, $1",
    }
}

/// What a card is printed on, by the kind of act it is (ADR410).
pub(super) const fn stock(act: Act) -> CardStock {
    match act {
        Act::Campaign => CardStock::Bill,
        Act::Aid | Act::Reproduce | Act::Move => CardStock::Ticket,
        Act::Educate | Act::Negotiate | Act::Investigate => CardStock::Clipping,
        Act::Mobilize | Act::Attack => CardStock::Handbill,
    }
}

pub(super) const fn glyph(act: Act) -> Glyph {
    match act {
        Act::Campaign => Glyph::BallotBox,
        Act::Aid => Glyph::Bowl,
        Act::Educate => Glyph::Book,
        Act::Mobilize => Glyph::Megaphone,
        Act::Attack => Glyph::Barricade,
        Act::Move => Glyph::Door,
        Act::Investigate => Glyph::Lens,
        Act::Reproduce => Glyph::Clock,
        Act::Negotiate => Glyph::Speech,
    }
}

/// The pictures of the table's sheet, eight wide, in the order they were cut.
const PRINTS: [&str; 47] = [
    "ask",
    "assembly",
    "bail",
    "blockade",
    "breakfast",
    "childcare",
    "church",
    "clinic",
    "county",
    "curb",
    "deal",
    "doors",
    "dossier",
    "f_burn",
    "f_jump",
    "f_poison",
    "f_recruit",
    "fat",
    "favors",
    "flood",
    "general",
    "grudge",
    "hat",
    "hate",
    "informant",
    "inside",
    "killing",
    "kitchen",
    "leak",
    "letter",
    "march",
    "narrative",
    "paper",
    "patrol",
    "qrf",
    "quiet",
    "raise",
    "rally",
    "refuse",
    "runoff",
    "scatter",
    "school",
    "send",
    "study",
    "teachin",
    "truce",
    "walkout",
];

/// The place of a picture on the sheet: its column and its row.
pub(super) fn print_at(name: &str) -> (u8, u8) {
    let at = PRINTS
        .iter()
        .position(|print| *print == name)
        .and_then(|at| u8::try_from(at).ok())
        .unwrap_or(0);
    (at % 8, at / 8)
}

pub(super) const fn card_print(card: CardId) -> &'static str {
    match card {
        CardId::Relief => "county",
        _ => card.key(),
    }
}

pub(super) const fn sit_print(sit: Sit) -> &'static str {
    match sit {
        Sit::Hearing => "county",
        Sit::Outbreak => "clinic",
        Sit::Wildcat => "walkout",
        Sit::Squeeze => "curb",
        Sit::Goods => "blockade",
        _ => sit.key(),
    }
}

/// A price, short enough for a corner: "2 HR · $1".
pub(super) fn price(cost: Cost) -> String {
    match (cost.hours, cost.money) {
        (0, 0) => "FREE".to_owned(),
        (0, money) => format!("${money}"),
        (hours, 0) => format!("{hours} HR"),
        (hours, money) => format!("{hours} HR · ${money}"),
    }
}

/// How heavy a price is.
pub(super) const fn weight(cost: Cost) -> Stroke {
    match cost.hours {
        0 => Stroke::Thin,
        1 => Stroke::Solid,
        _ => Stroke::Heavy,
    }
}

pub(super) fn target(target: Target) -> String {
    match target {
        Target::Nowhere => String::new(),
        Target::Group(group) => group.name().to_owned(),
        Target::Tie(tie) => tie.name(),
    }
}

const fn stands(stand: Stand) -> &'static str {
    match stand {
        Stand::Us => "with you",
        Stand::Order => "with the order",
        Stand::Fash => "with the fascists",
        Stand::Torn => "torn",
    }
}

/// What would change if the held card came good: who changes sides, each count that moves, and
/// each tie that turns.
pub(super) fn changes(before: &Game, after: &Game) -> Vec<String> {
    let mut lines = Vec::new();
    for tie in TieId::ALL {
        let (was, is) = (before.board.tie(tie), after.board.tie(tie));
        if was != is {
            lines.push(format!("{}: {} → {}", tie.name(), was.name(), is.name()));
        }
    }
    for group in Group::ALL {
        let (was, is) = (before.board.pull(group), after.board.pull(group));
        if was == is {
            continue;
        }
        let (stood, stand) = (before.board.stand(group), after.board.stand(group));
        let counts: Vec<String> = [
            ("you", was.us(), is.us()),
            ("the order", was.order(), is.order()),
            ("the fascists", was.fash(), is.fash()),
        ]
        .into_iter()
        .filter(|(_, was, is)| was != is)
        .map(|(who, was, is)| format!("{who} {was} → {is}"))
        .collect();
        let moved = if stood == stand {
            String::new()
        } else {
            format!(" They'd be {}.", stands(stand))
        };
        lines.push(format!("{}: {}.{moved}", group.name(), counts.join(", ")));
    }
    let hours = i16::from(after.hours) - i16::from(before.hours);
    if hours > 0 {
        lines.push(format!("{hours} more hours now"));
    }
    if after.money > before.money {
        lines.push(format!("${} more", after.money - before.money));
    }
    lines
}

/// What settles a strike: what the strikers bring, what it is held against, and what comes of it.
pub(super) fn weighed(target: Target, weighs: Weighs) -> [String; 3] {
    let parts: Vec<String> = [
        (weighs.members, "member", "members"),
        (weighs.programs, "program", "programs"),
        (weighs.beside, "beside them", "beside them"),
        (weighs.known, "for knowing the place", ""),
    ]
    .into_iter()
    .filter(|(count, ..)| *count > 0)
    .map(|(count, one, many)| format!("{count} {}", if count == 1 { one } else { many }))
    .collect();
    let crossing = if weighs.crossing > 0 {
        format!(", less {} who'd cross the line", weighs.crossing)
    } else {
        String::new()
    };
    let brings = format!("{}: {}{crossing}.", weighs.brings(), parts.join(", "));
    let (brings, against, won) = if let Target::Tie(tie) = target {
        let (top, below) = tie.ends();
        (
            format!("The {} hold back {brings}", below.low()),
            format!("The {} can go without {}.", top.low(), weighs.needs - 1),
            "It's enough. They give in.",
        )
    } else {
        (
            format!("The walkout costs the boss {brings}"),
            format!("The raise costs {}.", weighs.needs),
            "It's enough. The boss gives in.",
        )
    };
    let so = if weighs.gives_in() {
        won.to_owned()
    } else {
        let short = weighs.needs - weighs.brings();
        format!("It isn't enough yet: {short} short, and you'd lose.")
    };
    [brings, against, so]
}

/// The lines of a group: what each side pulls with, part by part.
pub(super) fn why(board: &Board, group: Group) -> Vec<String> {
    let pull = board.pull(group);
    let state = board.at(group);
    let list = |parts: &[(u8, &str, &str)]| {
        let found: Vec<String> = parts
            .iter()
            .filter(|(count, ..)| *count > 0)
            .map(|(count, one, many)| format!("{count} {}", if *count == 1 { one } else { many }))
            .collect();
        if found.is_empty() {
            "nothing".to_owned()
        } else {
            found.join(", ")
        }
    };
    let mut lines = vec![
        format!(
            "You pull {}: {}",
            pull.us(),
            list(&[
                (pull.members, "member", "members"),
                (pull.programs, "program", "programs"),
                (pull.solidarity, "tie of solidarity", "ties of solidarity"),
                (pull.assembly, "assembly", "assembly"),
                (pull.facing_us, "facing you", "facing you"),
            ])
        ),
        format!(
            "The order pulls {}: {}",
            pull.order(),
            list(&[
                (pull.pay, "pay", "pay"),
                (pull.living_off, "living off others", "living off others")
            ])
        ),
        format!(
            "The fascists pull {}: {}",
            pull.fash(),
            list(&[
                (pull.recruits, "recruit", "recruits"),
                (pull.grudges, "grudge", "grudges"),
                (pull.turned, "tie that faces them", "ties that face them"),
                (pull.facing_fash, "facing them", "facing them"),
            ])
        ),
    ];
    lines.push(
        if state.proof {
            "They've seen you do something for them."
        } else {
            "Nothing has been proven to them yet, so study is only talk."
        }
        .to_owned(),
    );
    lines
}

/// What happened, in words.
pub(super) fn told(event: &Event) -> String {
    match event.kind {
        EventKind::Over => over_words(event).to_owned(),
        _ => event.words.clone(),
    }
}

fn over_words(event: &Event) -> &'static str {
    End::ALL
        .into_iter()
        .find(|end| end.key() == event.words)
        .map_or("", |end| ending(end).0)
}

/// The end of a game: its name, and what it means.
pub(super) const fn ending(end: End) -> (&'static str, &'static str) {
    match end {
        End::Ours => (
            "It breaks your way",
            "The order can't pay anyone any more, and the people you tied together keep each other alive. Nobody here calls it a victory. It's Tuesday, and there are kids to feed.",
        ),
        End::Ground => (
            "You hold ground",
            "The order let go, and three groups held on to each other. It isn't the county, but it's still there in the morning.",
        ),
        End::Patched => (
            "The order patches itself up",
            "Nobody was tied together tightly enough to live without it, so they took it back on worse terms.",
        ),
        End::Theirs => (
            "It breaks their way",
            "People who lost what they had went to whoever promised it back.",
        ),
        End::Broken => (
            "You have nobody left",
            "No member and no program. Somebody else will have to start again.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{card_print, print_at, short, sit_print, PRINTS};
    use babylon_card_table::{CardId, Sit};

    #[test]
    fn every_card_and_situation_has_its_picture() {
        let prints = CardId::ALL
            .iter()
            .map(|card| card_print(*card))
            .chain(Sit::ALL.iter().map(|sit| sit_print(*sit)));
        for print in prints {
            assert!(PRINTS.contains(&print), "{print}");
        }
        assert_eq!(print_at("walkout"), (6, 5));
    }

    #[test]
    fn what_a_card_says_at_its_foot_fits_one_line() {
        for card in CardId::ALL {
            assert!(short(*card).len() <= 25, "{}", short(*card));
        }
    }
}
