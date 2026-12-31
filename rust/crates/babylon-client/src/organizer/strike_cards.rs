//! Where to strike, at a glance: one sentence, then a card for each workplace where our members work, best
//! chance first. A card says who would walk out, how long they hold out and how much loss the employer can take
//! (ADR349 R5, R6), and its buttons draft a call there. Every figure is the world's forecast; a card says what
//! the forecast says and never that a strike will win.

use super::rule_boxes::{self, Rules};
use super::strike_sites::{self, Help};
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{
    board, organize_sites, part_walkout, presentation, strike_fund, OrganizerClient,
    OrganizerInspector,
};
use crate::class_graph::read;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::glance::named::{self, Names};
use crate::human_numbers;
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
use babylon_practice_contract::{
    OrganizationContract, OrganizerChoice, OrganizerMemberHours, OrganizerStrikeAskForecast,
    OrganizerStrikeForecast, OrganizerStrikeTerms,
};
use bevy::prelude::*;
use std::cmp::Reverse;

/// The width of a card: three stand in a row.
const WIDTH: f32 = 316.0;

const RULE: &str = "strike/rule/";

/// The rules of a strike, each in a box over its heading.
const RULES: &Rules = &[
    (
        "How a strike wins",
        &[
            "The employer gives in once strikes there have cost them more within a year than the raise would cost them in a year.",
            part_walkout::RULE,
            "An employer with finished goods in stock goes on selling them while people are out, so a strike there takes longer to hurt. The forecast counts that.",
            "Machines wear out while they stand idle, and that costs the employer too.",
        ],
    ),
    (
        "Who walks out",
        &[
            "Each household decides for itself. It stays out while a year of the raise is worth more to it than the pay it has lost.",
            "Our strike fund makes up part of our members' lost pay, so they can stay out longer.",
        ],
    ),
    (
        "What the forecast assumes",
        &[
            "Everyone's cash, hours and pay stay as they are now, and our fund takes in nothing more.",
            "It looks one year ahead. It's a reading of the world as it stands, not a promise.",
        ],
    ),
];

/// What the forecast says of a call, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Chance {
    /// It wins.
    Wins,
    /// It loses.
    Loses,
    /// The view carries no forecast there.
    Unknown,
    /// We won there, and the contract still holds, so no call goes there.
    Won,
}

/// How far the strike gets toward what makes the employer give in, in millionths of the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Reach(i128);

impl Reach {
    /// The bar's share, in whole percent rounded down.
    fn percent(self) -> u8 {
        u8::try_from((self.0 / 10_000).clamp(0, 100)).unwrap_or(100)
    }
}

/// A workplace where we may call, as its card shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Prospect {
    pub(super) workplace: Option<OrganizerStrikeTerms>,
    pub(super) name: String,
    /// What a press on the name picks.
    names: Option<Names>,
    pub(super) chance: Chance,
    /// The steps of the ask the card tells: the most that wins, or the one that gets furthest.
    steps: u16,
    reach: Reach,
    /// The periods the call takes to win, where it wins.
    wins_after: Option<u32>,
    /// Whether a call would win but people aren't ready to ask for enough.
    waits: bool,
    /// The periods its finished stock covers, to the nearest whole one.
    stock: u64,
    verdict: String,
    /// Who walks out, how long they hold out, and what the employer can take.
    lines: Vec<(Glyph, String)>,
    asks: Vec<u16>,
    /// What members who work elsewhere can do for our strike there (ADR506).
    help: Option<Help>,
}

#[cfg(test)]
impl Prospect {
    /// Every word of the card, with how far its bar is filled.
    pub(super) fn words(&self) -> String {
        let mut words = vec![self.name.clone(), self.verdict.clone()];
        words.extend(self.lines.iter().map(|(_, line)| line.clone()));
        if matches!(self.chance, Chance::Wins | Chance::Loses) {
            words.push(format!("filled {}%", self.reach.percent()));
        }
        words.join("\n")
    }
}

/// What the board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub(super) lead: String,
    /// What a call uses up, where one can be put.
    pub(super) cost: String,
    pub(super) prospects: Vec<Prospect>,
}

/// The most that strikes at the workplace come to cost the employer, over the year of the forecast.
pub(super) fn cost(ask: &OrganizerStrikeAskForecast) -> i128 {
    ask.periods
        .iter()
        .map(|period| period.count_micros)
        .max()
        .unwrap_or(0)
}

