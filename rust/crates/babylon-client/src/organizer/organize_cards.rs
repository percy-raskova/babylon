//! Where to organize, at a glance: one sentence that says where to start, then a card for each workplace of the
//! county, in the order the reading keeps (ADR360, ADR406 R5). A card says who of ours works there, whether we have
//! looked into the place and what a strike there would do once we have, and holds the two acts that can be drafted
//! there. What we have not looked into is said to be unknown (ADR360 R7).

use super::organize_sites::{self, Place};
use super::rule_boxes::{self, Rules};
use super::strike_cards::Chance;
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{board, strike_fund, OrganizerClient, OrganizerInspector};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::Navigation;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip;
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::{TooltipBodyRequested, TooltipSystems};
use babylon_interface::theme::{
    CardStock, ColorToken, Glyph, InterfaceFonts, PrintedStock, SheetLight, Theme,
};
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{OrganizerChoice, OrganizerInquiry, OrganizerStrikeTerms};
use bevy::prelude::*;

/// The width of a card: four stand in a row.
const WIDTH: f32 = 229.0;

const RULE: &str = "organize/rule/";

/// The rules of the two acts and of the order, each in a box over its heading.
const RULES: &Rules = &[
    (
        "Investigate",
        &[
            "Our organizer goes alone and asks how the place runs. From then on we know what a strike there would cost the employer and the strikers.",
            "A contact at a place we looked into in an earlier period also puts our demand there, a raise of one step for those who join.",
        ],
    ),
    (
        "Organize here",
        &[
            "We invite the households paid there that are ready to act with us. Those that join are our members there, and then we can call a strike there.",
            "They're as ready as people at our own workplace are, so agitate at ours first.",
        ],
    ),
    (
        "What members do there",
        &[
            "Each period they talk to the people they work beside, who then weigh joining us.",
            "They do it in the open, so City PD may record it as one public act a period.",
        ],
    ),
    (
        "The order of the cards",
        &[
            "Places we know come first, then those that just cut pay.",
            "The rest go by their published books: those that take the most for each dollar of pay come first, since a strike costs them the most.",
        ],
    ),
];

/// A workplace of the county, as its card shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Card {
    workplace: OrganizerStrikeTerms,
    name: String,
    /// What a strike there would do, where we know.
    chance: Option<Chance>,
    lines: Vec<(Glyph, String)>,
}

/// What the board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    lead: String,
    cost: String,
    cards: Vec<Card>,
}

#[cfg(test)]
impl Shown {
    /// Every word of the board, a card to a line.
    pub(super) fn words(&self) -> String {
        let mut words = vec![self.lead.clone(), self.cost.clone()];
        words.extend(self.cards.iter().map(|card| {
            let lines: Vec<_> = card.lines.iter().map(|(_, line)| line.as_str()).collect();
            format!("{}: {}", card.name, lines.join(" "))
        }));
        words.join("\n")
    }
}

/// The part of a label after the county, where every workplace is in the same one: the board names the county once.
fn short<'a>(places: &[Place], name: &'a str) -> &'a str {
    let county = |name: &str| name.split_once(": ").map(|(county, _)| county.to_owned());
    let here = county(name);
    if here.is_some() && places.iter().all(|place| county(&place.name) == here) {
        name.split_once(": ").map_or(name, |(_, rest)| rest)
    } else {
        name
    }
}

fn card(view: &OrganizerView, places: &[Place], place: &Place) -> Card {
    let mut lines = Vec::new();
    if let Some(members) = place.members {
        lines.push((Glyph::People, organize_sites::with_us(members)));
    }
    lines.push(match (&place.known, place.disclosed) {
        (Some((_, verdict)), _) => (Glyph::Barricade, format!("{verdict}.")),
        (None, true) => (
            Glyph::Lens,
            "Nobody there was paid a wage last period, so there's no forecast.".into(),
        ),
        (None, false) => (Glyph::Lens, "We haven't looked into it.".into()),
    });
    if let Some(cut) = super::pay_cuts::card_line(view, place.workplace) {
        lines.push((Glyph::Coin, cut));
    }
    if let Some(demand) = super::organizing_demand::card_line(view, place.workplace) {
        lines.push((Glyph::Megaphone, demand));
    }
    Card {
        workplace: place.workplace,
        name: short(places, &place.name).into(),
        chance: place.known.as_ref().map(|(chance, _)| *chance),
        lines,
    }
}

/// The board in one sentence: where to go next.
fn lead(view: &OrganizerView) -> String {
    if let Some(place) = organize_sites::known_win(view) {
        return format!("A strike could win at {place}. Organize there, and we can call it.");
    }
    organize_sites::first_to_investigate(view).map_or_else(
        || "We've looked into every workplace here, and a strike would win at none of them now.".into(),
        |place| {
            format!("Start with {place}. Investigate it, and we'll know whether a strike there could win.")
        },
    )
}

