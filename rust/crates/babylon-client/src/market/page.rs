//! The page of the share market: the Babylon 100 over the game, every line with what moved it, and one of them close.
//!
//! Its parts are laid once, when the workspace opens, and stay until it ends: a reading changes only what they say.
//! Nothing scrolls. The table shows as many lines as the window has room for, and a key turns to the next ones.

use babylon_interface::kit::columns::{self, Column};
use babylon_interface::kit::key::{self, KeyKind};
use babylon_interface::kit::plate::plate;
use babylon_interface::kit::{
    card_table as lay_out, table_row, BodyPadding, CellRoom, PartState, PlateSpec, RowChosen,
    TableCell,
};
use babylon_interface::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, ThemedText, TypeStyle, SPACE_12, SPACE_16,
    SPACE_24, SPACE_4, SPACE_8,
};
use babylon_persistence::money_journal::{ShareLineKind, ShareMarketReading, ShareQuote};
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::Activate;

use super::read::{Current, Past};
use super::words::{self, Moved, Order};
use crate::atlas::CountyAtlas;
use crate::classes;
use crate::decision_surface::SurfaceId;
use crate::kit_surface::KitSurface;
use crate::navigation::{Navigation, Workspace};
use crate::observer_io::ObserverSet;
use crate::observer_ui::ObserverViewport;

/// The line that the page shows close.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Chosen(pub(super) Option<ShareLineKind>);

impl Chosen {
    /// The line chosen, or the one the strip names first, or the dearest.
    pub(super) fn line<'a>(&self, reading: &'a ShareMarketReading) -> Option<&'a ShareQuote> {
        let own = self
            .0
            .and_then(|kind| reading.lines.iter().find(|line| line.kind == kind));
        own.or_else(|| words::movers(reading, 1).pop())
            .or_else(|| reading.lines.first())
    }
}

/// The part of the table that shows.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Sheet {
    pub(super) order: Order,
    /// The place in that order of its first line.
    first: usize,
    /// How many lines it has room for.
    room: usize,
}

impl Sheet {
    /// Turns to the next lines, and from the last ones back to the first.
    fn turn(&mut self, lines: usize) {
        self.first += self.room;
        if self.first >= lines {
            self.first = 0;
        }
    }
}

/// The height of a line of the table.
const ROW: f32 = 30.0;
/// The height of the names over the table's columns.
const HEADING: f32 = 24.0;
/// The most lines a table shows, on the largest window.
const MOST_ROWS: usize = 20;
/// The width of the table's plate.
const TABLE: f32 = 760.0;
/// The height of what stands over the plates.
const HEAD: f32 = 58.0;
/// What a plate with a table keeps for its title, its keys, its padding and its shadow.
const AROUND_THE_TABLE: f32 = 34.0 + SPACE_12 + HEADING + SPACE_8 + 36.0 + SPACE_16 + 12.0;
/// The height of the index's plate.
const INDEX: f32 = 150.0;
/// A figure's chart keeps room for this many closes: two years of them.
const CLOSES_TO_COME: usize = 26;

/// The columns of the table, from left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Place,
    Name,
    Cost,
    Moved,
    Yields,
    Why,
}

impl Field {
    const ALL: [Self; 6] = [
        Self::Place,
        Self::Name,
        Self::Cost,
        Self::Moved,
        Self::Yields,
        Self::Why,
    ];

    const fn room(self) -> CellRoom {
        match self {
            Self::Place => CellRoom::Px(28.0),
            Self::Name => CellRoom::Rest,
            Self::Cost => CellRoom::Px(70.0),
            Self::Moved => CellRoom::Px(74.0),
            Self::Yields => CellRoom::Px(52.0),
            Self::Why => CellRoom::Px(176.0),
        }
    }

    const fn style(self) -> TypeStyle {
        match self {
            Self::Place | Self::Yields | Self::Why => TypeStyle::BodySm,
            Self::Name | Self::Moved => TypeStyle::BodySmStrong,
            Self::Cost => TypeStyle::ReadoutXs,
        }
    }

