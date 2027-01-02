//! What the player asks of its members, at the foot of everybody's day (ADR573, R261231): the hours a turn that each
//! member household gives, and what they do with the hours they have left. `organizer::members_hours` says what each
//! number would bring. A press changes the plan's draft and nothing else, so the band says where it goes from there.

use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::key::{self, KeyKind};
use babylon_interface::kit::link;
use babylon_interface::theme::{
    themed, ColorToken, InterfaceFonts, Theme, TypeStyle, SPACE_16, SPACE_2, SPACE_4, SPACE_8,
};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::Activate;

use super::day_sheet::{Column, Print};
use crate::observer::ObserverSession;
use crate::organizer::members_hours::{self, MembersHours, Stop, DOORS};
use crate::organizer::{OrganizerAction, OrganizerClient};

const TITLE: &str = "What you ask of your members";
const LEFT_OVER: &str = "Hours left over";
const KEEP: &str = "They keep them";
const TO_DOORS: &str = "They go to doors";
const PLAN: &str = "Go to your plan";
/// The width of one number with what it brings.
const STOP: f32 = 172.0;
/// The height of the line that parts the band from the sheet.
const RULE: f32 = 1.0;

/// The band, as it was drawn.
#[derive(Component)]
pub(super) struct Band(MembersHours);

/// A key of the control.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sets {
    Hours(u64),
    LeftOverToDoors(bool),
}

impl Sets {
    /// Whether this is what stands.
    const fn stands(self, hours: &MembersHours) -> bool {
        match self {
            Self::Hours(count) => hours.asked.hours == count,
            Self::LeftOverToDoors(doors) => hours.asked.left_over_to_doors == doors,
        }
    }

    const fn action(self, hours: &MembersHours) -> OrganizerAction {
        members_hours::ask(match self {
            Self::Hours(count) => hours.give(count),
            Self::LeftOverToDoors(doors) => hours.left_to(doors),
        })
    }
}

/// The sentence that says where the order stands.
#[derive(Component)]
pub(super) struct Standing;

/// Our own organization, as the session knows it.
#[derive(SystemParam)]
pub(super) struct Ours<'w> {
    organizer: Option<Res<'w, OrganizerClient>>,
    session: Option<Res<'w, ObserverSession>>,
}

impl Ours<'_> {
    fn changed(&self) -> bool {
        let organizer = self.organizer.as_ref();
        let session = self.session.as_ref();
        organizer.is_some_and(DetectChanges::is_changed)
            || session.is_some_and(DetectChanges::is_changed)
    }

    fn hours(&self) -> Option<MembersHours> {
        members_hours::members_hours(self.organizer.as_deref()?, self.session.as_deref()?)
    }
}

/// Whether the two differ only in what the player picked, so the keys stay and the keyboard with them.
fn same_but_for_the_pick(drawn: &MembersHours, next: &MembersHours) -> bool {
    let picked = MembersHours {
        asked: next.asked,
        drafted: next.drafted,
        changeable: next.changeable,
        ..drawn.clone()
    };
    picked == *next
}

/// Draws the band where the game has the rule, and follows what the player picks.
pub(super) fn fill(
    mut commands: Commands,
    ours: Ours,
    (theme, fonts): (Res<Theme>, Res<InterfaceFonts>),
    columns: Query<(Entity, Ref<Column>)>,
    mut bands: Query<(Entity, &mut Band)>,
    mut keys: Query<(Entity, &Sets, &mut KeyKind, Has<InteractionDisabled>)>,
    mut standing: Query<&mut Text, With<Standing>>,
) {
    let Ok((column, opened)) = columns.single() else {
        return;
    };
    if !ours.changed() && !opened.is_added() {
        return;
    }
    let next = ours.hours();
    if let (Ok((_, mut band)), Some(next)) = (bands.single_mut(), &next) {
        if same_but_for_the_pick(&band.0, next) {
            for (key, sets, mut kind, shut) in &mut keys {
                kind.set_if_neq(kind_of(*sets, next));
                if next.changeable && shut {
                    commands.entity(key).remove::<InteractionDisabled>();
                } else if !next.changeable && !shut {
                    commands.entity(key).insert(InteractionDisabled);
                }
            }
            for mut words in &mut standing {
                words.set_if_neq(Text::new(next.standing()));
            }
            band.0 = next.clone();
            return;
        }
    }
    for (band, _) in &bands {
        commands.entity(band).despawn();
    }
    if let Some(next) = next {
        let print = Print {
            commands: &mut commands,
            theme: *theme,
            fonts: &fonts,
        };
        lay(print, column, next);
    }
}