fn reach(ask: &OrganizerStrikeAskForecast) -> Reach {
    let share = cost(ask)
        .checked_mul(1_000_000)
        .and_then(|scaled| scaled.checked_div(ask.year_of_ask_micros));
    Reach(share.unwrap_or(0))
}

/// The ask a card tells, with what the forecast says of it: the most that wins, or else the one that gets
/// furthest.
fn told_ask(row: &OrganizerStrikeForecast) -> Option<(&OrganizerStrikeAskForecast, Chance)> {
    let wins = strike_sites::most_won(row).map(|(steps, _)| steps);
    if let Some(steps) = wins {
        let ask = row.asks.iter().find(|ask| ask.asked_steps == steps)?;
        return Some((ask, Chance::Wins));
    }
    row.asks
        .iter()
        .max_by_key(|ask| (reach(ask), Reverse(ask.asked_steps)))
        .map(|ask| (ask, Chance::Loses))
}

fn verdict(chance: Chance, ask: &OrganizerStrikeAskForecast) -> String {
    let raise = presentation::asked_percent(ask.asked_steps);
    match chance {
        Chance::Wins => format!("Can win {raise} more pay"),
        Chance::Loses | Chance::Unknown => "Can't win now".into(),
        Chance::Won => "Already won".into(),
    }
}

/// What the forecast says of a strike at the workplace of `row`, with its verdict.
pub(super) fn verdict_at(
    view: &OrganizerView,
    row: &OrganizerStrikeForecast,
) -> Option<(Chance, String)> {
    let (ask, chance) = told_ask(row)?;
    let chance = strike_sites::contract_at(view, row.workplace).map_or(chance, |_| Chance::Won);
    Some((chance, verdict(chance, ask)))
}

/// Why no call wins at the workplace of `row` now, where that is so: nobody would walk out, or what a strike costs
/// its employer against what they can take.
pub(super) fn why_not(row: &OrganizerStrikeForecast) -> Option<String> {
    let (ask, chance) = told_ask(row)?;
    (chance == Chance::Loses).then(|| {
        if ask.periods.iter().all(|period| period.withheld_hours == 0) {
            "Nobody there would walk out, whatever we ask.".into()
        } else {
            employer(ask)
        }
    })
}

/// Who would walk out for the ask the card tells.
fn walk_out(row: &OrganizerStrikeForecast, ask: &OrganizerStrikeAskForecast) -> String {
    let most = ask
        .periods
        .iter()
        .map(|period| period.withheld_hours)
        .max()
        .unwrap_or(0);
    if most == 0 {
        return "Nobody there would walk out, whatever we ask.".into();
    }
    let who = if most >= row.hours {
        "everyone paid there walks out".into()
    } else {
        match u128::from(most) * 100 / u128::from(row.hours) {
            0 => "under 1% of the work there stops".into(),
            share => format!("{share}% of the work there stops"),
        }
    };
    format!(
        "Ask for {}, and {who}.",
        presentation::asked_percent(ask.asked_steps)
    )
}

/// Our members there, where the roster says how many.
fn members(view: &OrganizerView, row: &OrganizerStrikeForecast) -> String {
    organize_sites::members_at(view, row.workplace).map_or_else(String::new, |count| {
        format!("{} ", organize_sites::with_us(count))
    })
}

/// How long they hold out, and what a win takes.
fn hold_out(ask: &OrganizerStrikeAskForecast, wins_after: Option<u32>) -> String {
    let (with, without) = (ask.struck_with_fund, ask.struck_without_fund);
    let out = match with.saturating_sub(without) {
        added if added == with => {
            format!(
                "They hold out {}, all on our strike fund.",
                strike_sites::periods(with)
            )
        }
        0 => format!(
            "They hold out {}. Our strike fund adds no time.",
            strike_sites::periods(with)
        ),
        added => format!(
            "They hold out {}, {} of them on our strike fund.",
            strike_sites::periods(with),
            human_numbers::grouped(u128::from(added))
        ),
    };
    let needed = match (wins_after, ask.periods_needed) {
        (Some(after), _) => format!("Winning takes {}.", human_numbers::grouped(after.into())),
        (None, Some(needed)) => format!(
            "With everyone out, winning takes {}.",
            human_numbers::grouped(needed.into())
        ),
        (None, None) => "A whole year with everyone out wouldn't win it.".into(),
    };
    format!("{out} {needed}")
}