    const fn heading(self) -> &'static str {
        match self {
            Self::Place => "",
            Self::Name => "Company",
            Self::Cost => "All shares",
            Self::Moved => "This turn",
            Self::Yields => "Yields",
            Self::Why => "What moved it",
        }
    }
}

/// What a text of the page tells.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Says {
    Index,
    IndexMoved,
    /// What the index is, or why it does not show.
    Under,
    LoanRate,
    AllCost,
    AllBooks,
    /// What buyers pay for a dollar of a year's profit.
    ForADollar,
    Highest,
    Name,
    Price,
    PriceMoved,
    Story,
    Books,
    Cost,
    AgainstTheBooks,
    Turn,
    /// Which lines of how many the table shows.
    Lines,
    Cell(usize, Field),
}

/// What the page can say of a market.
struct Shown<'a> {
    reading: Option<&'a ShareMarketReading>,
    note: Option<String>,
    sheet: Sheet,
    lines: Vec<&'a ShareQuote>,
    chosen: Option<&'a ShareQuote>,
    atlas: Option<&'a CountyAtlas>,
}

impl<'a> Shown<'a> {
    fn new(
        current: &'a Current,
        chosen: Chosen,
        sheet: Sheet,
        atlas: Option<&'a CountyAtlas>,
    ) -> Self {
        // Before the market opens a line has books and no price, and the page says so in place of a table.
        let reading = current
            .reading()
            .map(|(_, reading)| reading)
            .filter(|_| current.has_prices());
        Self {
            reading,
            note: match (current.words(), current.reading()) {
                (None, Some((_, reading))) if reading.history.is_empty() => {
                    Some(NOT_OPEN_YET.to_owned())
                }
                (words, _) => words,
            },
            sheet,
            lines: reading.map_or_else(Vec::new, |reading| sheet.order.sort(reading)),
            chosen: reading.and_then(|reading| chosen.line(reading)),
            atlas,
        }
    }

