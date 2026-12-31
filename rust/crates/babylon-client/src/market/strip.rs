//! The strip under the top bar: the Babylon 100, the three prices that moved most, and what a loan costs.
//!
//! It stands under the bar of every workspace. A press on a company opens the page at that company, with what moved
//! its price; a press anywhere else on the strip opens the page. Before a period has closed it says so and shows no
//! price.

use babylon_interface::kit::{card_table as lay_out, table_row, CellRoom, TableCell};
use babylon_interface::theme::{ColorToken, InterfaceFonts, Theme, ThemedText, TypeStyle};
use babylon_persistence::money_journal::{ShareLineKind, ShareQuote};
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use super::plugin::MarketCommand;
use super::read::Current;
use super::words::{self, Moved};
use crate::decision_surface::SurfaceId;
use crate::kit_surface::KitSurface;
use crate::navigation::{Screen, WorldLive};
use crate::observer_io::ObserverSet;

/// How high the strip stands under the bar, with the gap to what is under it.
pub(crate) const HEIGHT: f32 = 24.0;
/// The upper edge of the strip: the foot of the top bar.
const TOP: f32 = 106.0;
/// The height of its lines.
const LINE: f32 = 22.0;
/// How many companies it names.
const MOVERS: usize = 3;
/// The width under which the last of them has no room, as on a small window with larger type.
const FOR_THREE: f32 = 1240.0;
/// The words that open the page, with its key.
const MORE: &str = "More [$]";

/// A part of the strip, from left to right.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Index,
    Mover(usize),
    Loan,
    Open,
}

impl Part {
    const ALL: [Self; 3 + MOVERS] = [
        Self::Index,
        Self::Mover(0),
        Self::Mover(1),
        Self::Mover(2),
        Self::Loan,
        Self::Open,
    ];

    /// The room and the style of its cells: what it is of, the figure, and the words beside it.
    const fn cells(self) -> &'static [(CellRoom, TypeStyle)] {
        match self {
            Self::Index => &[
                (CellRoom::Words, TypeStyle::BodySm),
                (CellRoom::Words, TypeStyle::ReadoutXs),
                (CellRoom::Words, TypeStyle::BodySmStrong),
            ],
            Self::Mover(_) => &[
                (CellRoom::WordsCut, TypeStyle::BodySm),
                (CellRoom::Words, TypeStyle::BodySmStrong),
                (CellRoom::Words, TypeStyle::Caption),
            ],
            Self::Loan => &[
                (CellRoom::Words, TypeStyle::BodySm),
                (CellRoom::Words, TypeStyle::ReadoutXs),
            ],
            Self::Open => &[(CellRoom::Words, TypeStyle::BodySmStrong)],
        }
    }

    /// The companies share the room that the others leave, each by its words.
    fn place(self) -> impl Bundle {
        let mut place = lay_out::file(0.0);
        place.flex_shrink = 0.0;
        if matches!(self, Self::Mover(_)) {
            place.flex_grow = 1.0;
            place.flex_shrink = 1.0;
        }
        place
    }
}

/// One cell of the strip.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct Cell(Part, usize);

/// The root of the strip.
#[derive(Component)]
struct Strip;

type Said = (String, ColorToken);

fn silent() -> Said {
    (String::new(), ColorToken::Ink)
}

fn mover(line: Option<&&ShareQuote>, cell: usize) -> Said {
    let Some(line) = line else {
        return silent();
    };
    match cell {
        0 => (words::short_name(line), ColorToken::Ink),
        1 => {
            let moved = Moved::of(line);
            (moved.words, moved.ink)
        }
        _ => (
            words::why_short(line.reason).to_owned(),
            ColorToken::InkMuted,
        ),
    }
}

