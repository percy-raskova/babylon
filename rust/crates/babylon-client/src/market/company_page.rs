//! The page of one company: what moved its price, where its people work, and a call at one of those workplaces.
//!
//! It follows the page of every company: its parts are laid once, when it opens, and a reading changes only what they
//! say. `company` makes the words.

use babylon_interface::kit::key::{self, KeyKind};
use babylon_interface::kit::{
    card_table as lay_out, columns, link, table_row, CellRoom, RowChosen, TableCell,
};
use babylon_interface::theme::{
    ColorToken, InterfaceFonts, Theme, ThemedText, TypeStyle, SPACE_12, SPACE_16, SPACE_24,
    SPACE_4, SPACE_8,
};
use bevy::ecs::system::SystemParam;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::Activate;

use super::company::{self, AnHour, AskColumn, Cause, Figure, Sources, Workplace, CAUSES};
use super::hand::{self, Hand};
use super::plugin::MarketCommand;
use super::read::{Current, Past};
use super::words::{self, Moved};
use crate::atlas::CountyAtlas;
use crate::classes;
use crate::decision_surface::SurfaceId;
use crate::dossier;
use crate::glance::{self, Owner};
use crate::human_numbers;
use crate::navigation::{MarketPlate, Navigate, Navigation, Perspective};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_ui::{ObserverFrame, ObserverViewport};
use crate::organizer::call_there::{self, CallThere};
use crate::organizer::{OrganizerAction, OrganizerClient, OrganizerInspector, OurCounty};
use crate::selection::{Selection, Thing};

const ROW: f32 = 30.0;
const HEADING: f32 = 24.0;
const ASK: f32 = 24.0;
/// The most workplaces a list shows, on the largest window.
const MOST_ROWS: usize = 20;
/// Every ask that a forecast weighs: eight steps of pay.
const ASKS: usize = 8;
const HEAD: f32 = 58.0;
/// The width of the plate on what moved the price, and of the plate on a call.
const WHY: f32 = 392.0;
const CALL: f32 = 432.0;
/// What the plate with the list keeps for its title, its foot, its padding and its shadow.
const AROUND_THE_LIST: f32 = 34.0 + SPACE_12 + HEADING + SPACE_8 + 36.0 + 52.0 + SPACE_16 + 12.0;

/// The height of a line that sets what an hour makes one owner beside another, and what its plate keeps for its title,
/// its padding and its shadow.
const BESIDE: f32 = 24.0;
const AROUND_BESIDE: f32 = 34.0 + SPACE_12 + SPACE_8 + SPACE_16 + 12.0;
/// The fewest of those lines that are worth a plate, and the most, on the largest window: the market, the trade and its
/// companies.
const FEWEST_BESIDE: usize = 5;
const MOST_BESIDE: usize = 18;

/// The columns of the list of workplaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Name,
    AtWork,
    Ours,
    Made,
}

impl Field {
    const ALL: [Self; 4] = [Self::Name, Self::AtWork, Self::Ours, Self::Made];

    const fn room(self) -> CellRoom {
        match self {
            Self::Name => CellRoom::Rest,
            Self::AtWork => CellRoom::Px(62.0),
            Self::Ours => CellRoom::Px(122.0),
            Self::Made => CellRoom::Px(66.0),
        }
    }

    const fn style(self) -> TypeStyle {
        match self {
            Self::Name => TypeStyle::BodySmStrong,
            Self::Ours => TypeStyle::BodySm,
            Self::AtWork | Self::Made => TypeStyle::ReadoutXs,
        }
    }

    const fn heading(self) -> &'static str {
        match self {
            Self::Name => "Where",
            Self::AtWork => "At work",
            Self::Ours => "With us",
            Self::Made => "Profit",
        }
    }
}

/// What a text of the page tells.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Says {
    Name,
    Price,
    Moved,
    Figure(Figure),
    Story,
    Cause(usize),
    Change,
    Cell(usize, Field),
    AboutThePlaces,
    /// Which workplaces of how many the list shows.
    Lines,
    CallAt,
    Facts,
    Ask(usize, AskColumn),
    /// Whose hour a line of the comparison is of, and what it makes the owner.
    Beside(usize),
    Makes(usize),
}

/// The part of the list of workplaces that shows.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct List {
    first: usize,
    room: usize,
}

#[derive(Component)]
struct Page;

/// A row of the list, by its place on it.
#[derive(Component, Clone, Copy)]
struct Row(usize);

/// A row that says what one ask brings.
#[derive(Component, Clone, Copy)]
struct AskRow(usize);

/// The key that drafts a call for this many steps of pay.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct Drafts(u16);

/// A part of the page that shows only while there is something for it to say.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Appears {
    /// The list of workplaces is longer than its room.
    MorePlaces,
    /// A call at a workplace of the company has a forecast.
    AForecast,
    /// Nobody at the company is with us, so the way goes by the places where we may organize.
    NobodyThere,
    /// The list of workplaces leaves room to set the company beside the others of its trade.
    Beside,
}