    /// The line in this row of the table.
    fn row(&self, row: usize) -> Option<&'a ShareQuote> {
        (row < self.sheet.room)
            .then(|| self.lines.get(self.sheet.first + row).copied())
            .flatten()
    }

    fn total(&self, of: impl Fn(&ShareQuote) -> i128) -> i128 {
        self.lines.iter().map(|line| of(line)).sum()
    }

    fn cell(&self, row: usize, column: Field) -> (String, ColorToken) {
        let Some(line) = self.row(row) else {
            return (String::new(), ColorToken::Ink);
        };
        match column {
            Field::Place => (
                (self.sheet.first + row + 1).to_string(),
                ColorToken::InkFaint,
            ),
            Field::Name => (words::name(line), ColorToken::Ink),
            Field::Cost => (words::dollars(line.price), ColorToken::Ink),
            Field::Moved => {
                let moved = Moved::of(line);
                (moved.words, moved.ink)
            }
            Field::Yields => (
                words::yields(words::yearly_profit(line), line.price).unwrap_or_default(),
                ColorToken::InkMuted,
            ),
            Field::Why => (sentence_case(words::why(line.reason)), ColorToken::InkMuted),
        }
    }

    /// What a line of the chosen company tells; nothing while there is none.
    fn close_up(&self, says: Says) -> (String, ColorToken) {
        let Some(line) = self.chosen else {
            return (String::new(), ColorToken::Ink);
        };
        match says {
            Says::Name => (words::name(line), ColorToken::Ink),
            Says::Price => (words::dollars(line.price), ColorToken::Gold),
            Says::PriceMoved => {
                let moved = Moved::of(line);
                (moved.words, moved.ink)
            }
            Says::Story => (words::story(line, self.atlas), ColorToken::Ink),
            Says::Books => (words::dollars(line.books), ColorToken::InkMuted),
            Says::Cost => (words::dollars(line.price), ColorToken::Gold),
            Says::AgainstTheBooks => (words::against_the_books(line), ColorToken::InkMuted),
            _ => (words::turn(line), ColorToken::InkMuted),
        }
    }

    fn say(&self, says: Says) -> (String, ColorToken) {
        let Some(reading) = self.reading else {
            return match says {
                Says::Under => (self.note.clone().unwrap_or_default(), ColorToken::Ink),
                _ => (String::new(), ColorToken::Ink),
            };
        };
        match says {
            Says::Cell(row, column) => self.cell(row, column),
            Says::Index => (
                reading
                    .history
                    .last()
                    .map(|last| words::points(last.index))
                    .unwrap_or_default(),
                ColorToken::Ink,
            ),
            Says::IndexMoved => {
                let moved = Moved::of_index(reading);
                (moved.words, moved.ink)
            }
            Says::Under => self.note.as_ref().map_or_else(
                || {
                    (
                        "The hundred companies whose shares cost most. 10,000 when the market opened."
                            .to_owned(),
                        ColorToken::InkMuted,
                    )
                },
                |note| (note.clone(), ColorToken::Gold),
            ),
            Says::LoanRate => (words::rate(reading.loan_rate_ppm), ColorToken::Ink),
            Says::AllCost => (words::dollars(self.total(|line| line.price)), ColorToken::Ink),
            Says::AllBooks => (words::dollars(self.total(|line| line.books)), ColorToken::Ink),
            Says::ForADollar => {
                let (price, profit) = (
                    self.total(|line| line.price),
                    self.total(words::yearly_profit),
                );
                let words = if profit > 0 {
                    let cents = (100 * price + profit / 2) / profit;
                    format!("${}.{:02}", cents / 100, cents % 100)
                } else {
                    "No profit".to_owned()
                };
                (words, ColorToken::Ink)
            }
            Says::Highest => {
                let highest = reading.history.iter().map(|close| close.index).max();
                (
                    highest.map(words::points).unwrap_or_default(),
                    ColorToken::InkFaint,
                )
            }
            Says::Lines => {
                let last = (self.sheet.first + self.sheet.room).min(self.lines.len());
                (
                    format!("{} to {last} of {}", self.sheet.first + 1, self.lines.len()),
                    ColorToken::InkMuted,
                )
            }
            _ => self.close_up(says),
        }
    }
}

const NOT_OPEN_YET: &str = "The market has not opened yet. Buyers wait for a few periods of sales and costs before they name a price.";

/// `words` with its first letter in upper case.
fn sentence_case(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// The surface over the scene's rectangle.
#[derive(Component)]
struct Page;

/// What shows only while shares have prices.
#[derive(Component)]
struct NeedsPrices;

/// A row of the table, by its place on the sheet.
#[derive(Component, Clone, Copy)]
struct Row(usize);

/// The key that sorts the table by this order. The order that holds is shut.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
struct Sorts(Order);

/// A frame that holds a chart, redrawn when its figure changes.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Chart {
    Index,
    Price,
}

/// The inked part of a bar under the chosen company.
#[derive(Component, Clone, Copy)]
enum Length {
    Books,
    Cost,
}

/// Lays the page's parts.
struct Hand<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    theme: &'a Theme,
    fonts: &'a InterfaceFonts,
}

