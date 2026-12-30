//! The board of tenants and landlords (ADR430, ADR434): a sentence on whose tenants to meet, or on the strike that
//! stands, and a card for each landlord the player can organize against, nearest to a win first. The whole county and
//! the landlords who are too many to meet stand on cards of their own below.
//!
//! Everything on a card is what the public can see. How many homes make a landlord give way is the engine's own count.

use std::fmt::Write as _;

use super::rule_boxes::{self, Rules};
use super::sheets::{self, Ink, Sheet, FOUR_IN_A_ROW};
use super::tenants;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{
    owners, presentation, strike_fund, without_homes, OrganizerClient, OrganizerInspector,
};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip;
use babylon_interface::kit::{TooltipBodyRequested, TooltipSystems};
use babylon_interface::theme::{CardStock, Glyph, InterfaceFonts, Theme};
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{
    OrganizerChoice, OrganizerCountyLandlord, OrganizerLandlord, OrganizerRentStrikeEnd,
};
use bevy::prelude::*;

const RULE: &str = "tenants/rule/";

/// What the rules say, each in a box over its heading (ADR430, ADR434).
const RULES: &Rules = &[
    (
        "How a rent strike wins",
        &[
            "The homes in the tenants' committee put their rent aside instead of paying it.",
            "A landlord keeps some money in hand and pays its lender out of the rent. Once it can't, it gives way: it cuts the rent, and from then on it rents to people with an eviction on record.",
            "One that owes nobody can wait for the court, which in the end orders the rent paid over.",
        ],
    ),
    (
        "Where the count comes from",
        &[
            "Each period the game plays a strike out for every landlord, by the rules that decide a real one and with the money the landlord has then.",
            "The count is the fewest homes that win. It says how things stand now, and it moves as homes fill and empty.",
        ],
    ),
    (
        "How an owner loses a home",
        &[
            "An owner with a loan has four or five periods after a missed payment, a notice, and then the sale.",
            "After it they have six months or a year to buy the home back before the officers come.",
        ],
    ),
    (
        "How people find a home again",
        &[
            "Whoever is put out finds money again, saves two periods' rent and then looks for a home. Until then each household loses hours it has for nothing else.",
            "Landlords read an eviction off the record for seven years, and many rent to nobody who has one.",
            "The count opens with everyone found without a home. Only evictions and foreclosures add to it here, so it falls at first.",
        ],
    ),
];

/// What the board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub(super) lead: String,
    pub(super) cards: Vec<Sheet>,
    /// The county as a whole, and each kind of landlord that is too many to meet one by one.
    pub(super) rest: Vec<Sheet>,
}

/// What stands over the landlords nobody can meet one by one.
const REST: &str = "The county's other landlords, too many to organize against one by one";

/// Whether the tenants' committee there is as large as the count that wins.
fn ready(row: &OrganizerLandlord) -> bool {
    row.homes_to_win
        .is_some_and(|needed| row.organized > 0 && row.organized >= needed)
}

/// Where a landlord's card stands: a strike first, then the landlord whose committee lacks the fewest homes.
fn place(row: Option<&OrganizerLandlord>) -> (bool, u64) {
    let striking = row.is_some_and(|row| row.striking > 0);
    let lacking = row
        .and_then(|row| Some(row.homes_to_win?.saturating_sub(row.organized)))
        .unwrap_or(u64::MAX);
    (!striking, lacking)
}

/// How things stand in a sentence: the strikes, then whom to meet.
fn lead(view: &OrganizerView) -> String {
    if view.landlords.is_empty() {
        return "Rents, debts and evictions show once the first period closes.".into();
    }
    if let Some(strike) = view.landlords.iter().find_map(|row| {
        (row.striking > 0)
            .then(|| tenants::strike_news(&tenants::homes_name(view, row.landlord), row))
            .flatten()
    }) {
        return strike;
    }
    if tenants::just_called(view).is_some() {
        return tenants::our_strike(view).unwrap_or_default();
    }
    tenants::ready_committee(view)
        .or_else(|| tenants::whom_to_meet(view))
        .unwrap_or_else(|| {
            "As things stand, no rent strike here would make a landlord give way.".into()
        })
}

/// What the card says of a strike that was just called, before any of its homes has put rent aside.
const CALLED: &str = "A rent strike is called. Its homes put their rent aside from this period on.";

