//! The bar itself: its place at the foot of every workspace, its words, and what a press on each part does.

use babylon_interface::kit::{card_table as lay_out, table_row, CellRoom, RowChosen, TableCell};
use babylon_interface::theme::{themed, ColorToken, InterfaceFonts, Theme, ThemedText, TypeStyle};
use bevy::ecs::system::SystemParam;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use super::named;
use super::owner::{self, Owner};
use super::reading::{Said, Sources, Stop};
use crate::atlas::CountyAtlas;
use crate::circulation::CirculationCommand;
use crate::class_graph::read::ClassGraphReading;
use crate::classes::things::Picture;
use crate::classes::ClassesCommand;
use crate::decision_surface::SurfaceId;
use crate::kit_surface::KitSurface;
use crate::map::UsState;
use crate::market::{Current, MarketCommand};
use crate::navigation::{ClassesPlate, Navigate, Navigation, Screen};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_ui::ObserverFrame;
use crate::organizer::{OrganizerClient, OurCounty};
use crate::production::ProductionCommand;
use crate::selection::Selection;
use crate::turn_money::{self, TurnMoney};

/// The height of its line, which is that of the strip of share prices under the top bar.
const LINE: f32 = 22.0;
/// What it leaves between itself and the panels over it. It stands on the edge of the window.
const OVER: f32 = 2.0;
/// The margin that the lowest panels of a workspace keep under them.
const MARGIN: f32 = 12.0;
/// What is left of a picked name in the smallest window.
const NAME: f32 = 150.0;
/// How far they rise to make room for the bar.
pub(crate) const RISE: f32 = HIGH - MARGIN;
/// The room that the bar takes at the foot of the window.
pub(crate) const HIGH: f32 = LINE + OVER;

/// The part of the bar that goes to a screen.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct Goes(Stop);

/// The text of a part: a screen's number, or the name of what is picked.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct Words(Option<Stop>);

/// The root of the bar.
#[derive(Component)]
struct Bar;

/// Registers the bar and the read behind it.
pub struct GlancePlugin;

impl Plugin for GlancePlugin {
    fn build(&self, app: &mut App) {
        turn_money::install(app);
        owner::install(app);
        app.init_resource::<Selection>()
            .add_message::<ClassesCommand>()
            .add_message::<ProductionCommand>()
            .add_message::<MarketCommand>()
            .add_message::<CirculationCommand>()
            .add_observer(named::pick)
            .add_observer(named::press_by_key)
            .add_systems(OnEnter(Screen::InGame), lay)
            .add_systems(
                Update,
                // Under an open page as well: a name on the page picks.
                (write, light, named::light)
                    .in_set(ObserverSet::Paint)
                    .run_if(in_state(Screen::InGame)),
            );
    }
}

fn lay(mut commands: Commands, theme: Res<Theme>, fonts: Res<InterfaceFonts>) {
    let mut place = lay_out::high(lay_out::rank(0.0), LINE);
    place.position_type = PositionType::Absolute;
    place.left = px(16);
    place.right = px(16);
    place.bottom = px(0);
    let bar = commands
        .spawn((
            Bar,
            place,
            themed::background(&theme, ColorToken::Field),
            KitSurface(SurfaceId::ObserverShell),
            DespawnOnExit(Screen::InGame),
            ZIndex(8),
            TabGroup::new(45),
            Name::new("glance.bar"),
        ))
        .id();
    part(&mut commands, (&theme, &fonts), bar, None);
    for stop in Stop::ALL {
        part(&mut commands, (&theme, &fonts), bar, Some(stop));
    }
}

