//! Who holds the selected county (ADR521): three counts in the county panel of the World map, each
//! of the order's side against ours, and the side that leads it. They are shown and change nothing.
//!
//! The game counts one county, the organization's. Of every other it says so, and of every figure
//! it doesn't have it says so by name (UI-07).

use babylon_persistence::runtime_session::{Hold, HoldingCount, HoldingPage, HoldingSide};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::ObserverFontRole;
use crate::human_numbers;
use crate::navigation::{Navigation, Workspace};
use crate::observer::ObserverSession;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverCommand;
use crate::organizer::{self, OrganizerClient};
use crate::selection::Selection;

/// The days of a period, which a person eats a day's food in each of.
const DAYS: i128 = 28;

/// A box of the section, which shows or takes its size by the counts.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HoldingBox {
    /// The whole section.
    Section,
    /// The three counts, which only a county the game counts shows.
    Counts,
    /// The bar of a count, whose ground is our part.
    Bar(usize),
    /// The order's part of a count's bar.
    Order(usize),
}

/// A text of the section.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HoldingText {
    /// Who holds the county.
    Verdict,
    /// One count's two figures.
    Count(usize),
    /// What the counts leave out, and that nothing follows from them yet.
    Missing,
}

/// The questions the three counts answer.
const QUESTIONS: [&str; 3] = ["Who can walk in", "Who feeds people", "Who gets paid"];

pub(super) fn spawn(panel: &mut ChildSpawnerCommands) {
    let mut section = super::context_column();
    section.row_gap = px(8);
    panel
        .spawn((section, HoldingBox::Section))
        .with_children(|section| {
            section.spawn((
                super::role_label("", 20.0, theme::PAPER, ObserverFontRole::Display),
                HoldingText::Verdict,
            ));
            let mut counts = super::context_column();
            counts.row_gap = px(12);
            section
                .spawn((counts, HoldingBox::Counts))
                .with_children(|counts| {
                    for (at, question) in QUESTIONS.into_iter().enumerate() {
                        let mut count = super::context_column();
                        count.row_gap = px(4);
                        counts
                            .spawn(count)
                            .with_children(|count| spawn_count(count, at, question));
                    }
                });
            section.spawn((
                super::block_label("", 13.0, theme::GRAY),
                HoldingText::Missing,
            ));
            super::button(
                section,
                "What ties it to other places",
                ObserverCommand::CountyWeb,
            );
        });
}

/// One count: its question, its bar and its figures.
fn spawn_count(counts: &mut ChildSpawnerCommands, at: usize, question: &str) {
    counts.spawn(super::block_label(question, 15.0, theme::YELLOW));
    let mut bar = super::context_column();
    bar.height = px(6);
    counts
        .spawn((bar, BackgroundColor(theme::RED), HoldingBox::Bar(at)))
        .with_children(|bar| {
            let mut order = super::context_column();
            order.height = percent(100);
            bar.spawn((order, BackgroundColor(theme::BLUE), HoldingBox::Order(at)));
        });
    counts.spawn((
        super::block_label("", 17.0, theme::PAPER),
        HoldingText::Count(at),
    ));
}

/// What the section says of a county.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Words {
    verdict: String,
    /// The figures of each count and the order's part of them, in a thousand; no part before a period has closed.
    counts: Option<[(String, Option<i128>); 3]>,
    missing: String,
}

/// The order's part of a count, in a thousand.
fn order_part(count: HoldingCount) -> Option<i128> {
    let all = count.order.checked_add(count.movement)?;
    count.order.checked_mul(1000)?.checked_div(all)
}

fn whole(value: i128) -> String {
    human_numbers::grouped(value.unsigned_abs())
}

const NOT_YET: &str = "We learn this when a period closes.";

/// Who kept people alive: the food, and the care beside it where our members have a program.
fn fed(food: HoldingCount, care: Option<HoldingCount>) -> String {
    let fed = format!(
        "Shops and programs fed {} people. We fed {}.",
        whole(food.order / DAYS),
        whole(food.movement / DAYS)
    );
    care.map_or_else(
        || fed.clone(),
        |care| {
            format!(
                "{fed} Paid providers looked after {} people. We looked after {}. Only the food is in the bar.",
                whole(care.order / DAYS),
                whole(care.movement / DAYS)
            )
        },
    )
}

