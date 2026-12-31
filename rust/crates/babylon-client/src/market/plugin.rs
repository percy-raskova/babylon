//! The entry to the share market: its key, its button, and what a press on the strip opens.

use babylon_persistence::money_journal::ShareLineKind;
use bevy::input::keyboard::Key;
use bevy::prelude::*;

use super::{company_page, page};
use super::{read, strip};
use crate::glance::Whose;
use crate::navigation::{Navigate, Navigation, NavigationSet, Place, Workspace};
use crate::observer_focus::ObserverKeyboardClaim;
use crate::observer_io::ObserverSet;
use crate::observer_ui::ObserverCommand;
use crate::selection::Selection;

/// The words of the button that opens the workspace ([`ObserverCommand::Market`]), and the hint for its key.
pub(crate) const OPEN_LABEL: &str = "The market [$]";

/// What the player asks of the market.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarketCommand {
    /// Open the page of every company, or of this one where one is named.
    Open(Option<ShareLineKind>),
}

/// Registers the strip and the page of the share market.
pub struct MarketPlugin;

impl Plugin for MarketPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ButtonInput<Key>>()
            .add_message::<MarketCommand>()
            .add_message::<ObserverCommand>()
            .add_systems(Update, key.in_set(ObserverSet::Input))
            .add_systems(
                Update,
                // `obey` sends intents, so it runs before the reducer's last point.
                obey.after(ObserverSet::Install)
                    .before(NavigationSet::AfterInstall),
            );
        read::install(app);
        page::install(app);
        company_page::install(app);
        strip::install(app);
    }
}

/// The dollar sign opens the page, wherever the keyboard has it.
fn key(
    position: Navigation,
    keys: Res<ButtonInput<Key>>,
    claim: Option<Res<ObserverKeyboardClaim>>,
    mut commands: MessageWriter<MarketCommand>,
) {
    let typing = claim.is_some_and(|claim| claim.blocks_world_shortcuts());
    if position.world_takes_input() && !typing && keys.just_pressed(Key::Character("$".into())) {
        commands.write(MarketCommand::Open(None));
    }
}

fn obey(
    mut commands: MessageReader<MarketCommand>,
    mut shell: MessageReader<ObserverCommand>,
    position: Navigation,
    whose: Whose,
    mut selection: ResMut<Selection>,
    mut intents: MessageWriter<Navigate>,
) {
    let opened = shell
        .read()
        .filter(|command| matches!(command, ObserverCommand::Market))
        .map(|_| MarketCommand::Open(None))
        .collect::<Vec<_>>();
    for MarketCommand::Open(line) in commands.read().copied().chain(opened) {
        if !position.world_takes_input() {
            continue;
        }
        intents.write(match line {
            Some(line) => {
                whose.follow(&mut selection, line);
                Navigate::ShowCompany
            }
            None if position.workspace() == Some(Workspace::Market) => Navigate::ShowEveryCompany,
            None => Navigate::Show(Place::MARKET),
        });
        intents.write(Navigate::ClosePopover);
    }
}

#[cfg(test)]
mod tests {
    use babylon_interface::kit::Columns;
    use bevy::ui::InteractionDisabled;
    use bevy::ui_widgets::{Activate, Button};

    use super::super::read::{Current, Past};
    use super::super::words::support;
    use super::*;
    use crate::classes::support as base;
    use crate::navigation::{support as navigation, NavigationSnapshot as At, Place};
    use crate::observer_ui::ObserverViewport;

    fn app_at(position: At) -> App {
        let mut app = base::app();
        app.add_plugins(MarketPlugin);
        app.update();
        navigation::put_at(&mut app, position);
        app.update();
        app
    }

    #[test]
    fn the_key_and_the_button_open_the_page_from_each_place() {
        assert!(OPEN_LABEL.ends_with("[$]"));
        for place in navigation::places() {
            let expected = match place {
                Place::Market(_) => place,
                _ => Place::MARKET,
            };
            let mut app = app_at(At::in_game_at(place));
            app.world_mut()
                .resource_mut::<ButtonInput<Key>>()
                .press(Key::Character("$".into()));
            app.update();
            assert_eq!(navigation::position(&app), At::in_game_at(expected));
            let mut app = app_at(At::in_game_at(place));
            app.world_mut().write_message(ObserverCommand::Market);
            app.update();
            assert_eq!(navigation::position(&app), At::in_game_at(expected));
        }
        let mut paused = app_at(At::pause_menu());
        paused.world_mut().write_message(MarketCommand::Open(None));
        paused.update();
        assert_eq!(navigation::position(&paused), At::pause_menu());
    }

    fn buttons(app: &mut App) -> Vec<Entity> {
        let mut all = app.world_mut().query_filtered::<Entity, With<Button>>();
        let mut found: Vec<Entity> = all.iter(app.world()).collect();
        found.sort();
        found
    }