/// Lays one part: what it is of, and the number. What is picked takes the room that the others leave.
fn part(
    commands: &mut Commands,
    (theme, fonts): (&Theme, &InterfaceFonts),
    bar: Entity,
    stop: Option<Stop>,
) {
    let cells = [
        TableCell {
            room: CellRoom::Words,
            style: TypeStyle::Caption,
            ink: ColorToken::InkMuted,
            words: stop.map_or("Picked", Stop::name),
        },
        TableCell {
            room: CellRoom::WordsCut,
            style: TypeStyle::BodySmStrong,
            ink: ColorToken::Ink,
            words: "",
        },
    ];
    let ground = (LINE, ColorToken::Field);
    let slots = table_row::table_row(commands, theme, fonts, ground, &cells);
    commands.entity(slots.cells[1]).insert(Words(stop));
    let mut place = lay_out::file(0.0);
    // In a small window the name is cut first. A figure that is cut reads as another figure.
    if stop.is_none() {
        place.flex_grow = 1.0;
        place.flex_shrink = 1_000.0;
        place.min_width = px(NAME);
    } else {
        place.flex_shrink = 1.0;
    }
    let place = commands.spawn((place, ChildOf(bar))).id();
    let mut row = commands.entity(slots.root);
    row.insert(ChildOf(place));
    match stop {
        Some(stop) => row.insert(Goes(stop)).observe(go),
        None => row.observe(let_go),
    };
}

/// What the bar is made of. A screen that isn't installed has read nothing.
#[derive(SystemParam)]
struct Readings<'w> {
    selection: Res<'w, Selection>,
    atlas: Option<Res<'w, CountyAtlas>>,
    session: Option<Res<'w, ObserverSession>>,
    frame: Option<Res<'w, ObserverFrame>>,
    market: Res<'w, Current>,
    owner: Res<'w, Owner>,
    money: Res<'w, TurnMoney>,
    classes: Res<'w, ClassGraphReading>,
    picture: Res<'w, Picture>,
    organizer: Option<Res<'w, OrganizerClient>>,
    position: Navigation<'w>,
}

impl Readings<'_> {
    fn sources(&self) -> Option<Sources<'_>> {
        let session = self.session.as_deref()?;
        Some(Sources {
            selection: &self.selection,
            atlas: self.atlas.as_deref(),
            view: self.position.perspective(),
            period: session.viewed_tick,
            snapshot: self
                .frame
                .as_deref()
                .and_then(|frame| frame.for_session(session)),
            market: &self.market,
            owner: &self.owner,
            money: &self.money,
            classes: &self.classes,
            board: &self.picture.board,
            ours: self
                .organizer
                .as_deref()
                .and_then(|client| OurCounty::of(client, session)),
            abroad: self
                .organizer
                .as_deref()
                .and_then(|client| client.abroad_at(session.viewed_tick)),
        })
    }

    fn changed(&self) -> bool {
        self.selection.is_changed()
            || self.market.is_changed()
            || self.owner.is_changed()
            || self.money.is_changed()
            || self.classes.is_changed()
            || self.picture.is_changed()
            || self
                .organizer
                .as_ref()
                .is_some_and(DetectChanges::is_changed)
            || self.position.is_changed()
            || self.session.as_ref().is_some_and(DetectChanges::is_changed)
            || self.frame.as_ref().is_some_and(DetectChanges::is_changed)
    }
}

/// Writes the bar when what is picked or what a screen has read changes.
fn write(
    readings: Readings,
    laid: Query<(), Added<Words>>,
    mut texts: Query<(&Words, &mut Text, &mut ThemedText)>,
) {
    if !readings.changed() && laid.is_empty() {
        return;
    }
    let Some(sources) = readings.sources() else {
        return;
    };
    for (Words(part), mut text, mut ink) in &mut texts {
        let Said { words, ink: token } =
            part.map_or_else(|| sources.picked(), |stop| sources.at(stop));
        text.set_if_neq(Text::new(words));
        ink.set_if_neq(ThemedText(token));
    }
}

/// Keeps the screen that shows lit.
fn light(
    position: Navigation,
    parts: Query<(Entity, &Goes, Has<RowChosen>)>,
    mut commands: Commands,
) {
    for (entity, Goes(stop), lit) in &parts {
        // One workspace has two of the stops, on two sides of its plate.
        let on_the_day = position.classes_plate() == Some(ClassesPlate::Day);
        let shows =
            position.workspace() == Some(stop.workspace()) && on_the_day == (*stop == Stop::Day);
        if shows && !lit {
            commands.entity(entity).insert(RowChosen);
        } else if !shows && lit {
            commands.entity(entity).remove::<RowChosen>();
        }
    }
}