impl Appears {
    fn now(self, shown: &Shown, can_call_elsewhere: bool) -> bool {
        match self {
            Self::MorePlaces => shown.places.len() > shown.list.room,
            Self::AForecast => shown.call.is_some_and(|call| !call.asks.is_empty()),
            Self::NobodyThere => shown.call.is_none() && can_call_elsewhere,
            Self::Beside => !shown.beside.is_empty(),
        }
    }
}

/// The inked part of a bar of a cause: down on the left of the middle, up on the right.
#[derive(Component, Clone, Copy)]
struct Length {
    cause: usize,
    up: bool,
}

/// The plate of the list of workplaces. It takes the whole column, or no more than its lines need.
#[derive(Component)]
struct PlacesPlate;

/// A line that sets what an hour makes one owner beside another, by its place, and the inked part of its bar.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct BesideLine(usize);
#[derive(Component, Clone, Copy)]
struct BesideBar(usize);

/// The frame of the price's chart.
#[derive(Component)]
struct Chart;

/// What the page shows, worked out once for all its parts.
struct Shown<'a> {
    sources: Sources<'a>,
    places: Vec<Workplace>,
    call: Option<&'a CallThere>,
    /// What an hour makes the owners, where the list leaves room for it.
    beside: Vec<AnHour>,
    list: List,
}

/// How many lines of the comparison fit under a list of `places` workplaces in a column with room for `room` of them.
fn beside_in(room: usize, places: usize) -> usize {
    let left = room.saturating_sub(places.max(1));
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small count of lines, clamped first"
    )]
    let lines = ((left as f32 * ROW - AROUND_BESIDE) / BESIDE).clamp(0.0, 40.0) as usize;
    if lines < FEWEST_BESIDE {
        0
    } else {
        lines.min(MOST_BESIDE)
    }
}

impl<'a> Shown<'a> {
    fn new(sources: Sources<'a>, list: List) -> Self {
        let places = sources.workplaces();
        let call = sources.call(&places);
        let beside = match beside_in(list.room, places.len()) {
            0 => Vec::new(),
            lines => sources.an_hour(lines),
        };
        Self {
            sources,
            places,
            call,
            beside,
            list,
        }
    }

    fn row(&self, row: usize) -> Option<&Workplace> {
        (row < self.list.room)
            .then(|| self.places.get(self.list.first + row))
            .flatten()
    }

    fn cell(&self, row: usize, column: Field) -> (String, ColorToken) {
        let Some(place) = self.row(row) else {
            return (String::new(), ColorToken::Ink);
        };
        let faint = |words: &str| (words.to_owned(), ColorToken::InkFaint);
        match column {
            Field::Name => (place.name.clone(), ColorToken::Ink),
            Field::AtWork => place.at_work.map_or_else(
                || faint("not known"),
                |people| {
                    let people = human_numbers::grouped(u128::from(people));
                    (people, ColorToken::Ink)
                },
            ),
            Field::Ours => (place.ours.clone(), ColorToken::InkMuted),
            Field::Made => place
                .profit
                .map_or_else(|| faint("not known"), signed_plain),
        }
    }

    fn say(&self, says: Says) -> (String, ColorToken) {
        let Some(line) = self.sources.line else {
            return match says {
                Says::Name => ("No company is picked".to_owned(), ColorToken::Ink),
                _ => (String::new(), ColorToken::Ink),
            };
        };
        match says {
            Says::Name => (words::name(line), ColorToken::Ink),
            Says::Price | Says::Change | Says::Cause(_) if line.price == 0 => {
                (String::new(), ColorToken::Ink)
            }
            Says::Story if line.price == 0 => (words::NO_PRICE_YET.to_owned(), ColorToken::Ink),
            Says::Price => (words::dollars(line.price), ColorToken::Gold),
            Says::Moved => {
                let moved = Moved::of(line);
                (moved.words, moved.ink)
            }
            Says::Figure(figure) => (figure.of(line), ColorToken::Ink),
            Says::Story => (words::story(line, self.sources.atlas), ColorToken::Ink),
            Says::Cause(at) => CAUSES.get(at).map_or_else(
                || (String::new(), ColorToken::Ink),
                |cause| company::signed(cause.moved(line).0),
            ),
            Says::Change => company::change(line),
            Says::Cell(row, column) => self.cell(row, column),
            Says::AboutThePlaces => (
                self.sources.about_the_places(&self.places),
                ColorToken::InkMuted,
            ),
            Says::Lines => {
                let last = (self.list.first + self.list.room).min(self.places.len());
                (
                    format!("{} to {last} of {}", self.list.first + 1, self.places.len()),
                    ColorToken::InkMuted,
                )
            }
            Says::CallAt => (
                self.call.map(|call| call.name.clone()).unwrap_or_default(),
                ColorToken::Ink,
            ),
            Says::Facts => (self.sources.facts(self.call), ColorToken::Ink),
            Says::Ask(row, column) => self
                .call
                .and_then(|call| call.asks.get(row))
                .map_or_else(|| (String::new(), ColorToken::Ink), |ask| column.says(*ask)),
            Says::Beside(at) => self.beside.get(at).map_or_else(
                || (String::new(), ColorToken::Ink),
                |line| (line.name.clone(), line.ink()),
            ),
            Says::Makes(at) => self.beside.get(at).map_or_else(
                || (String::new(), ColorToken::Ink),
                |line| match line.profit {
                    Some(profit) if profit < 0 => {
                        (human_numbers::money(profit), ColorToken::CrimsonInk)
                    }
                    Some(profit) => (human_numbers::money(profit), line.ink()),
                    None => ("no crew".to_owned(), ColorToken::InkFaint),
                },
            ),
        }
    }
}