/// What the strike costs the employer, against what they can take.
fn employer(ask: &OrganizerStrikeAskForecast) -> String {
    let limit = human_numbers::currency_at_a_glance(ask.year_of_ask_micros);
    match cost(ask) {
        0 => format!("The employer can take {limit} of losses."),
        lost => format!(
            "It costs the employer {}. They can take {limit}.",
            human_numbers::currency_at_a_glance(lost)
        ),
    }
}

/// How long the employer could go on selling from stock (ADR406 R3).
pub(super) fn stock_words(bps: u64) -> String {
    // Under a hundredth of a period reads as nothing, as in the reading.
    if bps < 100 {
        return "It has no finished stock to sell from.".into();
    }
    let tenths = bps.saturating_add(500) / 1_000;
    let covers = match (tenths / 10, tenths % 10) {
        (0, 0) => "less than 0.1 periods".into(),
        (1, 0) => "1 period".into(),
        (whole, 0) => format!("{} periods", human_numbers::grouped(whole.into())),
        (whole, part) => format!("{}.{part} periods", human_numbers::grouped(whole.into())),
    };
    format!("Its stock covers {covers} of sales.")
}

/// The workplace a card names. A call at our own names no site, and its forecast does.
fn names(view: &OrganizerView, workplace: Option<OrganizerStrikeTerms>) -> Option<Names> {
    let terms = strike_sites::forecast_at(view, workplace)
        .map(|row| row.workplace)
        .or(workplace)?;
    Some(Names::workplace(terms.site_id, read::wayne()))
}

/// What we won at a place, and until when no call goes there.
pub(super) fn won_words(contract: &OrganizationContract) -> String {
    format!(
        "We won {} more an hour there. The contract holds through period {}, and we can't call again before it ends.",
        human_numbers::money(contract.rise_micros_per_hour),
        contract.last_period
    )
}

/// A place where we won a raise: what it is, and until when no call goes there.
fn won(
    view: &OrganizerView,
    workplace: Option<OrganizerStrikeTerms>,
    name: String,
    contract: &OrganizationContract,
) -> Prospect {
    let mut lines = vec![(Glyph::Barricade, won_words(contract))];
    if let Some(line) = strike_sites::bargaining_line(view, contract) {
        lines.push((Glyph::Megaphone, line));
    }
    Prospect {
        workplace,
        name,
        names: names(view, workplace),
        chance: Chance::Won,
        steps: 0,
        reach: Reach(0),
        wins_after: None,
        waits: false,
        stock: 0,
        verdict: "Already won".into(),
        lines,
        asks: Vec::new(),
        help: None,
    }
}

fn prospect(view: &OrganizerView, workplace: Option<OrganizerStrikeTerms>) -> Prospect {
    let name = strike_sites::workplace_name(view, workplace);
    if let Some(contract) = strike_sites::contract_for_call(view, workplace) {
        return won(view, workplace, name, contract);
    }
    let row = strike_sites::forecast_at(view, workplace);
    let asks = strike_sites::offered_asks(row);
    let Some((row, (ask, chance))) = row.and_then(|row| Some((row, told_ask(row)?))) else {
        return Prospect {
            workplace,
            name,
            names: names(view, workplace),
            chance: Chance::Unknown,
            steps: 0,
            reach: Reach(0),
            wins_after: None,
            waits: false,
            stock: 0,
            verdict: "Not known".into(),
            lines: vec![(Glyph::Lens, strike_sites::no_forecast(view).into())],
            asks,
            help: None,
        };
    };
    let wins_after = (chance == Chance::Wins).then_some(ask.wins_after).flatten();
    let out_of_reach = strike_sites::out_of_reach(view, row);
    let mut lines = vec![(
        Glyph::People,
        format!("{}{}", members(view, row), walk_out(row, ask)),
    )];
    if ask.struck_with_fund > 0 {
        lines.push((Glyph::Tin, hold_out(ask, wins_after)));
    }
    if let Some(cover) = row.finished_goods_bps {
        lines.push((Glyph::Crate, stock_words(cover)));
    }
    if chance == Chance::Wins {
        if let Some(least) = out_of_reach {
            lines.push((
                Glyph::Megaphone,
                format!(
                    "{} Winning takes {}, so agitate first.",
                    strike_sites::ready_words(view),
                    presentation::asked_percent(least)
                ),
            ));
        } else if strike_sites::ready_steps(view).is_some_and(|ready| ready < ask.asked_steps) {
            lines.push((Glyph::Megaphone, strike_sites::ready_words(view)));
        }
    }
    // The bar under the lines draws this one.
    lines.push((Glyph::Factory, employer(ask)));
    Prospect {
        workplace,
        name,
        names: names(view, workplace),
        chance,
        steps: ask.asked_steps,
        reach: reach(ask),
        wins_after,
        waits: out_of_reach.is_some(),
        stock: row.finished_goods_bps.unwrap_or(0).saturating_add(5_000) / 10_000,
        verdict: verdict(chance, ask),
        lines,
        asks,
        help: None,
    }
}

