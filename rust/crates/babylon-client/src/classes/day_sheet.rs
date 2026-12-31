//! The sheet of everybody's hours (ADR573): one bar of 672 hours for each place, and a thin one for what its pay buys
//! back. `super::day` says what each row holds, and `super::day_words` says one of them in words. A press on a name goes
//! there: up, down, or to a household group or a region abroad, which is then picked on every other screen.

use babylon_interface::kit::{card_table as lay_out, link};
use babylon_interface::theme::{
    text, ColorToken, InterfaceFonts, Theme, TypeStyle, SPACE_2, SPACE_4, SPACE_8,
};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::geography::CountyGeoid;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use super::day::{self, AllParts, Level, Row, Sheet, Sources, Whose, SHARES};
use super::day_words::{self, Reached, RowOf, Says};
use super::homes::{self, Homes};
use super::labels;
use super::members_band;
use super::wells::StandingModel;
use crate::atlas::CountyAtlas;
use crate::class_graph::read::{self, ClassGraphReading};
use crate::decision_surface::SurfaceId;
use crate::glance::named::{self, Names};
use crate::human_numbers;
use crate::navigation::{ClassesPlate, Navigation};
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverViewport;
use crate::selection::{Selection, Thing};

const TURN_LABEL: &str = "What ties it to others [G]";
/// What the key to the inks leaves at its right for that button.
const TURN_ROOM: f32 = 256.0;
const TITLE: &str = "How everybody spends the 672 hours of a turn";
/// What stands over the homes where nobody was paid as the game began.
const BEGAN_UNPAID: &str = "Homes that began the game with nobody paid";
/// The heights of the two bars of a row, and the width of the column of the names.
const BAR: f32 = 15.0;
const THIN: f32 = 4.0;
const NAMES: f32 = 250.0;
/// How far the sheet stands in from the marks on the plate's frame.
const CLEAR_OF_THE_FRAME: f32 = 14.0;
/// How far a part of the last place stands in from its edge.
const PART_IN: f32 = 24.0;

/// The root of the words and the bars of this side of the plate.
#[derive(Component)]
struct DayOverlay;

/// The sheet that shows, as it was drawn.
#[derive(Component, Default)]
struct Shown(Option<Result<(Sheet, bool), String>>);

/// A child of the overlay that leaves when the overlay shows something else.
#[derive(Component)]
struct OverlayPart;

/// The page of the rows, which scrolls.
#[derive(Component)]
struct Page;

/// The bar of a row, by the row's place on the sheet.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HoursBar(pub(super) usize);

/// Where a press on a name goes.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Goes {
    /// A level over the county, up or down from here.
    Level(Level),
    /// The county, where the player then stands.
    To(CountyGeoid),
    /// Every part, in place of the sum of the small ones.
    All,
}

/// The column that holds the sheet, and under it what the player asks of its members.
#[derive(Component)]
pub(super) struct Column;

fn open(mut commands: Commands, theme: Res<Theme>, fonts: Res<InterfaceFonts>) {
    let mut column = lay_out::stretched(lay_out::headed(
        lay_out::file(SPACE_4),
        labels::PLATE_MARGIN,
    ));
    column.left = px(labels::PLATE_MARGIN + CLEAR_OF_THE_FRAME);
    column.right = px(labels::PLATE_MARGIN);
    column.bottom = px(labels::PLATE_MARGIN);
    let sheet = commands
        .spawn((
            DayOverlay,
            Shown::default(),
            labels::overlay(SurfaceId::ClassHypergraph, ClassesPlate::Day),
        ))
        .id();
    let column = commands
        .spawn((Column, column, Pickable::IGNORE, ChildOf(sheet)))
        .id();
    day_words::lay(&mut commands, column, (&theme, &fonts));
}

/// What the sheet is made of.
#[derive(SystemParam)]
struct Made<'w> {
    reading: Res<'w, ClassGraphReading>,
    model: Res<'w, StandingModel>,
    atlas: Option<Res<'w, CountyAtlas>>,
    selection: Res<'w, Selection>,
    level: Res<'w, Level>,
    all: Res<'w, AllParts>,
    homes: Res<'w, Homes>,
}