impl Hand<'_, '_, '_> {
    /// A text that the reading writes.
    fn says(&mut self, under: Entity, style: TypeStyle, says: Says) -> Entity {
        self.commands
            .spawn((
                text::text(self.theme, self.fonts, style, ColorToken::Ink, ""),
                says,
                ChildOf(under),
            ))
            .id()
    }

    /// Words that stay.
    fn words(&mut self, under: Entity, style: TypeStyle, ink: ColorToken, words: &str) {
        self.commands.spawn((
            text::text(self.theme, self.fonts, style, ink, words),
            ChildOf(under),
        ));
    }

    fn place(&mut self, under: Entity, node: Node) -> Entity {
        self.commands.spawn((node, ChildOf(under))).id()
    }

    /// A plate that fills `place`, and its body.
    fn plate(&mut self, under: Entity, title: &str) -> Entity {
        let slots = plate(
            self.commands,
            self.theme,
            self.fonts,
            PlateSpec {
                title: Some(title),
                state: PartState::Neutral,
                body: BodyPadding::Padded,
                footer: false,
            },
        );
        self.commands
            .entity(slots.root)
            .insert((lay_out::filling(lay_out::file(0.0)), ChildOf(under)));
        slots.body
    }

    fn figure(&mut self, under: Entity, label: &str, says: Says) {
        let place = self.place(under, lay_out::file(SPACE_4));
        self.words(place, TypeStyle::Caption, ColorToken::InkMuted, label);
        self.says(place, TypeStyle::CardHeading, says);
    }

    fn head(&mut self, page: Entity) {
        let head = self.place(page, lay_out::high(lay_out::rank(SPACE_24), HEAD));
        let index = self.place(head, lay_out::filling(lay_out::file(SPACE_4)));
        let line = self.place(index, lay_out::rank(SPACE_12));
        self.words(
            line,
            TypeStyle::CardHeading,
            ColorToken::InkMuted,
            "BABYLON 100",
        );
        self.says(line, TypeStyle::Readout, Says::Index);
        self.says(line, TypeStyle::BodyStrong, Says::IndexMoved);
        self.says(index, TypeStyle::Caption, Says::Under);
        let figures = self
            .commands
            .spawn((lay_out::rank(SPACE_24), NeedsPrices, ChildOf(head)))
            .id();
        self.figure(figures, "A loan costs, a year", Says::LoanRate);
        self.figure(figures, "All shares cost", Says::AllCost);
        self.figure(figures, "On the books", Says::AllBooks);
        self.figure(figures, "For $1 of yearly profit", Says::ForADollar);
    }

    fn index(&mut self, under: Entity) {
        let place = self.place(under, lay_out::high(lay_out::file(0.0), INDEX));
        let body = self.plate(place, "The Babylon 100 so far");
        self.says(body, TypeStyle::Caption, Says::Highest);
        self.commands.spawn((
            lay_out::filling(lay_out::rank(0.0)),
            Chart::Index,
            ChildOf(body),
        ));
    }

    fn bar(&mut self, under: Entity, label: &str, ink: ColorToken, length: Length, says: Says) {
        let line = self.place(under, lay_out::rank(SPACE_8));
        let place = self.place(line, lay_out::wide(lay_out::rank(0.0), 150.0));
        self.words(place, TypeStyle::Caption, ColorToken::InkMuted, label);
        let bar = columns::bar(self.commands, self.theme, ink);
        self.commands.entity(bar.inked).insert(length);
        self.commands.entity(bar.root).insert(ChildOf(line));
        let place = self.place(line, lay_out::wide(lay_out::rank(0.0), 64.0));
        self.says(place, TypeStyle::ReadoutXs, says);
    }

    fn close_up(&mut self, under: Entity) {
        let place = self.place(under, lay_out::filling(lay_out::file(0.0)));
        let body = self.plate(place, "One company, close");
        let body = self.place(body, lay_out::filling(lay_out::file(SPACE_8)));
        let line = self.place(body, lay_out::rank(SPACE_12));
        self.says(line, TypeStyle::CardHeading, Says::Name);
        self.says(line, TypeStyle::CardHeading, Says::Price);
        self.says(line, TypeStyle::BodyStrong, Says::PriceMoved);
        self.says(body, TypeStyle::Body, Says::Story);
        let bars = self.place(body, lay_out::file(SPACE_4));
        self.bar(
            bars,
            "Owns, less what it owes",
            ColorToken::Chrome2,
            Length::Books,
            Says::Books,
        );
        self.bar(
            bars,
            "Its shares cost",
            ColorToken::Gold,
            Length::Cost,
            Says::Cost,
        );
        self.says(body, TypeStyle::Caption, Says::AgainstTheBooks);
        self.says(body, TypeStyle::Caption, Says::Turn);
        self.commands.spawn((
            lay_out::filling(lay_out::rank(0.0)),
            Chart::Price,
            ChildOf(body),
        ));
    }

    fn table(&mut self, under: Entity) {
        let body = self.plate(under, "What moved, and why");
        let rows = self.place(body, lay_out::filling(lay_out::file(0.0)));
        let cells = |style: Option<TypeStyle>, ink, words: fn(Field) -> &'static str| {
            Field::ALL.map(|column| TableCell {
                room: column.room(),
                style: style.unwrap_or_else(|| column.style()),
                ink,
                words: words(column),
            })
        };
        let heading = cells(
            Some(TypeStyle::Caption),
            ColorToken::InkFaint,
            Field::heading,
        );
        let heading =
            table_row::table_heading(self.commands, self.theme, self.fonts, HEADING, &heading);
        self.commands.entity(heading.root).insert(ChildOf(rows));
        let empty = cells(None, ColorToken::Ink, |_| "");
        for row in 0..MOST_ROWS {
            let slots = table_row::table_row(
                self.commands,
                self.theme,
                self.fonts,
                (ROW, ColorToken::Plate),
                &empty,
            );
            for (cell, column) in slots.cells.iter().zip(Field::ALL) {
                self.commands.entity(*cell).insert(Says::Cell(row, column));
            }
            self.commands
                .entity(slots.root)
                .insert((Row(row), ChildOf(rows)))
                .observe(press_row);
        }
        let foot = self.place(body, lay_out::high(lay_out::rank(SPACE_12), 36.0));
        for order in [Order::Dearest, Order::MovedMost] {
            let label = match order {
                Order::Dearest => "Dearest first",
                Order::MovedMost => "Biggest moves first",
            };
            let key = key::key(self.commands, self.theme, self.fonts, KeyKind::Plain, label);
            self.commands
                .entity(key)
                .insert((Sorts(order), ChildOf(foot)))
                .observe(sort);
        }
        let next = key::key(
            self.commands,
            self.theme,
            self.fonts,
            KeyKind::Plain,
            "Next lines",
        );
        self.commands
            .entity(next)
            .insert(ChildOf(foot))
            .observe(turn);
        self.says(foot, TypeStyle::Caption, Says::Lines);
    }
}