    fn texts(app: &mut App) -> Vec<String> {
        let mut all = app.world_mut().query::<&Text>();
        all.iter(app.world()).map(|text| text.0.clone()).collect()
    }

    /// The kit and the focus queue changes to the buttons they saw this frame, so a button that left in the same
    /// frame ended the program.
    #[test]
    fn the_buttons_stay_the_same_ones_while_the_market_moves() {
        let mut app = app_at(At::in_game_at(Place::MARKET));
        let first = buttons(&mut app);
        assert!(first.len() > 20, "the strip, the rows and the keys");
        app.insert_resource(Current::of(4, Ok(support::market())));
        app.update();
        assert_eq!(buttons(&mut app), first);
        assert!(texts(&mut app).contains(&"9,660".to_owned()));
        let mut next = support::market();
        next.lines.truncate(2);
        app.insert_resource(Current::of(5, Ok(next)));
        app.update();
        assert_eq!(buttons(&mut app), first);
    }

    /// The button that these words stand on.
    fn key_named(app: &mut App, name: &str) -> Entity {
        let mut all = app.world_mut().query::<(Entity, &Text)>();
        let mut at = all
            .iter(app.world())
            .find(|(_, text)| text.0 == name)
            .map(|(entity, _)| entity)
            .expect("the words of a button");
        while !app.world().entity(at).contains::<Button>() {
            at = app
                .world()
                .entity(at)
                .get::<ChildOf>()
                .expect("a button over the words")
                .parent();
        }
        at
    }

    #[test]
    fn a_press_on_the_strips_first_company_opens_the_page_at_it() {
        let mut app = app_at(At::in_game_at(Place::MAP));
        app.insert_resource(Current::of(4, Ok(support::market())));
        app.update();
        let at = key_named(&mut app, "Bread · National 1");
        app.world_mut().trigger(Activate { entity: at });
        app.update();
        app.update();
        assert_eq!(navigation::position(&app), At::in_game_at(Place::MARKET));
        assert_eq!(
            app.world().resource::<Selection>().company(),
            Some(ShareLineKind::Company([1; 32]))
        );
    }

    #[test]
    fn a_key_sorts_the_table_and_the_order_that_holds_is_shut() {
        let mut app = app_at(At::in_game_at(Place::MARKET));
        app.insert_resource(ObserverViewport(Some(Rect::new(
            16.0, 132.0, 1350.0, 704.0,
        ))));
        app.insert_resource(Current::of(4, Ok(support::market())));
        app.update();
        let shut = |app: &mut App| {
            let mut keys = app
                .world_mut()
                .query_filtered::<Entity, With<InteractionDisabled>>();
            keys.iter(app.world()).collect::<Vec<_>>()
        };
        // Linen is the third dearest and did not move, so it stands past the end of the other order.
        let linen = |app: &mut App| texts(app).contains(&"Linen · National 1".to_owned());
        assert!(linen(&mut app));
        assert_eq!(shut(&mut app).len(), 1);
        let moves = key_named(&mut app, "BIGGEST MOVES");
        app.world_mut().trigger(Activate { entity: moves });
        app.update();
        app.update();
        assert_eq!(shut(&mut app), [moves]);
        assert!(!linen(&mut app));
    }

    #[test]
    fn the_company_that_shows_close_has_its_closes_drawn() {
        let mut app = app_at(At::in_game_at(Place::MARKET));
        let charts = |app: &mut App| {
            let mut all = app.world_mut().query::<&Columns>();
            all.iter(app.world()).count()
        };
        assert_eq!(charts(&mut app), 0);
        // The strike's company shows close until another is chosen.
        let coal = ShareLineKind::Company([2; 32]);
        app.insert_resource(Past::of(4, coal, vec![(3, 200), (4, 190)]));
        app.insert_resource(Current::of(4, Ok(support::market())));
        app.update();
        assert_eq!(charts(&mut app), 2, "the index and its own");
        app.world_mut()
            .resource_mut::<Selection>()
            .pick_company(Some(ShareLineKind::Company([1; 32])));
        app.update();
        assert_eq!(charts(&mut app), 1, "no line borrows another's closes");
    }

    #[test]
    fn the_page_and_the_strip_leave_with_their_states() {
        let mut app = app_at(At::in_game_at(Place::MARKET));
        let page = buttons(&mut app).len();
        navigation::put_at(&mut app, At::in_game_at(Place::MAP));
        app.update();
        let strip = buttons(&mut app).len();
        assert!(strip < page && strip >= 6);
        navigation::put_at(&mut app, At::title_home());
        app.update();
        assert!(buttons(&mut app).len() <= strip - 6);
    }
}