impl AnHour {
    const fn ink(&self) -> ColorToken {
        match (self.here, self.company) {
            (true, _) => ColorToken::Gold,
            (false, Some(_)) => ColorToken::Ink,
            (false, None) => ColorToken::InkMuted,
        }
    }
}

/// What a workplace made or lost, a loss in red.
fn signed_plain(profit: i128) -> (String, ColorToken) {
    let ink = if profit < 0 {
        ColorToken::CrimsonInk
    } else {
        ColorToken::Ink
    };
    (words::dollars(profit), ink)
}

/// The parts of this page.
impl Hand<'_, '_, '_> {
    fn company_head(&mut self, page: Entity) {
        // A name that takes two lines makes the head higher, so its price still shows under it.
        let mut place = lay_out::high(lay_out::rank(SPACE_24), HEAD);
        place.min_height = place.height;
        place.height = Val::Auto;
        let head = self.place(page, place);
        let name = self.place(head, lay_out::filling(lay_out::file(SPACE_4)));
        self.says(name, TypeStyle::CardHeading, Says::Name);
        let line = self.place(name, lay_out::rank(SPACE_12));
        self.says(line, TypeStyle::Readout, Says::Price);
        self.says(line, TypeStyle::BodyStrong, Says::Moved);
        for figure in Figure::ALL {
            self.figure(head, figure.label(), Says::Figure(figure));
        }
        let back = key::key(
            self.commands,
            self.theme,
            self.fonts,
            KeyKind::Chrome,
            "Every company",
        );
        self.commands
            .entity(back)
            .insert(ChildOf(head))
            .observe(leave);
    }

    fn cause(&mut self, under: Entity, at: usize, cause: &Cause) {
        let line = self.place(under, lay_out::rank(SPACE_8));
        let place = self.place(line, lay_out::wide(lay_out::rank(0.0), 136.0));
        self.words(place, TypeStyle::Caption, ColorToken::InkMuted, cause.name);
        let bars = self.place(line, lay_out::filling(lay_out::rank(1.0)));
        for up in [false, true] {
            let ink = if up {
                ColorToken::Gold
            } else {
                ColorToken::Crimson
            };
            let bar = columns::bar(self.commands, self.theme, ink);
            self.commands
                .entity(bar.inked)
                .insert(Length { cause: at, up });
            self.commands
                .entity(bar.root)
                .insert(ChildOf(bars))
                .entry::<Node>()
                .and_modify(move |mut node| {
                    if !up {
                        node.justify_content = JustifyContent::FlexEnd;
                    }
                });
        }
        let place = self.place(line, lay_out::wide(lay_out::rank(0.0), 76.0));
        self.says(place, TypeStyle::ReadoutXs, Says::Cause(at));
    }

    fn why(&mut self, under: Entity) {
        let body = self.plate(under, "What moved its price");
        let body = self.place(body, lay_out::filling(lay_out::file(SPACE_8)));
        self.says(body, TypeStyle::BodySm, Says::Story);
        let causes = self.place(body, lay_out::file(SPACE_4));
        for (at, cause) in CAUSES.iter().enumerate() {
            self.cause(causes, at, cause);
        }
        let sum = self.place(body, lay_out::rank(SPACE_8));
        self.words(
            sum,
            TypeStyle::BodySmStrong,
            ColorToken::Ink,
            "Together, the change:",
        );
        self.says(sum, TypeStyle::BodySmStrong, Says::Change);
        self.words(
            body,
            TypeStyle::Caption,
            ColorToken::InkFaint,
            "What its shares cost, period by period",
        );
        self.commands
            .spawn((lay_out::filling(lay_out::rank(0.0)), Chart, ChildOf(body)));
    }

    /// What an hour of work makes the owner here, beside the market, the trade and the other companies of it.
    fn beside(&mut self, under: Entity) {
        let body = self.plate(under, "What an hour of work makes the owner");
        let lines = self.place(body, lay_out::file(0.0));
        for at in 0..MOST_BESIDE {
            let line = self.place(lines, lay_out::high(lay_out::rank(SPACE_8), BESIDE));
            self.commands.entity(line).insert(BesideLine(at));
            let place = self.place(line, lay_out::wide(lay_out::rank(0.0), 220.0));
            let name = self.says(place, TypeStyle::BodySm, Says::Beside(at));
            // The market and the trade come first, and no press opens many companies at once.
            if at >= 2 {
                self.commands
                    .entity(name)
                    .insert((
                        BesideLine(at),
                        link::link(ColorToken::Ink, ColorToken::Gold),
                    ))
                    .observe(open_beside);
            }
            let place = self.place(line, lay_out::filling(lay_out::rank(0.0)));
            let bar = columns::bar(self.commands, self.theme, ColorToken::Chrome3);
            self.commands.entity(bar.inked).insert(BesideBar(at));
            self.commands.entity(bar.root).insert(ChildOf(place));
            let place = self.place(line, lay_out::wide(lay_out::rank(0.0), 64.0));
            self.says(place, TypeStyle::ReadoutXs, Says::Makes(at));
        }
    }

    fn places(&mut self, under: Entity) {
        let body = self.plate(under, "Where its people work");
        self.says(body, TypeStyle::BodySm, Says::AboutThePlaces);
        let rows = self.place(body, lay_out::filling(lay_out::file(0.0)));
        let heading = Field::ALL.map(|column| TableCell {
            room: column.room(),
            style: TypeStyle::Caption,
            ink: ColorToken::InkFaint,
            words: column.heading(),
        });
        let heading =
            table_row::table_heading(self.commands, self.theme, self.fonts, HEADING, &heading);
        self.commands.entity(heading.root).insert(ChildOf(rows));
        let empty = Field::ALL.map(|column| TableCell {
            room: column.room(),
            style: column.style(),
            ink: ColorToken::Ink,
            words: "",
        });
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
        let next = key::key(
            self.commands,
            self.theme,
            self.fonts,
            KeyKind::Plain,
            "Next workplaces",
        );
        self.commands
            .entity(next)
            .insert((Appears::MorePlaces, ChildOf(foot)))
            .observe(turn);
        let lines = self.says(foot, TypeStyle::Caption, Says::Lines);
        self.commands.entity(lines).insert(Appears::MorePlaces);
    }

    fn call(&mut self, under: Entity) {
        let body = self.plate(under, "A strike there");
        let body = self.place(body, lay_out::filling(lay_out::file(SPACE_8)));
        self.says(body, TypeStyle::CardHeading, Says::CallAt);
        self.says(body, TypeStyle::BodySm, Says::Facts);
        let table = self.place(body, lay_out::file(0.0));
        let room = |column| match column {
            AskColumn::Raise => CellRoom::Px(52.0),
            AskColumn::Out => CellRoom::Px(72.0),
            AskColumn::Costs => CellRoom::Rest,
            AskColumn::End => CellRoom::Px(124.0),
        };
        let heading = AskColumn::ALL.map(|column| TableCell {
            room: room(column),
            style: TypeStyle::Caption,
            ink: ColorToken::InkFaint,
            words: column.heading(),
        });
        let heading =
            table_row::table_heading(self.commands, self.theme, self.fonts, HEADING, &heading);
        self.commands
            .entity(heading.root)
            .insert((AskRow(0), ChildOf(table)));
        for row in 0..ASKS {
            let empty = AskColumn::ALL.map(|column| TableCell {
                room: room(column),
                style: if column == AskColumn::Raise {
                    TypeStyle::ReadoutXs
                } else {
                    TypeStyle::BodySm
                },
                ink: ColorToken::Ink,
                words: "",
            });
            let slots =
                table_row::table_heading(self.commands, self.theme, self.fonts, ASK, &empty);
            for (cell, column) in slots.cells.iter().zip(AskColumn::ALL) {
                self.commands.entity(*cell).insert(Says::Ask(row, column));
            }
            self.commands
                .entity(slots.root)
                .insert((AskRow(row), ChildOf(table)));
        }
        let keys = self.place(body, lay_out::wrapping(lay_out::rank(SPACE_8), SPACE_8));
        for steps in 1..=8_u16 {
            let label = format!("Ask {}", crate::organizer::asked_percent(steps));
            let key = key::key(
                self.commands,
                self.theme,
                self.fonts,
                KeyKind::Plain,
                &label,
            );
            self.commands
                .entity(key)
                .insert((Drafts(steps), ChildOf(keys)))
                .observe(draft);
        }
        let first = key::key(
            self.commands,
            self.theme,
            self.fonts,
            KeyKind::Plain,
            "Where to organize",
        );
        self.commands
            .entity(first)
            .insert((Appears::NobodyThere, ChildOf(keys)))
            .observe(organize);
        let note = self.words(
            body,
            TypeStyle::Caption,
            ColorToken::InkFaint,
            "The owner gives way once the strike has cost as much as a year of the raise. The forecast is the game's own, and no promise. A press puts the call in your plan, where you look it over.",
        );
        self.commands.entity(note).insert(Appears::AForecast);
    }
}