/// What a cell of the strip tells of the market that shows.
fn say(current: &Current, Cell(part, cell): Cell) -> Said {
    let reading = current
        .reading()
        .map(|(_, reading)| reading)
        .filter(|_| current.has_prices());
    match (part, cell, reading) {
        (Part::Open, 0, _) => (MORE.to_owned(), ColorToken::Gold),
        (Part::Index, 0, _) => (
            current.behind().map_or_else(
                || "Babylon 100".to_owned(),
                |period| format!("Babylon 100 · period {period}"),
            ),
            ColorToken::InkMuted,
        ),
        // The first company's place is free while there is none, and the reason stands there.
        (Part::Mover(0), 0, None) => {
            let waits = current.reading().is_some() || current.words().is_none();
            let words = if waits {
                NOT_OPEN_YET.to_owned()
            } else {
                current.words().unwrap_or_default()
            };
            (words, ColorToken::InkMuted)
        }
        (Part::Index, 1, Some(reading)) => (
            reading
                .history
                .last()
                .map(|last| words::points(last.index))
                .unwrap_or_default(),
            ColorToken::Ink,
        ),
        (Part::Index, _, Some(reading)) => {
            let moved = Moved::of_index(reading);
            (moved.words, moved.ink)
        }
        (Part::Mover(place), cell, Some(reading)) => {
            mover(words::movers(reading, MOVERS).get(place), cell)
        }
        (Part::Loan, 0, Some(_)) => ("Loans".to_owned(), ColorToken::InkMuted),
        (Part::Loan, 1, Some(reading)) => (words::rate(reading.loan_rate_ppm), ColorToken::Ink),
        (_, _, None) | (Part::Loan | Part::Open, _, _) => silent(),
    }
}

const NOT_OPEN_YET: &str = "The market has not opened yet.";

/// The company that a press on this part opens.
fn opens(current: &Current, part: Part) -> Option<ShareLineKind> {
    let (_, reading) = current.reading().filter(|_| current.has_prices())?;
    match part {
        Part::Mover(place) => words::movers(reading, MOVERS)
            .get(place)
            .map(|line| line.kind),
        _ => None,
    }
}

fn press(
    event: On<Activate>,
    parts: Query<&Part>,
    current: Res<Current>,
    mut commands: MessageWriter<MarketCommand>,
) {
    if let Ok(part) = parts.get(event.entity) {
        commands.write(MarketCommand::Open(opens(&current, *part)));
    }
}

fn lay(mut commands: Commands, theme: Res<Theme>, fonts: Res<InterfaceFonts>) {
    let mut place = lay_out::high(lay_out::rank(0.0), LINE);
    place.position_type = PositionType::Absolute;
    place.left = px(16);
    place.right = px(16);
    place.top = px(TOP);
    let strip = commands
        .spawn((
            Strip,
            place,
            babylon_interface::theme::themed::background(&theme, ColorToken::Field),
            KitSurface(SurfaceId::Market),
            DespawnOnExit(Screen::InGame),
            ZIndex(8),
            TabGroup::new(1),
            Name::new("market.strip"),
        ))
        .id();
    for part in Part::ALL {
        let cells: Vec<TableCell<'_>> = part
            .cells()
            .iter()
            .map(|(room, style)| TableCell {
                room: *room,
                style: *style,
                ink: ColorToken::Ink,
                words: "",
            })
            .collect();
        let slots = table_row::table_row(
            &mut commands,
            &theme,
            &fonts,
            (LINE, ColorToken::Field),
            &cells,
        );
        for (index, cell) in slots.cells.iter().enumerate() {
            commands.entity(*cell).insert(Cell(part, index));
        }
        let place = commands.spawn((part.place(), ChildOf(strip))).id();
        commands
            .entity(slots.root)
            .insert((part, ChildOf(place)))
            .observe(press);
    }
}

/// Writes the strip when the market that shows changes.
fn write(
    current: Res<Current>,
    laid: Query<(), Added<Cell>>,
    mut cells: Query<(&Cell, &mut Text, &mut ThemedText)>,
) {
    if !current.is_changed() && laid.is_empty() {
        return;
    }
    for (cell, mut words, mut ink) in &mut cells {
        let (next, token) = say(&current, *cell);
        words.set_if_neq(Text::new(next));
        ink.set_if_neq(ThemedText(token));
    }
}