/// How a strike there stands or ended.
fn strike(row: &OrganizerLandlord) -> Option<(Glyph, String)> {
    if let Some(end) = row.strike_end {
        return Some(match end {
            OrganizerRentStrikeEnd::Won => (
                Glyph::Flag,
                "The tenants won. The landlord gave way, cut the rent and rents to anyone.".into(),
            ),
            OrganizerRentStrikeEnd::Lost => (
                Glyph::Scroll,
                "The court ruled for the landlord, and it has the rent put aside.".into(),
            ),
            OrganizerRentStrikeEnd::Ended => (
                Glyph::TurnBack,
                "The strike was ended, and the landlord has the rent put aside.".into(),
            ),
        });
    }
    (row.striking > 0).then(|| {
        (
            Glyph::Barricade,
            format!(
                "Rent strike: {} have put {} aside in {}.",
                tenants::homes(row.striking),
                human_numbers::currency_to_dollar(row.withheld_micros),
                match row.strike_periods {
                    1 => "1 period".to_owned(),
                    periods => format!("{periods} periods"),
                }
            ),
        )
    })
}

/// What the public knows of a landlord, a line for each thing that bears on a strike.
fn lines(row: &OrganizerLandlord) -> Vec<(Glyph, String)> {
    let mut lines: Vec<_> = strike(row).into_iter().collect();
    if let Some(needed) = row.homes_to_win {
        lines.push((
            Glyph::Flag,
            format!(
                "It has to give way if {} hold back rent.",
                tenants::homes(needed)
            ),
        ));
    }
    lines.push((
        Glyph::People,
        match row.organized {
            0 => "No home is in the tenants' committee yet.".into(),
            1 => "1 home is in the tenants' committee.".into(),
            many => format!("{} are in the tenants' committee.", tenants::homes(many)),
        },
    ));
    lines.push(let_at(row, "its"));
    lines.push((
        Glyph::Coin,
        if row.receiver {
            "Its lender has taken the rents.".into()
        } else if let Some(needs) = tenants::homes_its_lender_needs(row) {
            format!("Its mortgage takes the rent of {}.", tenants::homes(needs))
        } else {
            "It owes no lender, so it can wait for the court.".into()
        },
    ));
    lines.push((Glyph::Door, behind(row, "It")));
    if row.closed_to_a_record > 0 {
        lines.push((
            Glyph::Lock,
            format!(
                "It lets {} to nobody with an eviction on record.",
                tenants::homes(row.closed_to_a_record)
            ),
        ));
    }
    lines
}

/// How many homes the landlord lets, and at what rent.
fn let_at(row: &OrganizerLandlord, whose: &str) -> (Glyph, String) {
    (
        Glyph::House,
        format!(
            "{} of {whose} {} are let, at {} a period.",
            human_numbers::grouped(row.let_homes.into()),
            tenants::homes(row.homes),
            human_numbers::currency_to_dollar(row.sitting_rent_micros)
        ),
    )
}

/// How many homes are behind on rent.
fn owing(count: u64) -> String {
    match count {
        0 => "No home is behind on rent.".into(),
        1 => "1 home is behind on rent.".into(),
        many => format!("{} are behind on rent.", tenants::homes(many)),
    }
}

/// Who is behind on rent there, and whom the landlord put out in the period.
fn behind(row: &OrganizerLandlord, who: &str) -> String {
    let mut words = owing(row.behind);
    if row.filed > 0 {
        let _ = write!(
            words,
            " {who} filed to evict from {}.",
            tenants::homes(row.filed)
        );
    }
    if row.evicted > 0 {
        let _ = write!(
            words,
            " The court's officers put {} out.",
            tenants::households(row.evicted)
        );
    }
    if row.stopped > 0 {
        let _ = write!(
            words,
            " People stood at the doors, and they left {} alone.",
            tenants::homes(row.stopped)
        );
    }
    words
}

/// The act that stands at the doors the court's officers come to.
fn doors(view: &OrganizerView, landlord: u64) -> (String, OrganizerChoice) {
    (
        format!("Stand at the doors · {} hours", view.contact_hours),
        OrganizerChoice::StandAtDoors { at: landlord },
    )
}