/// The messages that open the screens. Each screen says itself whether it may open.
#[derive(SystemParam)]
struct Ways<'w> {
    classes: MessageWriter<'w, ClassesCommand>,
    market: MessageWriter<'w, MarketCommand>,
    money: MessageWriter<'w, CirculationCommand>,
    production: MessageWriter<'w, ProductionCommand>,
    navigate: MessageWriter<'w, Navigate>,
}

impl Ways<'_> {
    /// Goes to the map, close enough to see what is picked. A region abroad stands beside the whole country.
    fn go_to_the_map(&mut self, selection: &Selection) {
        self.production.write(ProductionCommand::Map);
        if selection.region().is_some() {
            self.navigate.write(Navigate::CloseState);
        }
        let state = selection
            .county()
            .and_then(|county| UsState::of_county(county.as_str()));
        if let Some(state) = state {
            self.navigate.write(Navigate::OpenState(state));
        }
    }

    /// Goes to Money, close to the county the player stands in, or at the region they picked.
    fn go_to_the_money(&mut self, selection: &Selection) {
        self.money.write(CirculationCommand::Open);
        if let Some(county) = selection.county() {
            self.money.write(CirculationCommand::Show(county));
        } else if let Some(region) = selection.region() {
            self.money.write(CirculationCommand::ShowAbroad(region));
        }
    }

    /// Goes to Production, at the picked plant where one is.
    fn go_to_production(&mut self, readings: &Readings) {
        let known = readings
            .sources()
            .is_some_and(|sources| sources.site().is_some());
        let at = readings
            .selection
            .site()
            .zip(readings.session.as_deref())
            .filter(|_| known);
        self.production.write(match at {
            Some((site, session)) => ProductionCommand::Select {
                site_id: site.to_owned(),
                context: session.context(),
            },
            None => ProductionCommand::Open,
        });
    }
}

/// Goes to a screen, at what is picked.
fn go(event: On<Activate>, parts: Query<&Goes>, readings: Readings, mut ways: Ways) {
    let Ok(Goes(stop)) = parts.get(event.entity) else {
        return;
    };
    if !readings.position.world_takes_input() {
        return;
    }
    match stop {
        Stop::Market => {
            let line = readings.sources().and_then(Sources::listed);
            ways.market.write(MarketCommand::Open(line));
        }
        Stop::Map => ways.go_to_the_map(&readings.selection),
        Stop::Production => ways.go_to_production(&readings),
        Stop::Money => ways.go_to_the_money(&readings.selection),
        Stop::Classes => {
            ways.classes
                .write(ClassesCommand::Show(ClassesPlate::Standing));
        }
        Stop::Day => {
            ways.classes.write(ClassesCommand::Show(ClassesPlate::Day));
        }
    }
}

/// Lets go of what is picked, one step at a time: the other end of a tie, the thing, the company, then the county.
fn let_go(_: On<Activate>, position: Navigation, mut selection: ResMut<Selection>) {
    if !position.world_takes_input() || selection.unfollow() {
        return;
    }
    if selection.thing().is_some() {
        selection.let_go();
    } else if selection.company().is_some() {
        selection.pick_company(None);
    } else if selection.county().is_some() {
        selection.stand_in(None);
    }
}

#[cfg(test)]
mod tests {
    use babylon_kernel::economic_location::ForeignCounterpart;
    use babylon_persistence::money_journal::ShareLineKind;
    use bevy::ui_widgets::Button;

    use super::*;
    use crate::classes::support as base;
    use crate::market::{support as prices, MarketPlugin};
    use crate::navigation::{support as navigation, MapLevel, NavigationSnapshot as At, Place};
    use crate::selection::support as counties;