fn open(mut commands: Commands, theme: Res<Theme>, fonts: Res<InterfaceFonts>) {
    // No camera draws a world here, so the page's own ground covers the window under the bars.
    commands.spawn((
        lay_out::backdrop(0.0),
        themed::background(&theme, ColorToken::Field),
        KitSurface(SurfaceId::Market),
        DespawnOnExit(Workspace::Market),
        GlobalZIndex(-1),
        Pickable::IGNORE,
    ));
    let root = commands
        .spawn((
            Page,
            classes::overlay(SurfaceId::Market, Workspace::Market),
            TabGroup::new(12),
        ))
        .id();
    let mut hand = Hand {
        commands: &mut commands,
        theme: &theme,
        fonts: &fonts,
    };
    let mut whole = lay_out::backdrop(0.0);
    whole.flex_direction = FlexDirection::Column;
    whole.row_gap = px(SPACE_8);
    let page = hand.place(root, whole);
    hand.head(page);
    let plates = hand
        .commands
        .spawn((
            lay_out::filling(lay_out::stretched(lay_out::rank(SPACE_16))),
            NeedsPrices,
            ChildOf(page),
        ))
        .id();
    let left = hand.place(plates, lay_out::filling(lay_out::file(SPACE_16)));
    hand.index(left);
    hand.close_up(left);
    let right = hand.place(plates, lay_out::wide(lay_out::file(0.0), TABLE));
    hand.table(right);
}

fn press_row(
    event: On<Activate>,
    rows: Query<&Row>,
    current: Res<Current>,
    sheet: Res<Sheet>,
    mut chosen: ResMut<Chosen>,
) {
    let shown = Shown::new(&current, *chosen, *sheet, None);
    let line = rows
        .get(event.entity)
        .ok()
        .and_then(|row| shown.row(row.0))
        .map(|line| line.kind);
    if line.is_some() {
        chosen.set_if_neq(Chosen(line));
    }
}

