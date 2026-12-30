//! The board of the land (ADR440, ADR441, ADR511): a sentence on what the country's fields lost, a card for the
//! members' common land with its order, one for the country as a whole, a card for the state we organize in and for the most worn, one for each state
//! whose wells have fallen furthest, and one for each place abroad whose soil this country eats from.

use super::land::{self, ONE};
use super::rule_boxes::{self, Rules};
use super::sheets::{self, Ink, Sheet, FOUR_IN_A_ROW};
use super::ui::{self, DetailControls, OrganizerAction};
use super::{campaign, presentation, strike_fund, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip;
use babylon_interface::kit::{TooltipBodyRequested, TooltipSystems};
use babylon_interface::theme::{CardStock, Glyph, InterfaceFonts, Theme};
use babylon_persistence::runtime_session::{LandPage, LandPlace, OrganizerView};
use babylon_practice_contract::{OrganizerChoice, OrganizerCommonLand, OrganizerMemberHours};
use bevy::prelude::*;

const RULE: &str = "land/rule/";

/// What the rules say, each in a box over its heading (ADR440, ADR441, ADR511).
const RULES: &Rules = &[
    (
        "How soil wears",
        &[
            "Soil forms so slowly that what the fields lose is gone for anyone alive.",
            "Farming that takes it faster wears it thin, and thin soil yields a little less for the same work, here and abroad.",
            "Land that is worked less hard wears less, and land that is worked harder wears faster.",
        ],
    ),
    (
        "What common land does",
        &[
            "An hour of our members saves the soil that an hour of farm work wears away, and grows food for neighbors who go without.",
            "They invite nobody at work meanwhile. The order stands until we bring them back.",
        ],
    ),
    (
        "How wells run dry",
        &[
            "Farms in nine states pump water out of the ground, most of them faster than rain puts it back. The harvest that needed the lost water then takes more work.",
            "Each figure is a whole state's average, so its driest counties run out first.",
            "Nobody publishes how much well water the other states have left.",
        ],
    ),
];

/// How many of the country's most worn places the board lays, beside the one we organize in.
const WORST: usize = 5;

/// How many states' wells the board lays, the emptiest first.
const EMPTIEST: usize = 4;

/// What the board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Shown {
    lead: String,
    home: Vec<Sheet>,
    wells: Vec<Sheet>,
    abroad: Vec<Sheet>,
}

/// Whether the place's soil has worn by as much as a card can show.
const fn worn(place: &LandPlace) -> bool {
    place.tons_lost > 0 || ONE.saturating_sub(place.soil_ppb) >= ONE / 1_000
}

/// One place: the soil it has left, what its fields lost, and what that does to the work of a harvest.
fn place_card(place: &LandPlace) -> Sheet {
    let name = land::place_name(place.code);
    let ours = place.code == land::MICHIGAN;
    let mut card = Sheet::named(
        CardStock::Index,
        if ours {
            format!("{name}, where we are")
        } else {
            name.to_owned()
        },
    );
    card.lines.push((
        Glyph::Hourglass,
        match land::percent(place.soil_ppb, ONE).as_str() {
            _ if place.soil_ppb == ONE => "All of its soil is left.".into(),
            "100.0%" => "Nearly all of its soil is left.".into(),
            left => format!("{left} of its soil is left."),
        },
    ));
    let years = place.tons_lost.checked_div(place.formed_tons).unwrap_or(0);
    card.lines.push((
        Glyph::Crate,
        match (place.tons_lost, years) {
            (0, _) => "Its fields lost no soil in the period.".into(),
            (lost, 0 | 1) => format!("Its fields lost {} in the period.", land::tons(lost.into())),
            (lost, years) => format!(
                "Its fields lost {} in the period. That takes {years} years to form.",
                land::tons(lost.into())
            ),
        },
    ));
    if place.abroad() && place.tons_lost > 0 {
        card.lines.push((
            Glyph::Bowl,
            match land::percent(place.tons_lost_for_others, place.tons_lost).as_str() {
                _ if place.tons_lost_for_others == 0 => {
                    "None of that was lost to feed this country.".into()
                }
                "0.0%" => "Almost none of that was lost to feed this country.".into(),
                part => format!("{part} of that was lost to feed this country."),
            },
        ));
    }
    if place.hours_factor_ppb >= ONE + ONE / 1_000 {
        card.lines.push((
            Glyph::Clock,
            format!(
                "The same food takes {} more work.",
                land::percent(place.hours_factor_ppb - ONE, ONE)
            ),
        ));
    }
    card
}

