//! Where to organize, at a glance: one sentence that says where to start, then a card for each workplace of the
//! county, in the order the reading keeps (ADR360, ADR406 R5). A card says who of ours works there, whether we have
//! looked into the place and what a strike there would do once we have, and holds the two acts that can be drafted
//! there. What we have not looked into is said to be unknown (ADR360 R7).

use super::organize_sites::{self, Place};
use super::rule_boxes::{self, Rules};
use super::sheets::{self, Ink, Sheet, FOUR_IN_A_ROW};
use super::strike_cards::Chance;
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{strike_fund, OrganizerClient, OrganizerInspector};
use crate::class_graph::read;
use crate::glance::named::Names;
use crate::navigation::Navigation;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip;
use babylon_interface::kit::{TooltipBodyRequested, TooltipSystems};
use babylon_interface::theme::{CardStock, Glyph, InterfaceFonts, SheetLight, Theme};
use babylon_persistence::runtime_session::{OrganizerView, PeopleThere};
use babylon_practice_contract::{OrganizerChoice, OrganizerInquiry};
use bevy::prelude::*;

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
            "Investigate first too. Where we haven't, we ask for no raise, and people have less reason to join.",
        ],
    ),
    (
        "Who can be won",
        &[
            "An hour's pay here buys most workers more hours of the world's labour than they give for it. They have something to lose, so meeting them isn't enough.",
            "Those left out of the benefits of imperialism have nothing to lose. Once we've come through a fight with the police, the ones our members meet at work come over.",
            "We count them from the pay that employers report, so people paid off the books or under the legal minimum aren't in it. There are more than we count.",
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
            "The place the headline names comes first, then those we know, then those that just cut pay.",
            "The rest go by their published books: those that take the most for each dollar of pay come first, since a strike costs them the most.",
        ],
    ),
];

/// What the board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    lead: String,
    /// The home crew and the largest group missed by the transfer.
    crews: Vec<String>,
    cost: String,
    cards: Vec<Sheet>,
}