fn open(mut commands: Commands, theme: Res<Theme>, fonts: Res<InterfaceFonts>) {
    let root = commands
        .spawn((
            Page,
            classes::overlay(SurfaceId::Market, MarketPlate::Company),
            TabGroup::new(12),
        ))
        .id();
    commands.insert_resource(List::default());
    let mut hand = Hand {
        commands: &mut commands,
        theme: &theme,
        fonts: &fonts,
    };
    hand.ground(MarketPlate::Company);
    let mut whole = lay_out::backdrop(0.0);
    whole.flex_direction = FlexDirection::Column;
    whole.row_gap = px(SPACE_8);
    let page = hand.place(root, whole);
    hand.company_head(page);
    let across = hand.place(
        page,
        lay_out::filling(lay_out::stretched(lay_out::rank(SPACE_16))),
    );
    let why = hand.place(across, lay_out::wide(lay_out::file(0.0), WHY));
    hand.why(why);
    let middle = hand.place(across, lay_out::filling(lay_out::file(SPACE_16)));
    let places = hand.place(middle, lay_out::filling(lay_out::file(0.0)));
    hand.commands.entity(places).insert(PlacesPlate);
    hand.places(places);
    let beside = hand.place(middle, lay_out::filling(lay_out::file(0.0)));
    hand.commands.entity(beside).insert(Appears::Beside);
    hand.beside(beside);
    let call = hand.place(across, lay_out::wide(lay_out::file(0.0), CALL));
    hand.call(call);
}

