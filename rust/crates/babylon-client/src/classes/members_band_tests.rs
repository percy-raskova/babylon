//! The band has a key for every number of hours, and a press asks for it without drawing the band anew.

use babylon_interface::kit::key::KeyKind;
use babylon_interface::theme::{InterfaceFonts, Theme};
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::Activate;

use super::{Column, Sets, DOORS};
use crate::classes::members_band;
use crate::observer::ObserverSession;
use crate::organizer::members_hours::tests as members;
use crate::organizer::{OrganizerAction, OrganizerClient};

fn band() -> App {
    let (client, session) = members::ready();
    let mut app = App::new();
    app.insert_resource(client)
        .insert_resource(session)
        .insert_resource(Theme::play())
        .init_resource::<InterfaceFonts>()
        .add_message::<OrganizerAction>()
        .add_systems(Update, members_band::fill);
    app.world_mut().spawn(Column);
    app.update();
    app
}

fn keys(app: &mut App) -> Vec<(Entity, Sets, KeyKind)> {
    let world = app.world_mut();
    let mut keys = world.query::<(Entity, &Sets, &KeyKind)>();
    keys.iter(world)
        .map(|(key, sets, kind)| (key, *sets, *kind))
        .collect()
}

fn picked(app: &mut App) -> Vec<Sets> {
    let gold = keys(app)
        .into_iter()
        .filter(|(_, _, kind)| *kind == KeyKind::Primary);
    gold.map(|(_, sets, _)| sets).collect()
}

fn texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut texts = world.query::<&Text>();
    texts.iter(world).map(|text| text.0.clone()).collect()
}

#[test]
fn every_number_has_its_key_and_what_stands_is_gold() {
    let mut app = band();
    let sets: Vec<Sets> = keys(&mut app)
        .into_iter()
        .map(|(_, sets, _)| sets)
        .collect();
    for want in [0, 1, 2, 3].map(Sets::Hours) {
        assert!(sets.contains(&want), "{want:?} in {sets:?}");
    }
    assert_eq!(sets.len(), 6, "and two for the hours left over");
    assert_eq!(
        picked(&mut app),
        [Sets::Hours(1), Sets::LeftOverToDoors(false)]
    );
    let texts = texts(&mut app);
    assert!(texts.contains(&"2 crews leave with 45 households".to_owned()));
    assert!(texts.iter().any(|words| words.ends_with(DOORS)));
}

#[test]
fn a_press_asks_for_the_number_and_the_keys_stay() {
    let mut app = band();
    let before = keys(&mut app);
    let press = |app: &mut App, sets: Sets| {
        let key = before.iter().find(|(_, of, _)| *of == sets);
        let entity = key.expect("a key").0;
        app.world_mut().trigger(Activate { entity });
        let mut asked = app.world_mut().resource_mut::<Messages<OrganizerAction>>();
        let asked: Vec<OrganizerAction> = asked.drain().collect();
        let [OrganizerAction::MembersGive(order)] = asked[..] else {
            panic!("one order, not {asked:?}");
        };
        let world = app.world_mut();
        world.resource_scope(|world, mut client: Mut<OrganizerClient>| {
            let session = world.resource::<ObserverSession>();
            members::put_in_the_plan(&mut client, session, order);
        });
        app.update();
    };
    press(&mut app, Sets::Hours(3));
    press(&mut app, Sets::LeftOverToDoors(true));
    assert_eq!(
        picked(&mut app),
        [Sets::Hours(3), Sets::LeftOverToDoors(true)],
        "the second press keeps what the first one asked"
    );
    let entities = |keys: Vec<(Entity, Sets, KeyKind)>| -> Vec<Entity> {
        keys.into_iter().map(|(key, ..)| key).collect()
    };
    assert_eq!(entities(keys(&mut app)), entities(before));
    assert!(texts(&mut app)
        .iter()
        .any(|words| words.starts_with("In your plan: each member household gives 3 hours")));
}

#[test]
fn the_keys_are_shut_while_a_turn_plays_out_and_the_band_leaves_with_the_live_period() {
    let mut app = band();
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .organizer_enabled = false;
    app.update();
    let world = app.world_mut();
    let shut = world
        .query_filtered::<&Sets, With<InteractionDisabled>>()
        .iter(world)
        .count();
    assert_eq!(shut, 6);
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .viewed_tick -= 1;
    app.update();
    assert_eq!(keys(&mut app).len(), 0);
}