/// One landlord: what is known of it, and what we can do at its homes now.
fn card(
    view: &OrganizerView,
    landlord: &OrganizerCountyLandlord,
    row: Option<&OrganizerLandlord>,
) -> Sheet {
    let mut card = Sheet::named(CardStock::Bill, &landlord.label);
    let called = tenants::just_called(view) == Some(landlord.landlord);
    if let Some(row) = row {
        let won = row.strike_end == Some(OrganizerRentStrikeEnd::Won);
        if row.striking > 0 || won || ready(row) {
            card.ink = Ink::Red;
        }
        card.lines = lines(row);
        if called {
            card.lines.insert(0, (Glyph::Barricade, CALLED.into()));
        }
    } else {
        card.lines.push((
            Glyph::Hourglass,
            "Nothing is known of it before the first period closes.".into(),
        ));
    }
    let id = landlord.landlord;
    let hours = view.contact_hours;
    for (label, choice) in [
        (
            format!("Meet the tenants · {hours} hours"),
            OrganizerChoice::MeetTenants { landlord: id },
        ),
        (
            format!("Call a rent strike · {hours} hours"),
            OrganizerChoice::CallRentStrike { landlord: id },
        ),
        (
            "End the rent strike".to_owned(),
            OrganizerChoice::EndRentStrike { landlord: id },
        ),
        doors(view, id),
    ] {
        if called && matches!(choice, OrganizerChoice::CallRentStrike { .. }) {
            continue;
        }
        match tenants::refusal(view, choice) {
            None => card.acts.push((label, OrganizerAction::Choose(choice))),
            // The committee's line says already that no strike can be called, and where none stands none can be ended.
            Some(refusal) if matches!(choice, OrganizerChoice::MeetTenants { .. }) => card
                .lines
                .push((Glyph::Lock, presentation::refusal(refusal).into())),
            Some(_) => {}
        }
    }
    card
}

/// The whole county's homes and evictions, and then the landlords who are too many to organize against one by one.
fn rest(view: &OrganizerView) -> Vec<Sheet> {
    if view.landlords.is_empty() {
        return Vec::new();
    }
    let sum = |field: fn(&OrganizerLandlord) -> u64| view.landlords.iter().map(field).sum::<u64>();
    let mut county = Sheet::named(CardStock::Index, "The whole county");
    county.lines = vec![
        (
            Glyph::House,
            format!("{} are let.", tenants::homes(sum(|row| row.let_homes))),
        ),
        (Glyph::Coin, owing(sum(|row| row.behind))),
        (
            Glyph::Scroll,
            format!(
                "Landlords filed to evict from {} in period {}.",
                tenants::homes(sum(|row| row.filed)),
                view.period
            ),
        ),
        (
            Glyph::Door,
            format!(
                "The court's officers put {} out.",
                tenants::put_out(sum(|row| row.evicted))
            ),
        ),
    ];
    let many = view.county_landlords.iter().filter(|row| row.many);
    std::iter::once(county)
        .chain(many.filter_map(|landlord| {
            let row = tenants::known(view, landlord.landlord)?;
            let mut card = Sheet::named(CardStock::Bill, &landlord.label);
            card.lines = vec![let_at(row, "their"), (Glyph::Door, behind(row, "They"))];
            let (label, choice) = doors(view, landlord.landlord);
            if tenants::refusal(view, choice).is_none() {
                card.acts.push((label, OrganizerAction::Choose(choice)));
            }
            Some(card)
        }))
        .collect()
}

pub(super) fn shown_of(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    let view = strike_fund::live_view(client, session)?;
    let mut landlords: Vec<_> = view
        .county_landlords
        .iter()
        .filter(|landlord| !landlord.many)
        .map(|landlord| (landlord, tenants::known(view, landlord.landlord)))
        .collect();
    if landlords.is_empty() {
        return None;
    }
    landlords.sort_by_key(|(landlord, row)| (place(*row), landlord.landlord));
    Some(Shown {
        lead: lead(view),
        cards: landlords
            .into_iter()
            .map(|(landlord, row)| card(view, landlord, row))
            .chain(owners::card(view))
            .chain(without_homes::card(view))
            .collect(),
        rest: rest(view),
    })
}

/// The board, laid again when what it shows changes. Drafting an order changes the draft and not the view, so it lays
/// nothing again and the pressed control keeps focus.
#[derive(Component, Default)]
struct Board {
    laid: Option<Shown>,
}

/// Spawns the board above the reading, empty, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Tenants),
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
                let Some(shown) = &shown else { return };
                board.spawn(ui::text(tenants::QUESTION, 14.0, theme::GRAY));
                board
                    .spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
                    .insert(ObserverFontRole::Display);
                rule_boxes::headings(board, RULE, RULES);
                sheets::lay(board, FOUR_IN_A_ROW, &shown.cards);
                if !shown.rest.is_empty() {
                    board
                        .spawn(ui::text(REST, 20.0, theme::PAPER))
                        .insert(ObserverFontRole::Display);
                    sheets::lay(board, FOUR_IN_A_ROW, &shown.rest);
                }
            });
        board.laid.clone_from(&shown);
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