/// All that the page reads.
#[derive(SystemParam)]
struct Readings<'w> {
    current: Res<'w, Current>,
    selection: Res<'w, Selection>,
    owner: Res<'w, Owner>,
    session: Option<Res<'w, ObserverSession>>,
    frame: Option<Res<'w, ObserverFrame>>,
    organizer: Option<Res<'w, OrganizerClient>>,
    atlas: Option<Res<'w, CountyAtlas>>,
    position: Navigation<'w>,
}

impl Readings<'_> {
    fn calls(&self) -> Vec<CallThere> {
        self.organizer
            .as_deref()
            .zip(self.session.as_deref())
            .map(|(client, session)| call_there::calls(client, session))
            .unwrap_or_default()
    }

    fn sources<'a>(&'a self, calls: &'a [CallThere]) -> Sources<'a> {
        let ours = self
            .organizer
            .as_deref()
            .zip(self.session.as_deref())
            .and_then(|(client, session)| OurCounty::of(client, session));
        let full = self.position.perspective() == Perspective::FullObserver;
        let kind = glance::line(&self.owner, ours, &self.selection);
        let reading = self.current.reading().map(|(_, reading)| reading);
        let snapshot = self.frame.as_deref().and_then(|frame| frame.0.as_ref());
        Sources {
            line: reading
                .zip(kind)
                .and_then(|(reading, kind)| reading.lines.iter().find(|line| line.kind == kind)),
            owner: &self.owner,
            snapshot: snapshot.filter(|_| full),
            full,
            ours,
            calls,
            selection: &self.selection,
            atlas: self.atlas.as_deref(),
            market: reading,
        }
    }

    fn changed(&self) -> bool {
        self.current.is_changed()
            || self.selection.is_changed()
            || self.owner.is_changed()
            || self
                .organizer
                .as_ref()
                .is_some_and(DetectChanges::is_changed)
            || self.session.as_ref().is_some_and(DetectChanges::is_changed)
            || self.frame.as_ref().is_some_and(DetectChanges::is_changed)
    }
}

fn leave(_: On<Activate>, mut intents: MessageWriter<Navigate>) {
    intents.write(Navigate::ShowEveryCompany);
}

/// Picks the workplace of the pressed row. Its company stays the one that shows, for it holds the workplace.
fn press_row(
    event: On<Activate>,
    rows: Query<&Row>,
    list: Res<List>,
    mut sources: ParamSet<(Readings, ResMut<Selection>)>,
) {
    let picked = {
        let readings = sources.p0();
        let calls = readings.calls();
        let shown = Shown::new(readings.sources(&calls), *list);
        rows.get(event.entity)
            .ok()
            .and_then(|row| shown.row(row.0))
            .map(|place| (dossier::hex_bytes(place.site), place.county))
    };
    if let Some((site, county)) = picked {
        sources.p1().pick(Thing::Site(site), county);
    }
}

/// Opens the company that a line of the comparison is of.
fn open_beside(
    event: On<Activate>,
    lines: Query<&BesideLine>,
    list: Res<List>,
    readings: Readings,
    mut market: MessageWriter<MarketCommand>,
) {
    let calls = readings.calls();
    let shown = Shown::new(readings.sources(&calls), *list);
    let line = lines.get(event.entity).ok();
    let company = line.and_then(|line| shown.beside.get(line.0)?.company);
    if company.is_some() && readings.position.world_takes_input() {
        market.write(MarketCommand::Open(company));
    }
}