fn kind_of(sets: Sets, hours: &MembersHours) -> KeyKind {
    if sets.stands(hours) {
        KeyKind::Primary
    } else {
        KeyKind::Plain
    }
}

fn lay(mut print: Print, column: Entity, hours: MembersHours) {
    let mut node = lay_out::file(SPACE_4);
    node.flex_shrink = 0.0;
    // It stands at the foot from the start, also while the sheet over it is still being read.
    node.margin.top = Val::Auto;
    let band = print.place(column, node);
    let rule = lay_out::high(Node::default(), RULE);
    print.commands.spawn((
        rule,
        themed::background(&print.theme, ColorToken::Print),
        Pickable::IGNORE,
        ChildOf(band),
    ));
    let head = print.place(band, lay_out::rank(SPACE_16));
    print.words(head, TypeStyle::BodySmStrong, ColorToken::PrintRed, TITLE);
    let words = hours.standing();
    let words = print.words(head, TypeStyle::Caption, ColorToken::Print, &words);
    print.commands.entity(words).insert(Standing);
    let plan = print.words(head, TypeStyle::Caption, ColorToken::Print, PLAN);
    print
        .commands
        .entity(plan)
        .insert(link::link(ColorToken::Print, ColorToken::PrintRed))
        .observe(
            |_: On<Activate>, mut actions: MessageWriter<OrganizerAction>| {
                actions.write(OrganizerAction::Open);
            },
        );
    let body = print.place(band, lay_out::rank(SPACE_16));
    let numbers = print.place(body, lay_out::wrapping(lay_out::rank(SPACE_8), SPACE_4));
    for stop in &hours.stops {
        number(&mut print, numbers, *stop, &hours);
    }
    left_over(&mut print, body, &hours);
    let program = hours.program.map(str::to_owned);
    for words in program.into_iter().chain(hours.gave_words()) {
        print.words(band, TypeStyle::Caption, ColorToken::PrintMuted, &words);
    }
    print.commands.entity(band).insert(Band(hours));
}

/// One number of hours, with what it brings and who leaves over it.
fn number(print: &mut Print, under: Entity, stop: Stop, hours: &MembersHours) {
    let place = print.place(under, lay_out::wide(lay_out::file(SPACE_2), STOP));
    press(print, place, &stop.name(), (Sets::Hours(stop.hours), hours));
    if hours.program.is_some() {
        return;
    }
    let leaves = if stop.crews == 0 {
        ColorToken::PrintMuted
    } else {
        ColorToken::PrintRed
    };
    let brings = stop.brings_words();
    print.words(place, TypeStyle::Caption, ColorToken::Print, &brings);
    print.words(place, TypeStyle::Caption, leaves, &stop.leaves_words());
}

/// What members do with the hours that nobody at work is left to hear.
fn left_over(print: &mut Print, under: Entity, hours: &MembersHours) {
    let place = print.place(under, lay_out::filling(lay_out::file(SPACE_2)));
    let choice = print.place(place, lay_out::rank(SPACE_8));
    print.words(
        choice,
        TypeStyle::BodySmStrong,
        ColorToken::Print,
        LEFT_OVER,
    );
    for (words, doors) in [(KEEP, false), (TO_DOORS, true)] {
        press(print, choice, words, (Sets::LeftOverToDoors(doors), hours));
    }
    let words = format!("{} {DOORS}", hours.left_over_words());
    print.words(place, TypeStyle::Caption, ColorToken::PrintMuted, &words);
}

fn press(print: &mut Print, under: Entity, words: &str, (sets, hours): (Sets, &MembersHours)) {
    let kind = kind_of(sets, hours);
    let key = key::key(print.commands, &print.theme, print.fonts, kind, words);
    let mut key = print.commands.entity(key);
    key.insert((sets, ChildOf(under))).observe(ask);
    if !hours.changeable {
        key.insert(InteractionDisabled);
    }
}

/// Puts what the key says in the draft of the plan.
fn ask(
    event: On<Activate>,
    keys: Query<&Sets>,
    ours: Ours,
    mut actions: MessageWriter<OrganizerAction>,
) {
    if let (Ok(sets), Some(hours)) = (keys.get(event.entity), ours.hours()) {
        actions.write(sets.action(&hours));
    }
}

#[cfg(test)]
#[path = "members_band_tests.rs"]
mod tests;