impl Made<'_> {
    fn changed(&self) -> bool {
        self.reading.is_changed()
            || self.model.is_changed()
            || self.selection.is_changed()
            || self.level.is_changed()
            || self.all.is_changed()
            || self.homes.is_changed()
    }

    /// The sheet and whether all the parts of its last place show, or the words that stand in its place.
    fn sheet(&self) -> Result<(Sheet, bool), String> {
        let read = self.reading.key().map(|key| key.county);
        let (Some(topology), Some(read)) = (self.reading.topology(), read) else {
            let words = self.reading.words();
            return Err(words.unwrap_or_else(|| "Reading everybody's hours…".to_owned()));
        };
        let sources = Sources {
            topology,
            standing: self.model.standing(),
            atlas: self.atlas.as_deref(),
            county: self.selection.place(),
            read,
            homes: &self.homes,
            picked: self.selection.thing(),
        };
        let sheet = sources.sheet(*self.level, self.all.0);
        sheet
            .map(|sheet| (sheet, self.all.0))
            .map_err(|_| "This turn's hours don't add up, so none are shown.".to_owned())
    }
}

/// Where the player looks: at a county, or at a region abroad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Looks {
    At(CountyGeoid),
    Abroad(ForeignCounterpart),
}

/// Standing in another county looks at that county again, and at the largest of its parts. Picking a region abroad looks at
/// the Earth, and letting go of it stays there. Back brings what was picked and how far the player looked in one frame, and
/// both stay.
fn follow(
    selection: Res<Selection>,
    mut looked: Local<Option<Looks>>,
    (mut level, mut all): (ResMut<Level>, ResMut<AllParts>),
) {
    let looks = selection
        .region()
        .map_or_else(|| Looks::At(selection.place()), Looks::Abroad);
    let before = looked.replace(looks);
    if before.is_none() || before == Some(looks) || level.is_changed() {
        return;
    }
    let let_go = matches!(before, Some(Looks::Abroad(_))) && selection.county().is_none();
    let next = match looks {
        Looks::Abroad(_) => Level::Earth,
        Looks::At(_) if let_go => return,
        Looks::At(_) => Level::County,
    };
    if level.set_if_neq(next) || next == Level::County {
        all.set_if_neq(AllParts(false));
    }
}

/// Prints the parts of the sheet.
pub(super) struct Print<'a, 'w, 's> {
    pub(super) commands: &'a mut Commands<'w, 's>,
    pub(super) theme: Theme,
    pub(super) fonts: &'a InterfaceFonts,
}