fn turn(_: On<Activate>, readings: Readings, mut list: ResMut<List>) {
    let calls = readings.calls();
    let places = readings.sources(&calls).workplaces().len();
    list.first += list.room;
    if list.first >= places {
        list.first = 0;
    }
}

fn draft(
    event: On<Activate>,
    keys: Query<&Drafts>,
    readings: Readings,
    mut actions: MessageWriter<OrganizerAction>,
) {
    let calls = readings.calls();
    let sources = readings.sources(&calls);
    let (Ok(Drafts(steps)), Some(call)) =
        (keys.get(event.entity), sources.call(&sources.workplaces()))
    else {
        return;
    };
    if call
        .offers
        .iter()
        .any(|offer| offer.steps == *steps && offer.available)
    {
        call.draft(*steps, &mut actions);
    }
}

fn organize(_: On<Activate>, mut actions: MessageWriter<OrganizerAction>) {
    actions.write_batch([
        OrganizerAction::Open,
        OrganizerAction::Inspect(OrganizerInspector::OrganizeSites),
    ]);
}

/// How many workplaces a page this high has room for.
fn rows_in(height: f32) -> usize {
    let room = ((height - HEAD - SPACE_8 - AROUND_THE_LIST) / ROW).floor();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to a small count first"
    )]
    let rows = room.clamp(1.0, 20.0) as usize;
    rows.min(MOST_ROWS)
}

/// Keeps the page on the scene's rectangle, and the list as long as it has room for.
fn fit(
    (viewport, scale): (Res<ObserverViewport>, Option<Res<UiScale>>),
    mut pages: Query<&mut Node, With<Page>>,
    mut list: ResMut<List>,
) {
    let (Some(bounds), Ok(mut page)) = (viewport.0, pages.single_mut()) else {
        return;
    };
    let scale = scale.map_or(1.0, |scale| scale.0);
    let size = bounds.size() / scale;
    classes::set_box(&mut page, bounds.min / scale, Some(size));
    let room = rows_in(size.y);
    if list.room != room {
        list.room = room;
    }
}

fn show(node: &mut Mut<Node>, shows: bool) {
    let next = if shows { Display::Flex } else { Display::None };
    if node.display != next {
        node.display = next;
    }
}

type Keys<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Drafts,
        &'static mut Node,
        Has<InteractionDisabled>,
    ),
    (
        Without<Row>,
        Without<AskRow>,
        Without<Length>,
        Without<Appears>,
    ),
>;

type Bars<'w, 's> =
    Query<'w, 's, (&'static Length, &'static mut Node), (Without<Row>, Without<AskRow>)>;

type Parts<'w, 's> = Query<
    'w,
    's,
    (&'static Appears, &'static mut Node),
    (Without<Row>, Without<AskRow>, Without<Length>),
>;

/// Writes what every part of the page tells.
fn write(
    (readings, list, opened): (Readings, Res<List>, Query<(), Added<Page>>),
    mut texts: Query<(&Says, &mut Text, &mut ThemedText)>,
    mut rows: Query<(Entity, &Row, &mut Node, Has<RowChosen>), Without<AskRow>>,
    mut asks: Query<(&AskRow, &mut Node), Without<Row>>,
    (mut bars, mut keys, mut parts): (Bars, Keys, Parts),
    mut commands: Commands,
) {
    if opened.is_empty() && !readings.changed() && !list.is_changed() {
        return;
    }
    let calls = readings.calls();
    let shown = Shown::new(readings.sources(&calls), *list);
    for (says, mut words, mut ink) in &mut texts {
        let (next, token) = shown.say(*says);
        words.set_if_neq(Text::new(next));
        ink.set_if_neq(ThemedText(token));
    }
    for (entity, row, mut node, lit) in &mut rows {
        let place = shown.row(row.0);
        show(&mut node, place.is_some());
        let light = place.is_some_and(|place| {
            shown
                .sources
                .selection
                .is_site(&dossier::hex_bytes(place.site))
        });
        if light && !lit {
            commands.entity(entity).insert(RowChosen);
        } else if lit && !light {
            commands.entity(entity).remove::<RowChosen>();
        }
    }
    let told = shown.call.map_or(0, |call| call.asks.len());
    for (row, mut node) in &mut asks {
        show(&mut node, row.0 < told);
    }
    for (length, mut node) in &mut bars {
        let part = shown.sources.line.map_or(0.0, |line| {
            let (moved, farthest) = CAUSES[length.cause].moved(line);
            let own = if length.up { moved } else { -moved };
            hand::part_of(own, farthest)
        });
        hand::ink_to(&mut node, part);
    }
    for (part, mut node) in &mut parts {
        show(&mut node, part.now(&shown, !calls.is_empty()));
    }
    for (entity, drafts, mut node, shut) in &mut keys {
        let offers = shown.call.map(|call| call.offers.as_slice());
        let mut offers = offers.unwrap_or_default().iter();
        let offer = offers.find(|offer| offer.steps == drafts.0);
        let open = offer.is_some_and(|offer| offer.available);
        show(&mut node, offer.is_some());
        if offer.is_some() && !open && !shut {
            commands.entity(entity).insert(InteractionDisabled);
        } else if shut && open {
            commands.entity(entity).remove::<InteractionDisabled>();
        }
    }
}