/// The country as a whole: what its worn soil does to the work of a harvest, and what its food costs others.
fn country_card(page: &LandPage) -> Sheet {
    let mut card = Sheet::named(CardStock::Index, "This country");
    card.lines = vec![
        (Glyph::Clock, land::more_work(land::home(page).hours_factor)),
        (Glyph::Bowl, land::cost_abroad(page)),
    ];
    card
}

/// One state's wells: the water they have left of what they opened with, and how much of the harvest needs it.
fn wells_card(place: &LandPlace, left: u64) -> Sheet {
    let mut card = Sheet::named(CardStock::Index, land::place_name(place.code));
    card.lines.push((
        Glyph::Hourglass,
        match land::percent(left, ONE).as_str() {
            "100.0%" => "Nearly all of its well water is left.".into(),
            left => format!("{left} of its well water is left."),
        },
    ));
    card.lines.push((
        Glyph::Bowl,
        format!(
            "{} of its harvest needs that water.",
            land::percent(place.wells_loss_bps, 10_000)
        ),
    ));
    card
}

/// The states whose wells have fallen, the emptiest first.
fn wells(page: &LandPage) -> Vec<Sheet> {
    let mut fallen: Vec<_> = page
        .places
        .iter()
        .filter_map(|place| Some((place.wells_ppb?, place)))
        .filter(|(left, _)| *left < ONE)
        .collect();
    fallen.sort_by_key(|(left, place)| (*left, place.code));
    fallen
        .into_iter()
        .take(EMPTIEST)
        .map(|(left, place)| wells_card(place, left))
        .collect()
}

/// The members' common land: what it takes and gives, and the order that would change it.
fn common_card(
    client: &OrganizerClient,
    view: &OrganizerView,
    common: OrganizerCommonLand,
    page: &LandPage,
) -> Sheet {
    let mut card = Sheet::named(CardStock::Ticket, "Common land");
    if common.ordered {
        card.ink = Ink::Red;
        card.lines.push((
            Glyph::Escort,
            "Our members tend it until we bring them back.".into(),
        ));
    } else {
        card.lines.push((
            Glyph::People,
            "Our members could tend it. That saves soil and feeds neighbors who go without.".into(),
        ));
    }
    if common.hours > 0 {
        card.lines.push((
            Glyph::Clock,
            format!(
                "They gave it {} hours. What they save and grow shows within two periods.",
                human_numbers::grouped(common.hours.into())
            ),
        ));
    }
    if let Some(place) = page
        .places
        .iter()
        .find(|place| place.common_food > 0 || place.acres_kept > 0)
    {
        card.lines.push((
            Glyph::Shield,
            format!(
                "They kept {} acres in {} from wearing and saved {} of soil.",
                human_numbers::grouped(place.acres_kept.into()),
                land::place_name(place.code),
                land::tons(place.tons_kept.into())
            ),
        ));
        card.lines.push((
            Glyph::Bowl,
            format!(
                "They grew {} units of food, for neighbors who would have gone without.",
                human_numbers::grouped(place.common_food.into())
            ),
        ));
    }
    let (to, words) = if common.ordered {
        (OrganizerMemberHours::Workplaces, "Bring them back to work")
    } else {
        (OrganizerMemberHours::CommonLand, "Tend common land")
    };
    let choice = OrganizerChoice::SendMembers { to };
    match campaign::refusal(client, view, choice) {
        None => card
            .acts
            .push((words.into(), OrganizerAction::Choose(choice))),
        Some(refusal) => card
            .lines
            .push((Glyph::Lock, presentation::refusal(refusal).into())),
    }
    card
}

