//! The panels round the board: the turn, the situation or the card in hand, the next steps of the
//! other side, the story, and what covers the board when a card is offered or a game ends.

use babylon_card_table::{
    CardId, Ending, FashStep, Group, Hand, Mover, StateStep, Subject, Target, Weighs,
};
use babylon_interface::kit::card_face::print_face;
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::{CardMotion, Gait, KeyKind, Pose};
use babylon_interface::theme::{
    CardStock, ColorToken, PrintedStock, SheetLight, ThemedBackground, TypeStyle,
};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use super::lay::Part;
use super::play::{Ask, Table};
use super::press::{sheet, small, Printer};
use super::{words, FOOT};

/// The room the story leaves for the rest of its column: the words over the steps, the key and
/// the word of a pay cut; and for each step of the other side.
const STORY_ELSEWHERE: f32 = 76.0;
const STORY_STEP: f32 = 124.0;
/// The height of a line of the story, the letters that fit it, and the gap after a told thing.
const STORY_LINE: f32 = 20.0;
const STORY_LETTERS: usize = 33;
const STORY_GAP: f32 = 5.0;

/// What is under the pointer: a card of the hand, or a group on the board.
#[derive(Resource, Debug, Default, PartialEq, Eq)]
pub(super) struct LookedAt {
    pub(super) card: Option<u16>,
    pub(super) group: Option<Group>,
}

/// What the player reads now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Read {
    /// A card, and whether it is held.
    Card(u16, CardId, bool),
    /// A group, and why it stands where it does.
    Group(Group),
    /// The situation.
    Situation,
}

fn print_turn(on: &mut ChildSpawnerCommands, table: &Table, printer: &Printer) {
    let game = &table.game;
    printer.line(
        on,
        TypeStyle::Caption,
        ColorToken::Gold,
        "Made-up numbers · music [M]",
    );
    on.spawn((lay_out::rank(10.0), Pickable::IGNORE))
        .with_children(|row| {
            let turn = format!("Turn {}", game.turn);
            printer.line(row, TypeStyle::CardHeading, ColorToken::Ink, &turn);
            let breaks = if game.turn >= game.numbers.break_from {
                "The crisis can\nbreak any turn now".to_owned()
            } else {
                format!(
                    "The crisis can\nbreak from turn {}",
                    game.numbers.break_from
                )
            };
            printer.line(row, TypeStyle::BodySm, ColorToken::InkMuted, &breaks);
        });
    let file = format!("their file, {} cold", game.cold);
    on.spawn((lay_out::rank(14.0), Pickable::IGNORE))
        .with_children(|row| {
            for (count, name, ink) in [
                (format!("{}", game.hours), "hours", ColorToken::Ink),
                (format!("${}", game.money), "money", ColorToken::Ink),
                (
                    format!("{}", game.exposure),
                    if game.cold > 0 {
                        file.as_str()
                    } else {
                        "their file on you"
                    },
                    ColorToken::CrimsonInk,
                ),
            ] {
                row.spawn((lay_out::file(0.0), Pickable::IGNORE))
                    .with_children(|cell| {
                        printer.line(cell, TypeStyle::ReadoutSm, ink, &count);
                        printer.line(cell, TypeStyle::BodySm, ColorToken::InkMuted, name);
                    });
            }
        });
}

/// The card that is held or looked at, then the group, then the situation.
fn read_now(table: &Table, looked: &LookedAt) -> Read {
    if let Some(held) = table.held {
        return Read::Card(held.number, held.id, true);
    }
    let card = looked
        .card
        .and_then(|number| table.game.hand.iter().find(|card| card.number == number));
    match (card, looked.group) {
        (Some(card), _) => Read::Card(card.number, card.id, false),
        (None, Some(group)) => Read::Group(group),
        (None, None) => Read::Situation,
    }
}

fn print_group(on: &mut ChildSpawnerCommands, table: &Table, group: Group, printer: &Printer) {
    sheet(on, CardStock::Clipping, 6.0, |on| {
        printer.line(on, TypeStyle::BodyStrong, ColorToken::Print, group.name());
        for line in words::why(&table.board, group) {
            printer.line(on, TypeStyle::BodySm, ColorToken::Print, &line);
        }
    });
}

fn subject(subject: Subject) -> String {
    match subject {
        Subject::Group(group) => group.name().to_owned(),
        Subject::Tie(tie) => tie.name(),
    }
}