/// The parts of the comparison that grow and shrink: its lines, their bars, and the plate over it.
type BesideParts<'w, 's> = (
    Query<'w, 's, (&'static BesideLine, &'static mut Node)>,
    Query<'w, 's, (&'static BesideBar, &'static mut Node), Without<BesideLine>>,
    Query<'w, 's, &'static mut Node, (With<PlacesPlate>, Without<BesideLine>, Without<BesideBar>)>,
);

/// Sizes the comparison, and gives the list of workplaces no more of the column than its lines need while it shows.
fn size_beside(
    (readings, list, opened): (Readings, Res<List>, Query<(), Added<Page>>),
    (mut lines, mut bars, mut plates): BesideParts,
) {
    if opened.is_empty() && !readings.changed() && !list.is_changed() {
        return;
    }
    let calls = readings.calls();
    let shown = Shown::new(readings.sources(&calls), *list);
    for (line, mut node) in &mut lines {
        show(&mut node, line.0 < shown.beside.len());
    }
    let most = shown.beside.iter().filter_map(|line| line.profit).max();
    for (bar, mut node) in &mut bars {
        let profit = shown.beside.get(bar.0).and_then(|line| line.profit);
        hand::ink_to(
            &mut node,
            hand::part_of(profit.unwrap_or(0), most.unwrap_or(0)),
        );
    }
    for mut node in &mut plates {
        #[expect(clippy::cast_precision_loss, reason = "a small count of lines")]
        let lines = shown.places.len().max(1) as f32;
        let next = if shown.beside.is_empty() {
            (1.0, Val::Auto)
        } else {
            (0.0, px(AROUND_THE_LIST + ROW * lines))
        };
        if (node.flex_grow, node.min_height) != next {
            (node.flex_grow, node.min_height) = next;
        }
    }
}

/// Draws the price's chart again when its closes change.
fn draw(
    (readings, past): (Readings, Res<Past>),
    theme: Res<Theme>,
    frames: Query<(Entity, Ref<Chart>, Option<&Children>)>,
    mut commands: Commands,
) {
    for (frame, chart, held) in &frames {
        if !(readings.changed() || past.is_changed() || chart.is_added()) {
            continue;
        }
        let figure = readings
            .sources(&[])
            .line
            .and_then(|line| past.prices(line.kind))
            .map(|prices| hand::closes(prices.iter().map(|(_, price)| *price), ColorToken::Chrome3))
            .unwrap_or_default();
        hand::draw(&mut commands, *theme, frame, held, &figure);
    }
}

fn is_open(position: Navigation) -> bool {
    position.market_plate() == Some(MarketPlate::Company)
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Selection>()
        .init_resource::<List>()
        .init_resource::<Owner>()
        .init_resource::<ObserverViewport>()
        .add_message::<OrganizerAction>()
        .add_message::<MarketCommand>()
        .add_systems(OnEnter(MarketPlate::Company), open)
        .add_systems(
            Update,
            (fit, write, size_beside, draw)
                .chain()
                .in_set(ObserverSet::Paint)
                .run_if(is_open),
        );
}

#[cfg(test)]
mod tests {
    use babylon_persistence::money_journal::{CompanyPlant, ShareLineKind};
    use bevy::ui_widgets::Button;

    use super::super::words::support;
    use super::super::MarketPlugin;
    use super::*;
    use crate::classes::support as base;
    use crate::glance::Company;
    use crate::navigation::{support as navigation, NavigationSnapshot as At, Place};

    const COAL: ShareLineKind = ShareLineKind::Company([2; 32]);

    fn plant(site: u8, place: &str) -> CompanyPlant {
        CompanyPlant {
            site_id: [site; 32],
            place: place.parse().expect("a place"),
            sales: 0,
            profit: 3_000_000_000_000,
            books: 0,
            price: 0,
        }
    }

    /// The page of Coal in the full view, which has two workplaces.
    fn app() -> App {
        let mut app = base::app();
        app.add_plugins(MarketPlugin);
        app.update();
        navigation::put_at(&mut app, At::in_game_at(Place::MARKET));
        app.insert_resource(ObserverViewport(Some(Rect::new(
            16.0, 132.0, 1350.0, 704.0,
        ))));
        app.insert_resource(Current::of(4, Ok(support::market())));
        app.insert_resource(Owner::of_company(Company {
            line: COAL,
            plants: vec![plant(7, "county:26163"), plant(8, "county:17031")],
            owners: Vec::new(),
        }));
        app.world_mut()
            .resource_mut::<Selection>()
            .pick_company(Some(COAL));
        navigation::navigate(&mut app, Navigate::ShowCompany);
        app.update();
        app.update();
        app
    }