    fn app_at(place: Place) -> App {
        let mut app = base::app();
        app.add_plugins((MarketPlugin, GlancePlugin))
            .insert_resource(navigation::continuable_session());
        app.update();
        navigation::put_at(&mut app, At::in_game_at(place));
        app.insert_resource(Current::already_read(prices::market()));
        app.update();
        app
    }

    fn row(app: &mut App, stop: Option<Stop>) -> Entity {
        let mut all = app.world_mut().query::<(Entity, &Words)>();
        let (mut at, _) = all
            .iter(app.world())
            .find(|(_, words)| words.0 == stop)
            .expect("the words of a part");
        while !app.world().entity(at).contains::<Button>() {
            at = app
                .world()
                .entity(at)
                .get::<ChildOf>()
                .expect("a row over the words")
                .parent();
        }
        at
    }

    fn press(app: &mut App, stop: Option<Stop>) {
        let entity = row(app, stop);
        app.world_mut().trigger(Activate { entity });
        app.update();
        app.update();
    }

    fn sent<M: Message + Clone>(app: &App) -> Vec<M> {
        let messages = app.world().resource::<Messages<M>>();
        messages.iter_current_update_messages().cloned().collect()
    }

    fn says(app: &mut App, stop: Option<Stop>) -> String {
        let mut all = app.world_mut().query::<(&Words, &Text)>();
        all.iter(app.world())
            .find(|(words, _)| words.0 == stop)
            .map(|(_, text)| text.0.clone())
            .expect("the words of a part")
    }

    #[test]
    fn the_bar_stands_under_every_workspace_and_leaves_with_the_game() {
        let bars = |app: &mut App| {
            let mut all = app.world_mut().query_filtered::<Entity, With<Bar>>();
            all.iter(app.world()).collect::<Vec<_>>()
        };
        for place in navigation::places() {
            let mut app = app_at(place);
            assert_eq!(bars(&mut app).len(), 1, "{place:?}");
            let lit = Stop::ALL.map(|stop| {
                let row = row(&mut app, Some(stop));
                app.world().entity(row).contains::<RowChosen>()
            });
            let shows =
                Stop::ALL.map(|stop| stop.workspace() == place.workspace() && stop != Stop::Day);
            assert_eq!(lit, shows, "{place:?}");
            navigation::put_at(&mut app, At::title_home());
            app.update();
            assert_eq!(bars(&mut app).len(), 0, "{place:?}");
        }
    }

    #[test]
    fn a_press_goes_to_the_screen_at_what_is_picked() {
        let bread = ShareLineKind::Company([1; 32]);
        let mut app = app_at(Place::MAP);
        let mut selection = app.world_mut().resource_mut::<Selection>();
        selection.pick_company(Some(bread));
        selection.stand_in(Some(counties::macomb()));
        press(&mut app, Some(Stop::Market));
        assert_eq!(navigation::position(&app), At::in_game_at(Place::MARKET));
        assert_eq!(
            app.world().resource::<Selection>().company(),
            Some(bread),
            "the market opens at the company"
        );
        press(&mut app, Some(Stop::Classes));
        assert_eq!(navigation::position(&app), At::in_game_at(Place::CLASSES));
        let lit = |app: &mut App| {
            [Stop::Classes, Stop::Day].map(|stop| {
                let row = row(app, Some(stop));
                app.world().entity(row).contains::<RowChosen>()
            })
        };
        assert_eq!(lit(&mut app), [true, false]);
        press(&mut app, Some(Stop::Day));
        assert_eq!(navigation::position(&app), At::in_game_at(Place::CLASSES));
        assert_eq!(lit(&mut app), [false, true], "one workspace, another side");

        let entity = row(&mut app, Some(Stop::Map));
        app.world_mut().trigger(Activate { entity });
        assert!(matches!(
            sent::<ProductionCommand>(&app).as_slice(),
            [ProductionCommand::Map]
        ));
        app.update();
        let state = UsState::of_county("26099").expect("Michigan");
        assert_eq!(
            navigation::position(&app).map_level(),
            Some(MapLevel::State(state))
        );

        let entity = row(&mut app, Some(Stop::Money));
        app.world_mut().trigger(Activate { entity });
        assert_eq!(
            sent::<CirculationCommand>(&app),
            [
                CirculationCommand::Open,
                CirculationCommand::Show(counties::macomb())
            ],
            "Money opens close to the county"
        );
        // The plant is in no books that are open, so Production opens as its own button opens it.
        app.world_mut()
            .resource_mut::<Selection>()
            .pick_here("mill");
        let entity = row(&mut app, Some(Stop::Production));
        app.world_mut().trigger(Activate { entity });
        assert!(matches!(
            sent::<ProductionCommand>(&app).last(),
            Some(ProductionCommand::Open)
        ));
    }