/// The card of a workplace with what members who work elsewhere can do for our strike there.
fn helped(mut prospect: Prospect, view: &OrganizerView) -> Prospect {
    prospect.help = strike_sites::help_at(view, prospect.workplace);
    if prospect.help == Some(Help::Sent) {
        prospect.lines.insert(
            0,
            (
                Glyph::Escort,
                "Members from our other workplaces give their hours to this strike.".into(),
            ),
        );
    }
    prospect
}

/// The places a call may be put, best chance first: those where the forecast wins, each
/// with the least stock to sell from first and then the biggest raise, and then the rest by how far a strike gets
/// there. Our own workplace leads among equals.
pub(super) fn prospects(view: &OrganizerView) -> Vec<Prospect> {
    let mut rows: Vec<_> = strike_sites::places(view)
        .into_iter()
        .map(|workplace| helped(prospect(view, workplace), view))
        .collect();
    rows.sort_by_key(|row| {
        let (stock, raise) = if row.chance == Chance::Wins {
            (row.stock, row.steps)
        } else {
            (0, 0)
        };
        (row.chance, stock, Reverse(raise), Reverse(row.reach))
    });
    rows
}

/// The board in one sentence.
fn lead(view: &OrganizerView, prospects: &[Prospect]) -> String {
    if let Some(first) = strike_sites::standing_calls(view).next() {
        return format!(
            "Our strike stands at {} since period {}. Call people out anywhere else and it spreads there.",
            strike_sites::standing_places(view),
            first.called_period
        );
    }
    let Some(best) = prospects.first() else {
        return "There's nowhere to strike.".into();
    };
    let elsewhere = if view.county_workplaces.is_empty() {
        String::new()
    } else {
        format!(
            " {} shows the county's other workplaces.",
            organize_sites::TITLE
        )
    };
    if best.waits {
        return format!(
            "Best chance: {}. A strike there would win, but people aren't ready to ask for enough yet.",
            best.name
        );
    }
    if let Some(after) = best.wins_after {
        return format!(
            "Best chance: {}. The forecast has a strike there winning {} more pay in {}.",
            best.name,
            presentation::asked_percent(best.steps),
            strike_sites::periods(after)
        );
    }
    match best.chance {
        Chance::Unknown if view.period == 0 => {
            "Play out a period, and this shows where a strike could win.".into()
        }
        Chance::Unknown => "There's no forecast of a strike this period.".into(),
        Chance::Won => format!("We've won wherever our members work.{elsewhere}"),
        Chance::Wins | Chance::Loses if best.reach == Reach(0) => {
            format!("Nobody would walk out for us yet.{elsewhere}")
        }
        Chance::Wins | Chance::Loses if prospects.len() == 1 => {
            format!("A strike now would lose: the employer can take more than it would cost them.{elsewhere}")
        }
        Chance::Wins | Chance::Loses => format!(
            "A strike now would lose everywhere our members work. {} comes closest.{elsewhere}",
            best.name
        ),
    }
}

/// What a call uses up: its hours, our readiness and, at the most, all the money we hold by then. Nothing where no call can be
/// put.
fn call_cost(view: &OrganizerView, prospects: &[Prospect]) -> String {
    let Some(ask) = prospects
        .iter()
        .find_map(|row| Some((row.workplace, *row.asks.first()?)))
    else {
        return String::new();
    };
    if strike_sites::call_stands(view) {
        return String::new();
    }
    let hours = presentation::practice_hours(
        view,
        OrganizerChoice::CallStrike {
            workplace: ask.0,
            asked_steps: ask.1,
        },
    );
    format!(
        "Calling a strike takes {hours} of our organizer-hours. {}",
        super::act_costs::call(view, None)
    )
}

/// What the board shows of the live period, or `None` where there is nowhere to call.
pub(super) fn shown(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    let view = strike_fund::live_view(client, session)?;
    let prospects = prospects(view);
    (!prospects.is_empty()).then(|| Shown {
        lead: lead(view, &prospects),
        cost: call_cost(view, &prospects),
        prospects,
    })
}