    fn texts(app: &mut App) -> Vec<String> {
        let mut all = app.world_mut().query::<&Text>();
        all.iter(app.world()).map(|text| text.0.clone()).collect()
    }

    fn row(app: &mut App, at: usize) -> Entity {
        let mut rows = app.world_mut().query::<(Entity, &Row)>();
        let found = rows.iter(app.world()).find(|(_, row)| row.0 == at);
        found.expect("a row of the list").0
    }

    #[test]
    fn a_company_shows_its_price_its_workplaces_and_that_nobody_there_is_with_us() {
        let mut app = app();
        let texts = texts(&mut app);
        for words in [
            "Coal · National 1",
            "$190bn",
            "$1,220",
            "There's nowhere to put a call this period.",
        ] {
            assert!(texts.iter().any(|text| text == words), "{words}: {texts:?}");
        }
        assert!(texts
            .iter()
            .any(|text| text.contains("withheld 61,000 of its 410,000 hours")));
    }

    #[test]
    fn a_press_on_a_workplace_picks_it_and_the_company_stays() {
        let mut app = app();
        let first = row(&mut app, 0);
        app.world_mut().trigger(Activate { entity: first });
        app.update();
        let picked = app.world().resource::<Selection>();
        assert!(picked.is_site(&"07".repeat(32)) || picked.is_site(&"08".repeat(32)));
        assert_eq!(picked.company(), Some(COAL));
        assert!(app.world().entity(first).contains::<RowChosen>());
        assert!(texts(&mut app).contains(&"Coal · National 1".to_owned()));
        assert_eq!(navigation::position(&app), At::in_game_at(Place::MARKET));
    }

    #[test]
    fn the_buttons_stay_the_same_ones_while_the_company_changes_and_leave_with_the_page() {
        let mut app = app();
        let buttons = |app: &mut App| {
            let mut all = app.world_mut().query_filtered::<Entity, With<Button>>();
            let mut found: Vec<Entity> = all.iter(app.world()).collect();
            found.sort();
            found
        };
        let first = buttons(&mut app);
        app.insert_resource(Owner::default());
        app.world_mut()
            .resource_mut::<Selection>()
            .pick_company(Some(ShareLineKind::Company([1; 32])));
        app.update();
        assert_eq!(buttons(&mut app), first);
        assert!(texts(&mut app).contains(&"Bread · National 1".to_owned()));
        navigation::navigate(&mut app, Navigate::ShowEveryCompany);
        app.update();
        let mut pages = app.world_mut().query_filtered::<(), With<Page>>();
        assert_eq!(pages.iter(app.world()).count(), 0);
        assert!(
            texts(&mut app).contains(&"9,660".to_owned()),
            "every company"
        );
    }

    #[test]
    fn a_part_shows_only_when_it_says_something() {
        let mut app = app();
        let shown = |app: &mut App| {
            let mut parts = app.world_mut().query::<(&Appears, &Node)>();
            let parts = parts.iter(app.world());
            parts
                .filter(|(_, node)| node.display != Display::None)
                .map(|(part, _)| *part)
                .collect::<Vec<_>>()
        };
        // Two workplaces fit, with room under them, and no game is played in which a call could be put anywhere.
        assert_eq!(shown(&mut app), [Appears::Beside]);
        let said = texts(&mut app);
        for name in ["The whole market", "All of coal"] {
            assert!(said.contains(&name.to_owned()), "{name} in {said:?}");
        }
        app.insert_resource(Owner::of_company(Company {
            line: COAL,
            plants: (1..=30).map(|site| plant(site, "county:26163")).collect(),
            owners: Vec::new(),
        }));
        app.update();
        assert_eq!(shown(&mut app), [Appears::MorePlaces; 2]);
        let last = rows_in(572.0);
        assert!(texts(&mut app).contains(&format!("1 to {last} of 30")));
    }

    #[test]
    fn the_list_has_room_for_its_rows_on_the_smallest_window() {
        assert_eq!(rows_in(572.0), 10);
        assert_eq!(rows_in(10.0), 1);
        assert_eq!(rows_in(5_000.0), MOST_ROWS);
    }

    #[test]
    fn the_comparison_takes_only_the_room_that_the_list_leaves() {
        assert_eq!(beside_in(10, 2), 6);
        assert_eq!(
            beside_in(10, 0),
            beside_in(10, 1),
            "an empty list keeps a line"
        );
        assert_eq!(beside_in(10, 4), 0, "too few lines are none");
        assert_eq!(beside_in(10, 30), 0);
        assert_eq!(beside_in(MOST_ROWS, 1), MOST_BESIDE);
    }
}