fn sort(event: On<Activate>, keys: Query<&Sorts>, mut sheet: ResMut<Sheet>) {
    if let Ok(Sorts(order)) = keys.get(event.entity) {
        let next = Sheet {
            order: *order,
            first: 0,
            ..*sheet
        };
        sheet.set_if_neq(next);
    }
}

fn turn(_: On<Activate>, current: Res<Current>, mut sheet: ResMut<Sheet>) {
    if let Some((_, reading)) = current.reading() {
        sheet.turn(reading.lines.len());
    }
}

/// How many lines of a table a page this high has room for.
fn rows_in(height: f32) -> usize {
    let room = ((height - HEAD - SPACE_8 - AROUND_THE_TABLE) / ROW).floor();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to a small count first"
    )]
    let rows = room.clamp(1.0, 20.0) as usize;
    rows.min(MOST_ROWS)
}

/// Keeps the page on the scene's rectangle, and the table as long as it has room for.
fn fit(
    (viewport, scale): (Res<ObserverViewport>, Option<Res<UiScale>>),
    mut pages: Query<&mut Node, With<Page>>,
    mut sheet: ResMut<Sheet>,
) {
    let (Some(bounds), Ok(mut page)) = (viewport.0, pages.single_mut()) else {
        return;
    };
    let scale = scale.map_or(1.0, |scale| scale.0);
    let size = bounds.size() / scale;
    classes::set_box(&mut page, bounds.min / scale, Some(size));
    let room = rows_in(size.y);
    if sheet.room != room {
        sheet.room = room;
    }
}

type Reads<'w> = (
    Res<'w, Current>,
    Res<'w, Chosen>,
    Res<'w, Sheet>,
    Option<Res<'w, CountyAtlas>>,
);

/// Writes what every text of the page tells, and lights the chosen line.
fn write(
    (current, chosen, sheet, atlas): Reads,
    opened: Query<(), Added<Page>>,
    mut texts: Query<(&Says, &mut Text, &mut ThemedText)>,
    mut parts: Query<&mut Node, (With<NeedsPrices>, Without<Row>)>,
    mut rows: Query<(Entity, &Row, &mut Node, Has<RowChosen>)>,
    mut commands: Commands,
) {
    if opened.is_empty() && !(current.is_changed() || chosen.is_changed() || sheet.is_changed()) {
        return;
    }
    let shown = Shown::new(&current, *chosen, *sheet, atlas.as_deref());
    for (says, mut words, mut ink) in &mut texts {
        let (next, token) = shown.say(*says);
        words.set_if_neq(Text::new(next));
        ink.set_if_neq(ThemedText(token));
    }
    let display = |shows: bool| if shows { Display::Flex } else { Display::None };
    for mut node in &mut parts {
        let next = display(shown.reading.is_some());
        if node.display != next {
            node.display = next;
        }
    }
    for (entity, row, mut node, lit) in &mut rows {
        let line = shown.row(row.0);
        let next = display(line.is_some());
        if node.display != next {
            node.display = next;
        }
        let light =
            line.is_some() && line.map(|line| line.kind) == shown.chosen.map(|line| line.kind);
        if light && !lit {
            commands.entity(entity).insert(RowChosen);
        } else if lit && !light {
            commands.entity(entity).remove::<RowChosen>();
        }
    }
}

/// Shuts the key of the order that the table is in.
fn shut(
    sheet: Res<Sheet>,
    keys: Query<(Entity, &Sorts, Has<InteractionDisabled>)>,
    mut commands: Commands,
) {
    for (key, sorts, shut) in &keys {
        let holds = sorts.0 == sheet.order;
        if holds && !shut {
            commands.entity(key).insert(InteractionDisabled);
        } else if shut && !holds {
            commands.entity(key).remove::<InteractionDisabled>();
        }
    }
}