/// The board, laid again when what it shows changes. Drafting a call changes the draft and not the view, so it
/// lays nothing again and the pressed control keeps focus.
#[derive(Component, Default)]
pub(super) struct Head {
    laid: Option<Shown>,
}

/// Spawns the empty board above the reading, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::StrikeSites),
        Head::default(),
    ));
}

fn lay(
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    theme: Option<Res<Theme>>,
    mut heads: Query<(Entity, &mut Head)>,
    mut commands: Commands,
) {
    let theme = theme.map_or_else(Theme::play, |theme| *theme);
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
                    lay_head(head, theme, shown);
                }
            });
    }
}

fn lay_head(head: &mut ChildSpawnerCommands, theme: Theme, shown: &Shown) {
    head.spawn(ui::text(strike_sites::QUESTION, 14.0, theme::GRAY));
    head.spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
        .insert(ObserverFontRole::Display);
    if !shown.cost.is_empty() {
        head.spawn(ui::text(&shown.cost, 15.0, theme::PAPER));
    }
    rule_boxes::headings(head, RULE, RULES);
    head.spawn(ui::row()).with_children(|cards| {
        for prospect in &shown.prospects {
            card(cards, theme, prospect);
        }
    });
}

/// One workplace, with the calls that can be drafted there under it.
fn card(cards: &mut ChildSpawnerCommands, theme: Theme, prospect: &Prospect) {
    cards
        .spawn(lay_out::wide(lay_out::file(8.0), WIDTH))
        .with_children(|place| {
            place
                .spawn((
                    lay_out::printed(lay_out::file(8.0), CardStock::Handbill),
                    PrintedStock {
                        stock: CardStock::Handbill,
                        light: if prospect.chance == Chance::Wins {
                            SheetLight::Lit
                        } else {
                            SheetLight::Shaded
                        },
                    },
                    Name::new(prospect.name.clone()),
                    DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
                ))
                .with_children(|sheet| face(sheet, theme, prospect));
            place.spawn(ui::row()).with_children(|calls| {
                for &asked_steps in &prospect.asks {
                    ui::button(
                        calls,
                        &format!("Ask {}", presentation::asked_percent(asked_steps)),
                        OrganizerAction::Choose(OrganizerChoice::CallStrike {
                            asked_steps,
                            workplace: prospect.workplace,
                        }),
                    );
                }
                if let Some(help) = prospect.help {
                    let (label, to) = match help {
                        Help::CanGo(place) => (
                            "Send members to this strike",
                            OrganizerMemberHours::Strike(place),
                        ),
                        Help::Sent => ("Send them back to work", OrganizerMemberHours::Workplaces),
                    };
                    ui::button(
                        calls,
                        label,
                        OrganizerAction::Choose(OrganizerChoice::SendMembers { to }),
                    );
                }
            });
        });
}

fn face(sheet: &mut ChildSpawnerCommands, theme: Theme, prospect: &Prospect) {
    let mut name = sheet.spawn(ui::text(&prospect.name, 15.0, theme::PRINT));
    if let Some(names) = &prospect.names {
        name.insert(named::on_paper(names.clone()));
    }
    let ink = if prospect.chance == Chance::Wins {
        theme::play(ColorToken::PrintRed)
    } else {
        theme::PRINT
    };
    sheet
        .spawn(ui::text(&prospect.verdict, 23.0, ink))
        .insert(ObserverFontRole::Display);
    for (glyph, line) in &prospect.lines {
        sheet.spawn(lay_out::rank(8.0)).with_children(|row| {
            row.spawn(board::glyph(*glyph, 24.0));
            row.spawn(lay_out::filling(lay_out::file(0.0)))
                .with_child(ui::text(line, 14.0, theme::PRINT));
        });
    }
    if matches!(prospect.chance, Chance::Wins | Chance::Loses) {
        sheet.spawn(lay_out::gauge(&theme, prospect.reach.percent()));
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

/// The calls and the orders for members' hours that the board's cards hold, for a test to press.
#[cfg(test)]
pub(super) fn shown_calls(world: &mut World) -> Vec<OrganizerChoice> {
    let mut stack: Vec<Entity> = world
        .query_filtered::<Entity, With<Head>>()
        .iter(world)
        .collect();
    let mut calls = Vec::new();
    while let Some(entity) = stack.pop() {
        if let Some(ActionButton(OrganizerAction::Choose(
            choice @ (OrganizerChoice::CallStrike { .. } | OrganizerChoice::SendMembers { .. }),
        ))) = world.get::<ActionButton>(entity)
        {
            calls.push(*choice);
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter());
        }
    }
    calls
}