fn print_situation(commands: &mut Commands, root: Entity, table: &Table, printer: &Printer) {
    let situation = &table.game.situation;
    let sit = situation.sit;
    commands.entity(root).with_children(|on| {
        sheet(on, CardStock::Bill, 5.0, |on| {
            printer.line(on, TypeStyle::BodyStrong, ColorToken::Print, sit.name());
            let mut place = lay_out::high(Node::default(), 92.0);
            place.width = percent(100.0);
            let mut picture = printer.picture(words::sit_print(sit));
            if let Some(rect) = &mut picture.rect {
                rect.min.y += 30.0;
                rect.max.y -= 34.0;
            }
            on.spawn((place, picture, Pickable::IGNORE));
            printer.line(
                on,
                TypeStyle::BodySmStrong,
                ColorToken::PrintRed,
                &subject(situation.subject),
            );
            printer.line(on, TypeStyle::BodySm, ColorToken::Print, sit.theirs());
            if situation.answered {
                printer.line(
                    on,
                    TypeStyle::BodySmStrong,
                    ColorToken::PrintRed,
                    "You answered it.",
                );
            } else {
                printer.line(on, TypeStyle::BodySmStrong, ColorToken::Print, sit.ours());
            }
        });
    });
    if !situation.answered && table.listens() {
        match table.game.can_answer() {
            Ok(()) => printer.ask(
                commands,
                root,
                KeyKind::Plain,
                &format!(
                    "Answer it · {}  [R]",
                    words::price(sit.cost()).to_lowercase()
                ),
                Ask::Answer,
            ),
            Err(why) => {
                commands.entity(root).with_children(|on| {
                    printer.line(on, TypeStyle::BodySm, ColorToken::InkMuted, &why);
                });
            }
        }
    }
}

/// What would come of a card at a target.
struct Comes {
    /// What the boss weighs, if it is a walkout.
    weighs: Option<Weighs>,
    /// What would change, in words.
    changes: Vec<String>,
}

fn comes_of(table: &Table, (number, id): (u16, CardId), aim: Target) -> Comes {
    let weighs = match (id, aim) {
        (CardId::Walkout, Target::Group(group)) => Some(table.game.weighs(group)),
        _ => None,
    };
    let won = weighs.is_none_or(Weighs::gives_in);
    let changes = table
        .game
        .preview(number, aim, won)
        .map_or_else(Vec::new, |after| words::changes(&table.game, &after));
    Comes { weighs, changes }
}

fn print_aimed(
    on: &mut ChildSpawnerCommands,
    table: &Table,
    (id, aim): (CardId, Target),
    comes: &Comes,
    printer: &Printer,
) {
    if id.rolls() {
        let odds = if table.game.sees_odds(id, aim) {
            format!("You'd win {} times in 100.", table.game.odds(id, aim))
        } else {
            "You don't know the odds here. Ask them first.".to_owned()
        };
        printer.line(on, TypeStyle::BodySmStrong, ColorToken::Print, &odds);
    }
    if let Some(weighs) = comes.weighs {
        let [walkout, raise, so] = words::weighed(weighs);
        printer.line(on, TypeStyle::BodySm, ColorToken::Print, &walkout);
        printer.line(on, TypeStyle::BodySm, ColorToken::Print, &raise);
        printer.line(on, TypeStyle::BodySmStrong, ColorToken::Print, &so);
    }
    if !comes.changes.is_empty() {
        let lead = if id.rolls() {
            "If you win:"
        } else {
            "What changes:"
        };
        printer.line(on, TypeStyle::BodySmStrong, ColorToken::PrintRed, lead);
    }
    for change in comes.changes.iter().take(4) {
        printer.line(on, TypeStyle::BodySm, ColorToken::Print, change);
    }
}