fn counted(page: &HoldingPage) -> Words {
    let hours = (
        page.all_hours.map_or_else(
            || {
                format!(
                    "The county pays for {} hours of police. Our members gave {} hours: talks at work, tasks from our \
                     meetings and anti-imperialist strikes.",
                    whole(page.hours.order),
                    whole(page.hours.movement)
                )
            },
            |all| {
                format!(
                    "The county pays for {} hours of police. Our members gave {} hours: talks at work, tasks from our \
                     meetings and anti-imperialist strikes. {} of those count here, from members who are with the \
                     movement. A raise we won doesn't bring anyone over by itself.",
                    whole(page.hours.order),
                    human_numbers::grouped(all.into()),
                    whole(page.hours.movement)
                )
            },
        ),
        order_part(page.hours),
    );
    let food = page.food.map_or_else(
        || (NOT_YET.to_owned(), None),
        |food| (fed(food, page.care), order_part(food)),
    );
    let money = page.money.map_or_else(
        || (NOT_YET.to_owned(), None),
        |money| {
            (
                format!(
                    "People here paid {} in taxes and rent. {} went to us or stayed with rent strikers.",
                    human_numbers::currency_at_a_glance(money.order),
                    human_numbers::currency_at_a_glance(money.movement)
                ),
                order_part(money),
            )
        },
    );
    Words {
        verdict: match page.hold() {
            None if page.hours.leader() == HoldingSide::Movement => {
                "Police can't match us here".into()
            }
            None | Some(Hold::Held(HoldingSide::Order)) => "The order holds this county".into(),
            Some(Hold::Held(HoldingSide::Movement)) => "We hold this county".into(),
            Some(Hold::Split) => "This county is split".into(),
        },
        counts: Some([hours, food, money]),
        missing: format!(
            "The first two counts settle who holds a county. For now they only show: nothing follows from them. \
             The game doesn't say how many hours State Police and federal agents spend here, what companies here pay \
             in taxes, or who {} people.",
            if page.care.is_some() {
                "houses"
            } else {
                "houses and cares for"
            }
        ),
    }
}

fn uncounted() -> Words {
    Words {
        verdict: "Who holds it: not counted".into(),
        counts: None,
        missing: "The game counts police and organizers in our own county only.".into(),
    }
}

#[derive(SystemParam)]
pub(super) struct HoldingView<'w> {
    position: Navigation<'w>,
    session: Res<'w, ObserverSession>,
    organizer: Option<Res<'w, OrganizerClient>>,
    selected: Res<'w, Selection>,
}

impl HoldingView<'_> {
    fn is_changed(&self) -> bool {
        self.position.is_changed()
            || self.session.is_changed()
            || self
                .organizer
                .as_ref()
                .is_some_and(DetectChanges::is_changed)
            || self.selected.is_changed()
    }

    /// The words of the selected county. None where no county is selected or the campaign holds no count.
    fn words(&self) -> Option<Words> {
        if self.position.workspace() != Some(Workspace::Map) {
            return None;
        }
        let county = self.selected.county()?;
        let page = organizer::holding_page(self.organizer.as_deref()?, &self.session)?;
        Some(if page.county == county.as_str() {
            counted(page)
        } else {
            uncounted()
        })
    }
}