#[cfg(test)]
impl Shown {
    /// Every word of the board, a card to a line.
    pub(super) fn words(&self) -> String {
        let mut words = vec![self.lead.clone()];
        words.extend(self.crews.iter().cloned());
        words.push(self.cost.clone());
        words.extend(self.cards.iter().map(Sheet::words));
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

/// What we know of a strike there: the forecast, or why there is none.
fn verdict(view: &OrganizerView, place: &Place) -> (Glyph, String) {
    match (&place.known, place.disclosed) {
        (Some((_, verdict)), _) => (Glyph::Barricade, format!("{verdict}.")),
        (None, true) => (Glyph::Lens, super::strike_sites::no_forecast(view).into()),
        (None, false) => (
            Glyph::Lens,
            "We haven't looked into it, so we'd ask for no raise there.".into(),
        ),
    }
}

fn card(view: &OrganizerView, places: &[Place], place: &Place) -> Sheet {
    let mut lines = Vec::new();
    if let Some(members) = place.members {
        lines.push((Glyph::People, organize_sites::with_us(members)));
    }
    if let Some(there) = &place.people {
        lines.push((Glyph::Factory, organize_sites::left_out(there)));
        lines.extend(organize_sites::met(there).map(|met| (Glyph::Speech, met)));
    }
    let contract = super::strike_sites::contract_at(view, place.workplace);
    if let Some(contract) = contract {
        lines.push((
            Glyph::Barricade,
            format!(
                "We won {} more an hour there, through period {}.",
                crate::human_numbers::money(contract.rise_micros_per_hour),
                contract.last_period
            ),
        ));
    }
    // The forecast at a place under contract says only that we have won there, which the line above says better.
    if contract.is_none() || place.known.is_none() {
        lines.push(verdict(view, place));
    }
    if let Some(why) = &place.why_not {
        lines.push((Glyph::Coin, why.clone()));
    }
    if let Some(cut) = super::pay_cuts::card_line(view, place.workplace) {
        lines.push((Glyph::Coin, cut));
    }
    if let Some(there) = super::militia::line(view, place.workplace) {
        lines.push((Glyph::Flag, there));
    }
    if let Some(line) =
        contract.and_then(|contract| super::strike_sites::bargaining_line(view, contract))
    {
        lines.push((Glyph::Megaphone, line));
    } else if let Some(demand) = super::organizing_demand::card_line(view, place.workplace) {
        lines.push((Glyph::Megaphone, demand));
    }
    let chance = place.known.as_ref().map(|(chance, _)| *chance);
    let choose = |choice| OrganizerAction::Choose(choice);
    Sheet {
        light: if chance.is_some() {
            SheetLight::Lit
        } else {
            SheetLight::Shaded
        },
        ink: if chance == Some(Chance::Wins) {
            Ink::Red
        } else {
            Ink::Black
        },
        names: Some(Names::workplace(place.workplace.site_id, read::wayne())),
        lines,
        acts: vec![
            (
                "Investigate".into(),
                choose(OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(
                    place.workplace,
                ))),
            ),
            (
                "Organize here".into(),
                choose(OrganizerChoice::OrganizeAt {
                    workplace: place.workplace,
                }),
            ),
        ],
        ..Sheet::named(CardStock::Index, short(places, &place.name))
    }
}

/// The county's workplaces as the cards lie: the one the headline names first, so that its controls are in sight,
/// then the reading's order.
fn places(view: &OrganizerView, people: &[PeopleThere]) -> (Vec<Place>, Option<String>) {
    let mut places = organize_sites::places(view, people);
    // Contracts are kept in workplace order. A last chance to make contact comes first.
    let deadline = view
        .won_contracts
        .iter()
        .filter_map(|contract| {
            let action = super::strike_sites::bargaining_contact(view, contract)?;
            let index = places
                .iter()
                .position(|row| row.workplace == contract.workplace())?;
            Some((contract.last_period, index, action))
        })
        .min_by_key(|(last, _, _)| *last);
    if let Some((last, index, action)) = deadline {
        places[..=index].rotate_right(1);
        let headline = format!(
            "Bargaining at {} runs through period {last}. {action} {}",
            places[0].name,
            super::strike_sites::RENEWS
        );
        return (places, Some(headline));
    }
    let named =
        organize_sites::known_win(view).or_else(|| organize_sites::first_to_investigate(view));
    if let Some(at) = places
        .iter()
        .position(|place| Some(&place.name) == named.as_ref())
    {
        places[..=at].rotate_right(1);
    }
    (places, None)
}

/// The board in one sentence: where to go next.
fn lead(view: &OrganizerView) -> String {
    if let Some(place) = organize_sites::known_win(view) {
        return format!("A strike could win at {place}. Organize there, and we can call it.");
    }
    organize_sites::first_to_investigate(view).map_or_else(
        || {
            "We've looked into every workplace here, and a strike would win at none of them now."
                .into()
        },
        |place| {
            if super::strike_sites::none_wins(view) {
                format!("No strike we know of would win now. Look into {place} next.")
            } else {
                format!("Look into {place} next.")
            }
        },
    )
}

/// Why the headline names that place, where it is one we haven't looked into: its published books, which promise
/// nothing of a strike there.
fn why_there(view: &OrganizerView) -> &'static str {
    if organize_sites::known_win(view).is_some()
        || organize_sites::first_to_investigate(view).is_none()
    {
        return "";
    }
    "By its books it takes the most for each dollar of pay, so a strike would cost it the most. Whether one would win, we only learn by looking.\n"
}

/// What the board shows of the live period, or `None` where there is nowhere else to organize.
pub(super) fn shown(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    let view = strike_fund::live_view(client, session)?;
    let (places, deadline) = places(view, &client.people_there);
    let (headline, why) =
        deadline.map_or_else(|| (lead(view), why_there(view)), |message| (message, ""));
    (!places.is_empty()).then(|| Shown {
        lead: headline,
        crews: organize_sites::our_crew(view, &client.people_there)
            .into_iter()
            .chain(organize_sites::most_left_out(view, &client.people_there))
            .collect(),
        cost: format!(
            "{}Investigating takes {} of our organizer-hours, and organizing takes {}.{}",
            why,
            view.inquiry_hours,
            view.contact_hours,
            super::act_costs::invites(view).map_or_else(String::new, |uses| format!(" {uses}"))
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
    for line in &shown.crews {
        head.spawn(ui::text(line, 16.0, theme::PAPER));
    }
    rule_boxes::headings(head, RULE, RULES);
    head.spawn(ui::text(&shown.cost, 15.0, theme::PAPER));
    sheets::lay(head, FOUR_IN_A_ROW, &shown.cards);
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