fn print_card(
    commands: &mut Commands,
    root: Entity,
    table: &Table,
    (number, id, held): (u16, CardId, bool),
    printer: &Printer,
) {
    let legwork = table.held.is_some_and(|held| held.legwork);
    let aim = table.aim;
    commands.entity(root).with_children(|on| {
        sheet(on, CardStock::Clipping, 6.0, |on| {
            let name = if legwork { "Legwork" } else { id.name() };
            printer.line(on, TypeStyle::BodyStrong, ColorToken::Print, name);
            let says = if legwork {
                "Put the card down unplayed and knock on doors: one more member where you already are."
            } else {
                id.text()
            };
            let aimed = aim
                .filter(|_| held && !legwork)
                .map(|aim| (aim, comes_of(table, (number, id), aim)));
            // Where much would change, that says more than the card does, and it needs the room.
            let much = aimed
                .as_ref()
                .is_some_and(|(_, comes)| comes.weighs.is_some() || comes.changes.len() > 2);
            if !much {
                printer.line(on, TypeStyle::BodySm, ColorToken::Print, says);
            }
            if !legwork && aim.is_none() && !id.more().is_empty() {
                printer.line(on, TypeStyle::BodySm, ColorToken::PrintMuted, id.more());
            }
            if let Some(aim) = aim.filter(|aim| held && *aim != Target::Nowhere) {
                printer.line(on, TypeStyle::BodySmStrong, ColorToken::PrintRed, &words::target(aim));
            }
            if let Some((aim, comes)) = &aimed {
                print_aimed(on, table, (id, *aim), comes, printer);
            }
        });
        if let Some(why) = &table.refused {
            printer.line(on, TypeStyle::BodySm, ColorToken::CrimsonInk, why);
        } else if held && aim.is_none() {
            printer.line(on, TypeStyle::BodySm, ColorToken::Gold, "Point it at a ring on the board.");
        }
    });
    if held && aim.is_some() {
        printer.ask(
            commands,
            root,
            KeyKind::Primary,
            "Play it  [Enter]",
            Ask::Play,
        );
    }
    if held {
        let label = if legwork {
            "Play the card itself  [L]"
        } else {
            "Use it for legwork  [L]"
        };
        printer.ask(commands, root, KeyKind::Plain, label, Ask::Legwork);
    }
}

const fn state_print(step: StateStep) -> &'static str {
    match step {
        StateStep::Watch => "dossier",
        StateStep::Grant(_) => "narrative",
        StateStep::Divide(_) => "letter",
        StateStep::Peel(_) => "informant",
        StateStep::Raid(_) => "qrf",
        StateStep::RoundUp(..) => "patrol",
    }
}

fn step_line(
    on: &mut ChildSpawnerCommands,
    printer: &Printer,
    (stock, who, print): (CardStock, &str, &str),
    (name, says, off): (&str, &str, bool),
) {
    sheet(on, stock, 3.0, |on| {
        let (ink, faint) = match stock {
            CardStock::Form => (ColorToken::FormInk, ColorToken::FormInk),
            _ => (ColorToken::Print, ColorToken::PrintRed),
        };
        on.spawn((lay_out::rank(8.0), Pickable::IGNORE))
            .with_children(|row| {
                row.spawn((
                    lay_out::high(lay_out::wide(Node::default(), 62.0), 42.0),
                    printer.picture(print),
                    Pickable::IGNORE,
                ));
                row.spawn((lay_out::filling(lay_out::file(0.0)), Pickable::IGNORE))
                    .with_children(|cell| {
                        printer.line(cell, TypeStyle::BodySm, faint, who);
                        printer.line(cell, TypeStyle::BodySmStrong, ink, name);
                    });
            });
        printer.line(
            on,
            TypeStyle::BodySm,
            ink,
            if off {
                "Called off: you stopped it."
            } else {
                says
            },
        );
    });
}

fn print_steps(on: &mut ChildSpawnerCommands, table: &Table, printer: &Printer) {
    let game = &table.game;
    printer.line(
        on,
        TypeStyle::BodySmStrong,
        ColorToken::Gold,
        "When you end the turn",
    );
    let state = game.plan.state;
    step_line(
        on,
        printer,
        (CardStock::Form, "The State", state_print(state)),
        (state.name(), &state.text(), game.off.state),
    );
    for step in std::iter::once(game.plan.fash).chain(game.plan.fash_too) {
        let print = match step {
            FashStep::Recruit(_) | FashStep::Preach(_) => "f_recruit",
            FashStep::Poison(_) => "f_poison",
            FashStep::Burn(_) => "f_burn",
            FashStep::Jump(_) => "f_jump",
        };
        step_line(
            on,
            printer,
            (CardStock::Handbill, "The fascists", print),
            (
                step.name(),
                &step.text(&table.board),
                game.is_called_off(step),
            ),
        );
    }
    if !game.falls.is_empty() {
        let who: Vec<&str> = game.falls.iter().copied().map(Group::low).collect();
        printer.line(
            on,
            TypeStyle::BodySmStrong,
            ColorToken::CrimsonInk,
            &format!("Pay will be cut for {}.", who.join(" and ")),
        );
    }
}