    #[test]
    fn a_picked_region_is_followed_to_every_screen() {
        let mut app = app_at(Place::MAP);
        let state = UsState::of_county("26099").expect("Michigan");
        app.world_mut().write_message(Navigate::OpenState(state));
        app.update();
        app.world_mut()
            .resource_mut::<Selection>()
            .pick_region(ForeignCounterpart::Canada);
        press(&mut app, Some(Stop::Map));
        let level = navigation::position(&app).map_level();
        assert_eq!(level, Some(MapLevel::Country), "it is in no state");
        let entity = row(&mut app, Some(Stop::Money));
        app.world_mut().trigger(Activate { entity });
        assert_eq!(
            sent::<CirculationCommand>(&app),
            [
                CirculationCommand::Open,
                CirculationCommand::ShowAbroad(ForeignCounterpart::Canada)
            ]
        );
        let entity = row(&mut app, Some(Stop::Market));
        app.world_mut().trigger(Activate { entity });
        let plants = ShareLineKind::PlantsAbroad(ForeignCounterpart::Canada);
        let opened = |app: &App| match sent::<MarketCommand>(app).last() {
            Some(MarketCommand::Open(line)) => *line,
            _ => panic!("the market was asked for"),
        };
        assert_eq!(opened(&app), Some(plants));
        app.update();
        assert_eq!(says(&mut app, None), "Canada", "it stays picked there");
        // Nobody here holds plants in India, so no page tells of them.
        app.world_mut()
            .resource_mut::<Selection>()
            .pick_region(ForeignCounterpart::India);
        app.update();
        let entity = row(&mut app, Some(Stop::Market));
        app.world_mut().trigger(Activate { entity });
        assert_eq!(opened(&app), None);
    }

    #[test]
    fn a_press_on_what_is_picked_lets_go_of_it_one_step_at_a_time() {
        let mut app = app_at(Place::MAP);
        let mut selection = app.world_mut().resource_mut::<Selection>();
        selection.pick_company(Some(ShareLineKind::Company([1; 32])));
        selection.stand_in(Some(counties::macomb()));
        selection.pick_here("mill");
        app.update();
        let mut told = vec![says(&mut app, None)];
        for _ in 0..4 {
            press(&mut app, None);
            told.push(says(&mut app, None));
        }
        let nothing = "Nothing: press a name";
        assert_eq!(
            told,
            [
                "A workplace in County 26099",
                "Bread · National 1, seen from County 26099",
                "County 26099",
                nothing,
                nothing,
            ]
        );
    }

    #[test]
    fn under_a_menu_no_press_does_anything() {
        let mut app = app_at(Place::MAP);
        app.world_mut()
            .resource_mut::<Selection>()
            .stand_in(Some(counties::macomb()));
        navigation::put_at_keeping_place(&mut app, At::pause_menu());
        for stop in [None, Some(Stop::Market)] {
            press(&mut app, stop);
        }
        assert_eq!(
            navigation::position(&app).overlay(),
            At::pause_menu().overlay()
        );
        assert!(app
            .world()
            .resource::<Selection>()
            .is_in(counties::macomb()));
    }
}