/// Gives the first company's place the whole room while a reason stands there, and puts the last company away where
/// the strip is too narrow for it.
fn make_room(
    current: Res<Current>,
    strip: Query<Ref<ComputedNode>, With<Strip>>,
    parts: Query<(&Part, &ChildOf)>,
    mut places: Query<&mut Node>,
) {
    let Ok(strip) = strip.single() else {
        return;
    };
    if !current.is_changed() && !strip.is_changed() {
        return;
    }
    let priced = current.has_prices();
    let width = strip.size().x * strip.inverse_scale_factor;
    let named = if width < FOR_THREE {
        MOVERS - 1
    } else {
        MOVERS
    };
    for (part, place) in &parts {
        let hides = match part {
            Part::Mover(place) => *place >= if priced { named } else { 1 },
            Part::Loan => !priced,
            Part::Index | Part::Open => false,
        };
        let display = if hides { Display::None } else { Display::Flex };
        if let Ok(mut node) = places.get_mut(place.parent()) {
            if node.display != display {
                node.display = display;
            }
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(OnEnter(Screen::InGame), lay).add_systems(
        Update,
        (write, make_room)
            .in_set(ObserverSet::Paint)
            .run_if(in_state(WorldLive)),
    );
}

#[cfg(test)]
mod tests {
    use super::super::read::Refusal;
    use super::super::words::support;
    use super::*;
    use crate::turn_on_screen::TurnOnScreen;

    fn line(current: &Current) -> Vec<String> {
        Part::ALL
            .into_iter()
            .flat_map(|part| (0..3).map(move |cell| Cell(part, cell)))
            .map(|cell| say(current, cell).0)
            .filter(|words| !words.is_empty())
            .collect()
    }

    #[test]
    fn the_strip_reads_from_the_index_to_the_loan_rate() {
        assert_eq!(
            line(&Current::of(4, Ok(support::market()))),
            [
                "Babylon 100",
                "9,660",
                "▼ 3.4%",
                "Coal · National 1",
                "▼ 5.0%",
                "crews are out",
                "Bread · National 1",
                "▼ 25.0%",
                "sold less",
                "Trade 13",
                "▲ 3.0%",
                "sold more",
                "Loans",
                "4.21%",
                MORE
            ]
        );
    }

    #[test]
    fn it_names_the_period_whose_prices_still_show_after_the_next_has_closed() {
        let next = TurnOnScreen::at(5);
        let mut current = Current::of(4, Ok(support::market()));
        current.turn_to(&next.context, Some(next.clone()), None);
        let line = line(&current);
        assert_eq!(line[..2], ["Babylon 100 · period 4", "9,660"]);
    }

    #[test]
    fn with_no_price_it_says_why_and_shows_no_figure() {
        let founding = Current::of(0, Err(Refusal::NoPeriodClosed));
        assert_eq!(
            line(&founding),
            [
                "Babylon 100",
                "No period has closed yet, so no share has a price.",
                MORE
            ]
        );
        let mut early = support::market();
        early.history.clear();
        assert_eq!(
            line(&Current::of(2, Ok(early))),
            ["Babylon 100", NOT_OPEN_YET, MORE]
        );
    }

    #[test]
    fn a_press_on_a_company_opens_that_company_and_the_rest_opens_the_page() {
        let current = Current::of(4, Ok(support::market()));
        assert_eq!(
            opens(&current, Part::Mover(0)),
            Some(ShareLineKind::Company([2; 32]))
        );
        for part in [Part::Index, Part::Loan, Part::Open] {
            assert_eq!(opens(&current, part), None);
        }
        let none = Current::of(0, Err(Refusal::NoMarket));
        assert_eq!(opens(&none, Part::Mover(0)), None);
    }
}