const fn mover_name(mover: Mover) -> (&'static str, ColorToken) {
    match mover {
        Mover::Us => ("You", ColorToken::Gold),
        Mover::Order => ("The State", ColorToken::EvDerived),
        Mover::Fash => ("The fascists", ColorToken::CrimsonInk),
        Mover::Turn => ("The county", ColorToken::InkMuted),
    }
}

fn print_story(
    commands: &mut Commands,
    root: Entity,
    (table, height): (&Table, f32),
    printer: &Printer,
) {
    // A lower window has room for fewer lines. The oldest go first.
    let mut left = height - STORY_ELSEWHERE - STORY_STEP * small(table.game.plan.steps());
    let told = table
        .story
        .iter()
        .rev()
        .take_while(|told| {
            let lines = told.words.len().div_ceil(STORY_LETTERS);
            left -= STORY_LINE * small(lines) + STORY_GAP;
            left >= 0.0
        })
        .count();
    let untold = table.story.len() - told;
    commands.entity(root).with_children(|on| {
        let mut lines = lay_out::filling(lay_out::file(5.0));
        lines.overflow = Overflow::clip();
        lines.justify_content = JustifyContent::FlexEnd;
        on.spawn((lines, Pickable::IGNORE)).with_children(|on| {
            for told in table.story.iter().skip(untold) {
                let (_, ink) = mover_name(told.mover);
                printer.line(on, TypeStyle::BodySm, ink, &told.words);
            }
        });
    });
    if table.listens() {
        printer.ask(
            commands,
            root,
            KeyKind::Primary,
            "End the turn  [E]",
            Ask::End,
        );
    }
}

fn print_now(on: &mut ChildSpawnerCommands, table: &Table, printer: &Printer) {
    let Some(event) = table.fresh() else {
        return;
    };
    let says = words::told(event);
    if says.is_empty() {
        return;
    }
    let mut strip = lay_out::file(0.0);
    strip.padding = UiRect::axes(px(16.0), px(8.0));
    on.spawn((
        strip,
        BackgroundColor(printer.theme.color(ColorToken::Plate)),
        ThemedBackground(ColorToken::Plate),
        Pickable::IGNORE,
    ))
    .with_children(|on| {
        let (who, ink) = mover_name(event.mover);
        printer.line(on, TypeStyle::BodySmStrong, ink, who);
        printer.line(on, TypeStyle::BodyStrong, ColorToken::Ink, &says);
    });
}

/// Covers the board with the end of the game or with the offer of a card.
fn print_middle(commands: &mut Commands, root: Entity, table: &Table, printer: &Printer) {
    if table.plays_back() {
        return;
    }
    if let Some(ending) = &table.game.over {
        print_ending(commands, root, ending, printer);
    } else if let Some(offer) = &table.game.reward {
        print_offer(commands, root, offer, printer);
    }
}

fn print_ending(commands: &mut Commands, root: Entity, ending: &Ending, printer: &Printer) {
    let (name, means) = words::ending(ending.end);
    let mut on_sheet = root;
    commands.entity(root).with_children(|on| {
        let mut node = lay_out::wide(
            lay_out::printed(lay_out::file(10.0), CardStock::Bill),
            440.0,
        );
        node.align_self = AlignSelf::Center;
        on_sheet = on
            .spawn((
                node,
                PrintedStock {
                    stock: CardStock::Bill,
                    light: SheetLight::Lit,
                },
            ))
            .with_children(|on| {
                printer.line(on, TypeStyle::CardHeading, ColorToken::Print, name);
                printer.line(on, TypeStyle::Body, ColorToken::Print, means);
                printer.line(
                    on,
                    TypeStyle::BodySm,
                    ColorToken::PrintRed,
                    &match ending.web.len() {
                        0 => format!("Turn {}. No groups were tied together.", ending.turn),
                        1 => format!("Turn {}. One group stood with you.", ending.turn),
                        many => {
                            format!("Turn {}. {many} groups were tied together.", ending.turn)
                        }
                    },
                );
            })
            .id();
    });
    printer.ask(
        commands,
        on_sheet,
        KeyKind::Primary,
        "Another game  [N]",
        Ask::Again(Hand::Drawn),
    );
    printer.ask(
        commands,
        on_sheet,
        KeyKind::Plain,
        "Load the hand myself",
        Ask::Again(Hand::Loaded),
    );
}