/// What the board shows of the live period, or `None` where there is nowhere else to organize.
pub(super) fn shown(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    let view = strike_fund::live_view(client, session)?;
    let places = organize_sites::places(view);
    (!places.is_empty()).then(|| Shown {
        lead: lead(view),
        cost: format!(
            "Investigating takes {} of our organizer-hours, and organizing takes {}.",
            view.inquiry_hours, view.contact_hours
        ),
        cards: places
            .iter()
            .map(|place| card(view, &places, place))
            .collect(),
    })
}

/// The board, laid again when what it shows changes. Drafting an act changes the draft and not the view, so it lays
/// nothing again and the pressed control keeps focus.
#[derive(Component, Default)]
pub(super) struct Head {
    laid: Option<Shown>,
}

/// Spawns the empty board above the reading, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::OrganizeSites),
        Head::default(),
    ));
}

fn lay(
    position: Navigation,
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    mut heads: Query<(Entity, &mut Head)>,
    mut commands: Commands,
) {
    if position.inspector() != OrganizerInspector::OrganizeSites {
        return;
    }
    let shown = shown(&client, &session);
    for (entity, mut head) in &mut heads {
        if head.laid == shown {
            continue;
        }
        head.laid.clone_from(&shown);
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|head| {
                if let Some(shown) = &shown {
                    lay_head(head, shown);
                }
            });
    }
}

fn lay_head(head: &mut ChildSpawnerCommands, shown: &Shown) {
    head.spawn(ui::text(organize_sites::QUESTION, 14.0, theme::GRAY));
    head.spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
        .insert(ObserverFontRole::Display);
    rule_boxes::headings(head, RULE, RULES);
    head.spawn(ui::text(&shown.cost, 14.0, theme::GRAY));
    head.spawn(ui::row()).with_children(|cards| {
        for card in &shown.cards {
            lay_card(cards, card);
        }
    });
}

/// One workplace, with the two acts that can be drafted there under it.
fn lay_card(cards: &mut ChildSpawnerCommands, card: &Card) {
    let light = if card.chance.is_some() {
        SheetLight::Lit
    } else {
        SheetLight::Shaded
    };
    cards
        .spawn(lay_out::wide(lay_out::file(6.0), WIDTH))
        .with_children(|place| {
            place
                .spawn((
                    lay_out::printed(
                        lay_out::upright(lay_out::file(6.0), 120.0),
                        CardStock::Index,
                    ),
                    PrintedStock {
                        stock: CardStock::Index,
                        light,
                    },
                    Name::new(card.name.clone()),
                    DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
                ))
                .with_children(|sheet| face(sheet, card));
            place.spawn(ui::row()).with_children(|acts| {
                ui::button(
                    acts,
                    "Investigate",
                    OrganizerAction::Choose(OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(
                        card.workplace,
                    ))),
                );
                ui::button(
                    acts,
                    "Organize here",
                    OrganizerAction::Choose(OrganizerChoice::OrganizeAt {
                        workplace: card.workplace,
                    }),
                );
            });
        });
}

fn face(sheet: &mut ChildSpawnerCommands, card: &Card) {
    let ink = if card.chance == Some(Chance::Wins) {
        theme::play(ColorToken::PrintRed)
    } else {
        theme::PRINT
    };
    sheet
        .spawn(ui::text(&card.name, 17.0, ink))
        .insert(ObserverFontRole::Display);
    for (glyph, line) in &card.lines {
        sheet.spawn(lay_out::rank(6.0)).with_children(|row| {
            row.spawn(board::glyph(*glyph, 20.0));
            row.spawn(lay_out::filling(lay_out::file(0.0)))
                .with_child(ui::text(line, 13.0, theme::PRINT));
        });
    }
}

fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
) {
    for request in requests.read() {
        if let Some(composed) = rule_boxes::told(&request.key, RULE, RULES) {
            tooltip::spawn_body(&mut commands, *theme, &fonts, request.body, &composed);
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, lay.in_set(ObserverSet::Paint));
}

/// Fills the boxes, where the client shows any.
pub(super) fn install_tips(app: &mut App) {
    tooltip::install(app);
    app.add_systems(Update, fill_bodies.after(TooltipSystems::Step));
}

/// The acts the board's cards hold, for a test to press.
#[cfg(test)]
pub(super) fn shown_acts(world: &mut World) -> Vec<OrganizerChoice> {
    let mut stack: Vec<Entity> = world
        .query_filtered::<Entity, With<Head>>()
        .iter(world)
        .collect();
    let mut acts = Vec::new();
    while let Some(entity) = stack.pop() {
        if let Some(ActionButton(OrganizerAction::Choose(choice))) =
            world.get::<ActionButton>(entity)
        {
            acts.push(*choice);
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter());
        }
    }
    acts
}