impl Print<'_, '_, '_> {
    pub(super) fn place(&mut self, under: Entity, node: Node) -> Entity {
        self.commands
            .spawn((node, Pickable::IGNORE, ChildOf(under)))
            .id()
    }

    pub(super) fn words(
        &mut self,
        under: Entity,
        style: TypeStyle,
        ink: ColorToken,
        words: &str,
    ) -> Entity {
        self.commands
            .spawn((
                text::text(&self.theme, self.fonts, style, ink, words),
                ChildOf(under),
            ))
            .id()
    }

    /// The title, and the ink of each part of a turn.
    fn head(&mut self, sheet: Entity) {
        self.words(sheet, TypeStyle::CardHeading, ColorToken::Print, TITLE);
        let mut keys = lay_out::wrapping(lay_out::rank(SPACE_8 * 2.0), SPACE_2);
        keys.padding.right = px(TURN_ROOM);
        let keys = self.place(sheet, keys);
        let gold = ("what their pay buys back", theme::CLASS_OWNER);
        let dollars = ("what the dollars stand for", theme::FLOW_COMMODITIES);
        for (name, ink) in SHARES
            .iter()
            .map(|share| (share.name, share.ink))
            .chain([gold, dollars])
        {
            let key = self.place(keys, lay_out::rank(SPACE_4));
            let swatch = lay_out::high(
                lay_out::wide(Node::default(), labels::KEY_WIDTH),
                labels::KEY_HEIGHT,
            );
            self.commands
                .spawn((swatch, BackgroundColor(ink), ChildOf(key)));
            self.words(key, TypeStyle::Caption, ColorToken::Print, name);
        }
    }

    /// The name of a row, and what a press on it does.
    fn name(&mut self, column: Entity, row: &Row, last: bool) {
        let ink = if last {
            ColorToken::PrintRed
        } else {
            ColorToken::Print
        };
        let name = self.words(column, TypeStyle::BodySmStrong, ink, &row.name);
        let goes = match &row.whose {
            Whose::Level(_) if last => None,
            Whose::Level(level) => Some(Goes::Level(*level)),
            Whose::County(county) => Some(Goes::To(*county)),
            Whose::Others => Some(Goes::All),
            Whose::Abroad(EconomicLocation::Foreign(region)) => {
                let names = named::on_paper(Names::region(*region));
                self.commands.entity(name).insert(names);
                None
            }
            Whose::Group(home) => {
                let names = Names::of(Thing::Group(*home), read::wayne());
                self.commands.entity(name).insert(named::on_paper(names));
                None
            }
            Whose::Abroad(_) | Whose::Home | Whose::World(_) => None,
        };
        if let Some(goes) = goes {
            self.commands
                .entity(name)
                .insert((goes, link::link(ColorToken::Print, ColorToken::PrintRed)))
                .observe(go);
        }
        self.words(
            column,
            TypeStyle::Caption,
            ColorToken::PrintMuted,
            &row.people(),
        );
    }

    /// One row: its name, its bar of 672 hours, and what its pay buys back.
    fn row(
        &mut self,
        sheet: Entity,
        (index, row, widest): (usize, &Row, u64),
        (inside, last): (f32, bool),
    ) {
        let line = self.place(sheet, lay_out::rank(SPACE_8));
        self.commands
            .entity(line)
            .insert((RowOf(index), day_words::SEEN));
        // Every bar begins at one line, so the names of the parts give up what they stand in by.
        let mut names = NAMES;
        if inside > 0.0 {
            self.place(line, lay_out::wide(Node::default(), inside));
            names -= inside + SPACE_8;
        }
        let column = self.place(line, lay_out::wide(lay_out::file(0.0), names));
        self.name(column, row, last);
        let bars = self.place(line, lay_out::filling(lay_out::file(SPACE_2)));
        let bar = self.place(bars, lay_out::high(lay_out::rank(0.0), BAR));
        self.commands.entity(bar).insert(HoursBar(index));
        let adults = row.day.adults;
        for share in &SHARES {
            let hours = ((share.of)(&row.day), adults, widest);
            self.stretch(bar, hours, (BAR, share.ink));
        }
        if let Some(back) = row.buys_back.filter(|back| *back > 0) {
            let thin = self.place(bars, lay_out::high(lay_out::rank(0.0), THIN));
            self.stretch(thin, (back, adults, widest), (THIN, theme::CLASS_OWNER));
        }
        if let Some(got) = row.stands_for().filter(|got| *got > 0) {
            let thin = self.place(bars, lay_out::high(lay_out::rank(0.0), THIN));
            self.stretch(thin, (got, adults, widest), (THIN, theme::FLOW_COMMODITIES));
        }
    }

    /// The words that stand over some of the parts.
    fn over_the_parts(&mut self, sheet: Entity, words: &str) {
        let line = self.place(sheet, lay_out::rank(SPACE_8));
        self.place(line, lay_out::wide(Node::default(), PART_IN));
        self.words(line, TypeStyle::BodySmStrong, ColorToken::PrintRed, words);
    }

    /// A stretch of a bar of `widest` hours, as long as the hours of each of these people.
    fn stretch(
        &mut self,
        bar: Entity,
        (hours, adults, widest): (u64, u64, u64),
        (high, ink): (f32, Color),
    ) {
        if hours == 0 || adults == 0 {
            return;
        }
        let mut node = lay_out::high(Node::default(), high);
        node.width = percent(day::hundredths(hours, adults, widest));
        self.commands
            .spawn((node, BackgroundColor(ink), Pickable::IGNORE, ChildOf(bar)));
    }
}

/// What the thin bar is worth, and what the bars set equal.
const NOTE: &str = "The thin gold bar is what their pay buys back, at the world's average pay for an hour. The Φ on the \
                    emblem counts a home once somebody in it is paid. A full job is 160 hours a turn everywhere on \
                    Earth in this game.";

/// Draws the sheet again when anything it is made of changes.
fn fill(
    mut commands: Commands,
    made: Made,
    (theme, fonts): (Res<Theme>, Res<InterfaceFonts>),
    mut overlays: Query<(Entity, &mut Shown), With<DayOverlay>>,
    columns: Query<Entity, With<Column>>,
    parts: Query<Entity, With<OverlayPart>>,
    pages: Query<&ScrollPosition, With<Page>>,
) {
    let (Ok((root, mut shown)), Ok(column)) = (overlays.single_mut(), columns.single()) else {
        return;
    };
    if !made.changed() && shown.0.is_some() {
        return;
    }
    let next = made.sheet();
    if shown.0.as_ref() == Some(&next) {
        return;
    }
    let place = |of: &Result<(Sheet, bool), String>| {
        let (sheet, _) = of.as_ref().ok()?;
        sheet.above.last().map(|row| row.whose.clone())
    };
    // A pick redraws the rows. The player stays at the row they pressed, for as long as the sheet is of one place.
    let stays = shown.0.as_ref().and_then(place) == place(&next);
    let down = pages.single().ok().filter(|_| stays).cloned();
    for part in &parts {
        commands.entity(part).despawn();
    }
    let corner = labels::spawn_turn_key(&mut commands, root, *theme, &fonts, TURN_LABEL);
    commands.entity(corner).insert(OverlayPart);
    match &next {
        Err(words) => {
            let frame = labels::stand_in(&mut commands, root, *theme, &fonts, (TITLE, words));
            commands.entity(frame).insert(OverlayPart);
        }
        Ok((sheet, _)) => lay(
            &mut commands,
            (column, down.unwrap_or_default()),
            sheet,
            (*theme, &fonts),
        ),
    }
    shown.0 = Some(next);
}