fn print_offer(commands: &mut Commands, root: Entity, offer: &[CardId], printer: &Printer) {
    let mut plate = lay_out::file(10.0);
    plate.align_self = AlignSelf::Center;
    plate.align_items = AlignItems::Center;
    plate.padding = UiRect::all(px(18.0));
    let plate = commands
        .spawn((
            plate,
            BackgroundColor(printer.theme.color(ColorToken::Plate)),
            ThemedBackground(ColorToken::Plate),
            ChildOf(root),
        ))
        .id();
    commands.entity(plate).with_children(|on| {
        printer.line(
            on,
            TypeStyle::BodyStrong,
            ColorToken::Ink,
            "You learned something. Add one card to the deck.",
        );
        on.spawn(lay_out::rank(18.0)).with_children(|row| {
            for (at, id) in offer.iter().copied().enumerate() {
                let mut column = lay_out::wide(lay_out::file(8.0), 190.0);
                column.align_items = AlignItems::Center;
                column.align_self = AlignSelf::FlexStart;
                row.spawn(column).with_children(|column| {
                    column
                        .spawn((lay_out::card_place(), Name::new(id.name())))
                        .with_children(|place| {
                            print_face(
                                place,
                                printer.press(),
                                &printer.face(id, id.printed_cost()),
                                CardMotion::dealt(
                                    Pose::FLAT.at(0.0, 120.0),
                                    Pose::FLAT,
                                    Gait::Thrown,
                                    small(at) * 0.08,
                                ),
                            );
                        })
                        .observe(move |_: On<PointerClick>, mut asks: MessageWriter<Ask>| {
                            asks.write(Ask::Take(Some(at)));
                        });
                    printer.line(
                        column,
                        TypeStyle::BodySmStrong,
                        ColorToken::Gold,
                        &format!("[{}]", at + 1),
                    );
                    printer.line(column, TypeStyle::BodySm, ColorToken::InkMuted, id.text());
                });
            }
        });
    });
    printer.ask(
        commands,
        plate,
        KeyKind::Plain,
        "None of them  [Esc]",
        Ask::Take(None),
    );
}

/// What the panels say now, to tell whether they must be printed again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OnPaper {
    laid: u64,
    aim: Option<Target>,
    waits: bool,
    read: Read,
}

/// Prints every part but the hand again, when what it says may have changed.
pub(super) fn print(
    mut commands: Commands,
    (table, looked): (Res<Table>, Res<LookedAt>),
    printer: Printer,
    windows: Query<&Window, With<PrimaryWindow>>,
    parts: Query<(Entity, &Part)>,
    mut on_paper: Local<Option<OnPaper>>,
    mut refused: Local<Option<String>>,
) {
    let read = read_now(&table, &looked);
    let height = windows.single().map_or(0.0, Window::height) - FOOT;
    let now = Some(OnPaper {
        laid: table.laid,
        aim: table.aim,
        waits: table.plays_back(),
        read,
    });
    if *on_paper == now && *refused == table.refused {
        return;
    }
    // Only the reading follows the pointer.
    let only_the_reading =
        on_paper.is_some_and(|was| (was.laid, was.waits) == (table.laid, table.plays_back()));
    *on_paper = now;
    refused.clone_from(&table.refused);
    for (root, part) in &parts {
        if *part == Part::Hand || (only_the_reading && *part != Part::Reading) {
            continue;
        }
        commands.entity(root).despawn_related::<Children>();
        match part {
            Part::Hand => {}
            Part::Turn => {
                commands
                    .entity(root)
                    .with_children(|on| print_turn(on, &table, &printer));
            }
            Part::Reading => match read {
                Read::Card(number, id, held) => {
                    print_card(&mut commands, root, &table, (number, id, held), &printer);
                }
                Read::Group(group) => {
                    commands
                        .entity(root)
                        .with_children(|on| print_group(on, &table, group, &printer));
                }
                Read::Situation => print_situation(&mut commands, root, &table, &printer),
            },
            Part::Steps => {
                commands
                    .entity(root)
                    .with_children(|on| print_steps(on, &table, &printer));
            }
            Part::Story => print_story(&mut commands, root, (&table, height), &printer),
            Part::Now => {
                commands
                    .entity(root)
                    .with_children(|on| print_now(on, &table, &printer));
            }
            Part::Middle => print_middle(&mut commands, root, &table, &printer),
        }
    }
}