/// Sets the two bars of the chosen company by one scale: the longer one is whole.
fn measure(
    (current, chosen): (Res<Current>, Res<Chosen>),
    opened: Query<(), Added<Page>>,
    mut bars: Query<(&Length, &mut Node)>,
) {
    if opened.is_empty() && !(current.is_changed() || chosen.is_changed()) {
        return;
    }
    let line = current
        .reading()
        .and_then(|(_, reading)| chosen.line(reading));
    for (length, mut node) in &mut bars {
        let part = line.map_or(0.0, |line| {
            let own = match length {
                Length::Books => line.books,
                Length::Cost => line.price,
            };
            part_of(own, line.books.max(line.price))
        });
        let width = percent(100.0 * part);
        if node.width != width {
            node.width = width;
        }
    }
}

/// What part `own` is of `whole`, from nothing to all of it.
fn part_of(own: i128, whole: i128) -> f32 {
    if own <= 0 || whole <= 0 {
        return 0.0;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a length on the screen, in thousandths"
    )]
    let thousandths = (1_000 * own.min(whole) / whole) as f32;
    thousandths / 1_000.0
}

/// The columns of a figure's closes, the last one lit.
fn closes(figure: impl Iterator<Item = i128>, ink: ColorToken) -> Vec<Column> {
    let figure: Vec<i128> = figure.collect();
    let highest = figure.iter().copied().max().unwrap_or(0);
    let last = figure.len().saturating_sub(1);
    figure
        .iter()
        .enumerate()
        .map(|(at, value)| Column {
            height: part_of(*value, highest),
            ink: if at == last { ColorToken::Gold } else { ink },
        })
        .collect()
}

/// Draws the two charts again when their figures change.
fn draw(
    (current, chosen, past): (Res<Current>, Res<Chosen>, Res<Past>),
    theme: Res<Theme>,
    frames: Query<(Entity, Ref<Chart>, Option<&Children>)>,
    mut commands: Commands,
) {
    let changed = current.is_changed() || chosen.is_changed() || past.is_changed();
    let reading = current.reading().map(|(_, reading)| reading);
    for (frame, chart, held) in &frames {
        if !changed && !chart.is_added() {
            continue;
        }
        let figure = match (*chart, reading) {
            (_, None) => Vec::new(),
            (Chart::Index, Some(reading)) => closes(
                reading.history.iter().map(|close| i128::from(close.index)),
                ColorToken::Chrome2,
            ),
            (Chart::Price, Some(reading)) => chosen
                .line(reading)
                .and_then(|line| past.prices(line.kind))
                .map(|prices| closes(prices.iter().map(|(_, price)| *price), ColorToken::Chrome3))
                .unwrap_or_default(),
        };
        for child in held.into_iter().flatten() {
            commands.entity(*child).despawn();
        }
        if !figure.is_empty() {
            let drawn = columns::columns(&mut commands, &theme, CLOSES_TO_COME, &figure);
            commands.entity(frame).add_child(drawn);
        }
    }
}

fn is_open(position: Navigation) -> bool {
    position.workspace() == Some(Workspace::Market)
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Chosen>()
        .init_resource::<Sheet>()
        .init_resource::<ObserverViewport>()
        .add_systems(OnEnter(Workspace::Market), open)
        .add_systems(
            Update,
            (fit, write, shut, measure, draw)
                .chain()
                .in_set(ObserverSet::Paint)
                .run_if(is_open),
        );
}

#[cfg(test)]
mod tests {
    use super::super::words::support::market;
    use super::*;