fn lay(
    commands: &mut Commands,
    (column, down): (Entity, ScrollPosition),
    sheet: &Sheet,
    (theme, fonts): (Theme, &InterfaceFonts),
) {
    let mut place = lay_out::stretched(lay_out::filling(lay_out::file(SPACE_4)));
    place.overflow = Overflow::scroll_y();
    let page = commands.spawn((OverlayPart, Page, place, down)).id();
    commands.entity(column).insert_children(0, &[page]);
    let mut print = Print {
        commands,
        theme,
        fonts,
    };
    print.head(page);
    let widest = sheet.widest();
    let last = sheet.above.len() - 1;
    for (index, row) in sheet.above.iter().enumerate() {
        print.row(page, (index, row, widest), (0.0, index == last));
    }
    let mut next = last + 1;
    if let Some(words) = sheet.an_hour_s_pay() {
        print.over_the_parts(page, &words);
    }
    for row in &sheet.worlds {
        print.row(page, (next, row, widest), (PART_IN, false));
        next += 1;
    }
    let unpaid = sheet.parts.iter().position(|row| row.began_unpaid);
    for (index, row) in sheet.parts.iter().enumerate() {
        if unpaid == Some(index) {
            print.over_the_parts(page, BEGAN_UNPAID);
        }
        print.row(page, (next + index, row, widest), (PART_IN, false));
    }
    if let Some(why) = sheet.no_parts {
        print.words(page, TypeStyle::BodySm, ColorToken::Print, why);
    }
    print.words(page, TypeStyle::Caption, ColorToken::PrintMuted, NOTE);
    if let Some(an_hour) = sheet.an_hour {
        let words = format!(
            "An hour of the world's work stands for {} this turn: all the new money, over all the hours that make value, \
             with those at home among them. The blue bar is what the dollars got in a place stand for. A home gets no \
             dollars for its hours, so prices spread them over everybody who gets more for an hour, and nobody can say \
             who got whose.",
            human_numbers::money(an_hour)
        );
        print.words(page, TypeStyle::Caption, ColorToken::PrintMuted, &words);
    }
}

/// Says in words the row that the player is on, and with none the one of what is picked.
fn speak(sheets: Query<&Shown>, reached: Reached, mut lines: Query<(&Says, &mut Text)>) {
    let shown = sheets.single().ok().and_then(|shown| shown.0.as_ref());
    let sheet = shown.and_then(|shown| shown.as_ref().ok());
    let sheet = sheet.map(|(sheet, _)| sheet);
    day_words::write(sheet, reached.row(), &mut lines);
}

/// Goes where a press on a name goes.
fn go(
    event: On<Activate>,
    ways: Query<&Goes>,
    position: Navigation,
    (mut level, mut all): (ResMut<Level>, ResMut<AllParts>),
    mut selection: ResMut<Selection>,
) {
    let Ok(goes) = ways.get(event.entity) else {
        return;
    };
    if !position.world_takes_input() {
        return;
    }
    match goes {
        Goes::Level(to) => {
            level.set_if_neq(*to);
            all.set_if_neq(AllParts(false));
        }
        Goes::To(county) => {
            selection.stand_in(Some(*county));
            level.set_if_neq(Level::County);
            all.set_if_neq(AllParts(false));
        }
        Goes::All => {
            all.set_if_neq(AllParts(true));
        }
    }
}

/// Keeps the sheet on the rectangle that the window leaves the plate.
fn fit(
    (viewport, scale): (Res<ObserverViewport>, Option<Res<UiScale>>),
    mut overlays: Query<&mut Node, With<DayOverlay>>,
) {
    let (Some(bounds), Ok(mut overlay)) = (viewport.0, overlays.single_mut()) else {
        return;
    };
    let scale = scale.map_or(1.0, |scale| scale.0);
    labels::set_box(
        &mut overlay,
        bounds.min / scale,
        Some(bounds.size() / scale),
    );
}

/// Registers this side of the plate.
pub(super) fn install(app: &mut App) {
    homes::install(app);
    app.init_resource::<Level>()
        .init_resource::<AllParts>()
        .add_systems(OnEnter(ClassesPlate::Day), open)
        .add_systems(
            Update,
            (follow, fill, speak, members_band::fill, fit)
                .chain()
                .in_set(ObserverSet::Paint),
        );
}

#[cfg(test)]
#[path = "day_sheet_tests.rs"]
mod tests;