/// Writes the counts of the selected county and shows the section while it has any.
pub(super) fn paint(
    view: HoldingView,
    mut boxes: Query<(&HoldingBox, &mut Node)>,
    mut texts: Query<(&HoldingText, &mut Text)>,
) {
    if !view.is_changed() {
        return;
    }
    let words = view.words();
    let counts = words.as_ref().and_then(|words| words.counts.as_ref());
    let part = |at: usize| counts.and_then(|counts| counts[at].1);
    for (which, mut node) in &mut boxes {
        let shown = match *which {
            HoldingBox::Section => words.is_some(),
            HoldingBox::Counts => counts.is_some(),
            HoldingBox::Bar(at) => part(at).is_some(),
            HoldingBox::Order(at) => {
                #[allow(
                    clippy::cast_precision_loss,
                    reason = "a part in a thousand sizes a bar"
                )]
                let width = percent(part(at).unwrap_or(0) as f32 / 10.0);
                if node.width != width {
                    node.width = width;
                }
                true
            }
        };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    let Some(words) = words.as_ref() else { return };
    for (which, mut text) in &mut texts {
        let line = match *which {
            HoldingText::Verdict => words.verdict.clone(),
            HoldingText::Count(at) => {
                counts.map_or_else(String::new, |counts| counts[at].0.clone())
            }
            HoldingText::Missing => words.missing.clone(),
        };
        text.set_if_neq(Text::new(line));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn page(hours: (i128, i128), food: Option<(i128, i128)>) -> HoldingPage {
        const fn count((order, movement): (i128, i128)) -> HoldingCount {
            HoldingCount { order, movement }
        }
        HoldingPage {
            period: 3,
            county: String::new(),
            hours: count(hours),
            all_hours: None,
            food: match food {
                Some(food) => Some(count(food)),
                None => None,
            },
            care: None,
            short_of_care: None,
            money: match food {
                Some(_) => Some(count((3_000_000, 1_000_000))),
                None => None,
            },
        }
    }

    #[test]
    fn the_verdict_follows_the_first_two_counts_and_a_tie_stays_with_the_order() {
        for (hours, food, verdict) in [
            ((900, 8), Some((2_800, 0)), "The order holds this county"),
            ((8, 8), Some((56, 56)), "The order holds this county"),
            ((8, 9), Some((56, 84)), "We hold this county"),
            ((8, 9), Some((84, 56)), "This county is split"),
            ((9, 8), Some((56, 84)), "This county is split"),
            ((900, 8), None, "The order holds this county"),
        ] {
            assert_eq!(
                counted(&page(hours, food)).verdict,
                verdict,
                "{hours:?} {food:?}"
            );
        }
    }

    #[test]
    fn the_first_count_tells_the_hours_everyone_gave_from_those_that_count() {
        let mut page = page((900, 100), None);
        page.all_hours = Some(16_000);
        let words = counted(&page);
        assert_eq!(words.verdict, "The order holds this county");
        let [hours, ..] = words.counts.expect("three counts");
        assert_eq!(
            hours.0,
            "The county pays for 900 hours of police. Our members gave 16,000 hours: talks at work, tasks from our \
             meetings and anti-imperialist strikes. 100 of those count here, from members who are with the movement. A \
             raise we won doesn't bring anyone over by itself."
        );
    }

    #[test]
    fn each_count_gives_both_sides_and_says_what_is_not_known_yet() {
        let words = counted(&page((900, 100), Some((2_800, 56))));
        let [hours, food, money] = words.counts.expect("three counts");
        assert_eq!(
            hours.0,
            "The county pays for 900 hours of police. Our members gave 100 hours: talks at work, tasks from our meetings \
             and anti-imperialist strikes."
        );
        assert_eq!(hours.1, Some(900));
        assert_eq!(food.0, "Shops and programs fed 100 people. We fed 2.");
        assert_eq!(money.1, Some(750));
        let mut with_care = page((900, 100), Some((2_800, 56)));
        with_care.care = Some(HoldingCount {
            order: 1_400,
            movement: 84,
        });
        let words = counted(&with_care);
        let [_, food, _] = words.counts.expect("three counts");
        assert_eq!(
            food.0,
            "Shops and programs fed 100 people. We fed 2. Paid providers looked after 50 people. We looked after 3. Only \
             the food is in the bar."
        );
        assert!(words.missing.ends_with("or who houses people."));
        let [_, food, money] = counted(&page((900, 0), None)).counts.expect("three counts");
        assert_eq!((food.0.as_str(), food.1), (NOT_YET, None));
        assert_eq!((money.0.as_str(), money.1), (NOT_YET, None));
        assert_eq!(uncounted().counts, None);
    }
}