    fn shown<'a>(current: &'a Current, chosen: Chosen, first: usize) -> Shown<'a> {
        let sheet = Sheet {
            order: Order::Dearest,
            first,
            room: 12,
        };
        Shown::new(current, chosen, sheet, None)
    }

    fn says(current: &Current, says: Says) -> String {
        shown(current, Chosen::default(), 0).say(says).0
    }

    #[test]
    fn the_head_adds_up_every_line() {
        let current = Current::of(4, Ok(market()));
        assert_eq!(says(&current, Says::Index), "9,660");
        assert_eq!(says(&current, Says::IndexMoved), "▼ 3.4%");
        assert_eq!(says(&current, Says::LoanRate), "4.21%");
        // 300 + 190 + 150 + 91, and eleven trades of 78 down to 68, in billions.
        assert_eq!(says(&current, Says::AllCost), "$1.5tn");
        assert_eq!(says(&current, Says::AllBooks), "$600bn");
        // Fifteen lines that make 6 billion a year each.
        assert_eq!(says(&current, Says::ForADollar), "$17.04");
    }

    #[test]
    fn a_row_tells_the_line_in_its_place_and_nothing_past_the_last() {
        let current = Current::of(4, Ok(market()));
        assert_eq!(
            Field::ALL.map(|column| says(&current, Says::Cell(1, column))),
            [
                "2",
                "Coal · National 1",
                "$190bn",
                "▼ 5.0%",
                "3.2%",
                "Crews are out"
            ]
        );
        assert_eq!(
            says(&current, Says::Cell(3, Field::Name)),
            "US-owned plants, Canada"
        );
        let second = shown(&current, Chosen::default(), 12);
        assert_eq!(second.say(Says::Cell(0, Field::Place)).0, "13");
        assert_eq!(second.say(Says::Cell(3, Field::Name)).0, "");
        assert_eq!(second.say(Says::Lines).0, "13 to 15 of 15");
        assert_eq!(second.say(Says::Cell(12, Field::Name)).0, "");
    }

    #[test]
    fn the_page_shows_a_strike_close_until_a_line_is_chosen() {
        let current = Current::of(4, Ok(market()));
        assert_eq!(says(&current, Says::Name), "Coal · National 1");
        assert!(says(&current, Says::Story).contains("withheld 61,000 of its 410,000 hours"));
        let bread = Chosen(Some(ShareLineKind::Company([1; 32])));
        let bread = shown(&current, bread, 0);
        assert_eq!(bread.say(Says::Name).0, "Bread · National 1");
        assert_eq!(bread.say(Says::PriceMoved).1, ColorToken::CrimsonInk);
        let gone = Chosen(Some(ShareLineKind::Company([200; 32])));
        assert_eq!(
            shown(&current, gone, 0).say(Says::Name).0,
            "Coal · National 1"
        );
    }

    #[test]
    fn before_the_market_opens_the_page_says_so_and_shows_no_figure() {
        let mut early = market();
        early.history.clear();
        for line in &mut early.lines {
            (line.price, line.price_before) = (0, None);
        }
        let current = Current::of(2, Ok(early));
        assert_eq!(says(&current, Says::Under), NOT_OPEN_YET);
        for silent in [
            Says::Index,
            Says::LoanRate,
            Says::AllCost,
            Says::Name,
            Says::Cell(0, Field::Name),
        ] {
            assert_eq!(says(&current, silent), "");
        }
    }

    #[test]
    fn a_table_turns_through_every_line_and_back_to_the_first() {
        let mut sheet = Sheet {
            order: Order::Dearest,
            first: 0,
            room: 12,
        };
        sheet.turn(30);
        sheet.turn(30);
        assert_eq!(sheet.first, 24);
        sheet.turn(30);
        assert_eq!(sheet.first, 0);
        assert_eq!(rows_in(572.0), 12);
        assert_eq!(rows_in(10.0), 1);
        assert_eq!(rows_in(5_000.0), MOST_ROWS);
    }

    #[test]
    fn a_chart_stands_on_nothing_and_its_highest_close_is_whole() {
        let drawn = closes([50, 100, 25].into_iter(), ColorToken::Chrome2);
        let heights: Vec<f32> = drawn.iter().map(|column| column.height).collect();
        assert_eq!(heights, [0.5, 1.0, 0.25]);
        assert_eq!(
            drawn.iter().map(|column| column.ink).collect::<Vec<_>>(),
            [ColorToken::Chrome2, ColorToken::Chrome2, ColorToken::Gold]
        );
        assert!(closes(std::iter::empty(), ColorToken::Chrome2).is_empty());
    }
}