/// What the country's fields lost, against what can form in the same time.
fn lead(page: &LandPage) -> String {
    let home = land::home(page);
    if home.lost == 0 {
        return "This country's fields lost no soil in the period.".into();
    }
    format!(
        "This country's fields lost {} of soil in the period, and {} can form in that time.",
        land::tons(home.lost),
        land::tons(home.returns)
    )
}

fn shown_of(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    let view = strike_fund::live_view(client, session)?;
    let page = land::page_at(client, session.viewed_tick)?;
    let (mut abroad, mut home): (Vec<&LandPlace>, Vec<&LandPlace>) =
        page.places.iter().partition(|place| place.abroad());
    // The state we organize in stands first, and then the most worn.
    home.retain(|place| worn(place) || place.code == land::MICHIGAN);
    home.sort_by_key(|place| (place.code != land::MICHIGAN, place.soil_ppb, place.code));
    home.truncate(1 + WORST);
    abroad.retain(|place| worn(place));
    abroad.sort_by_key(|place| (place.soil_ppb, place.code));
    Some(Shown {
        lead: lead(page),
        home: view
            .common_land
            .map(|common| common_card(client, view, common, page))
            .into_iter()
            .chain([country_card(page)])
            .chain(home.into_iter().map(place_card))
            .collect(),
        wells: wells(page),
        abroad: abroad.into_iter().map(place_card).collect(),
    })
}

/// The board, laid again when what it shows changes.
#[derive(Component, Default)]
struct Board {
    laid: Option<Shown>,
}

/// Spawns the board above the reading, empty, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Land),
        Board::default(),
    ));
}

fn lay(
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    mut boards: Query<(Entity, &mut Board)>,
    mut commands: Commands,
) {
    let shown = shown_of(&client, &session);
    for (entity, mut board) in &mut boards {
        if board.laid == shown {
            continue;
        }
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|board| {
                if let Some(shown) = &shown {
                    lay_board(board, shown);
                }
            });
        board.laid.clone_from(&shown);
    }
}

fn lay_board(board: &mut ChildSpawnerCommands, shown: &Shown) {
    board.spawn(ui::text(land::QUESTION, 14.0, theme::GRAY));
    board
        .spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
        .insert(ObserverFontRole::Display);
    rule_boxes::headings(board, RULE, RULES);
    sheets::lay(board, FOUR_IN_A_ROW, &shown.home);
    for (heading, cards) in [
        ("The emptiest wells", &shown.wells),
        ("The land abroad", &shown.abroad),
    ] {
        if !cards.is_empty() {
            board
                .spawn(ui::text(heading, 20.0, theme::PAPER))
                .insert(ObserverFontRole::Display);
            sheets::lay(board, FOUR_IN_A_ROW, cards);
        }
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

/// Fills the boxes over the rules' headings, where the client shows any.
pub(super) fn install_tips(app: &mut App) {
    tooltip::install(app);
    app.add_systems(Update, fill_bodies.after(TooltipSystems::Step));
}

/// The board's words, its lead first and then a card each, and the orders it offers, for a test to read.
#[cfg(test)]
pub(super) fn told(
    client: &OrganizerClient,
    session: &ObserverSession,
) -> Option<(Vec<String>, Vec<OrganizerChoice>)> {
    let shown = shown_of(client, session)?;
    let cards = || shown.home.iter().chain(&shown.wells).chain(&shown.abroad);
    let words = std::iter::once(shown.lead.clone())
        .chain(cards().map(Sheet::words))
        .collect();
    let orders = cards()
        .flat_map(|card| &card.acts)
        .filter_map(|(_, act)| match act {
            OrganizerAction::Choose(choice) => Some(*choice),
            _ => None,
        })
        .collect();
    Some((words, orders))
}
