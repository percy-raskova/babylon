//! Where to strike, at a glance: one sentence, then a card for each workplace where our members work, best
//! chance first. A card says who would walk out, how long they hold out and how much loss the employer can take
//! (ADR349 R5, R6), and its buttons draft a call there. Every figure is the world's forecast; a card says what
//! the forecast says and never that a strike will win.

use super::strike_sites;
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{
    board, organize_sites, presentation, strike_fund, OrganizerClient, OrganizerInspector,
};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip::{self, Composed, Span};
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::{TooltipAnchor, TooltipBodyRequested, TooltipKey, TooltipSystems};
use babylon_interface::theme::{
    CardStock, ColorToken, Glyph, InterfaceFonts, PrintedStock, SheetLight, Theme,
};
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{
    OrganizerChoice, OrganizerStrikeAskForecast, OrganizerStrikeForecast, OrganizerStrikeTerms,
};
use bevy::prelude::*;
use std::cmp::Reverse;

/// The width of a card: three stand in a row.
const WIDTH: f32 = 316.0;

const RULE: &str = "strike/rule/";

/// The rules of a strike, each in a box over its heading.
const RULES: [(&str, &[&str]); 3] = [
    (
        "How a strike wins",
        &[
            "The employer gives in once strikes there have cost them more within a year than the raise would cost them in a year.",
            "When only some of the people there stop, the forecast can't know what it costs the employer. It shows the least and the most.",
            "An employer with finished goods in stock can go on selling while people are out, so a strike there takes longer to hurt.",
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
    /// It wins, whatever a part stoppage costs the employer.
    Wins,
    /// It wins or not by what a part stoppage costs the employer, or by how long its stock lasts.
    May,
    /// It wins neither way.
    Loses,
    /// The view carries no forecast there.
    Unknown,
}

/// How far the strike gets toward what makes the employer give in, in millionths of the way: the least and the most
/// the forecast reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reach {
    least: i128,
    most: i128,
}

impl Reach {
    /// The bar's shares, in whole percent rounded down.
    fn percents(self) -> (u8, u8) {
        let percent = |ppm: i128| u8::try_from((ppm / 10_000).clamp(0, 100)).unwrap_or(100);
        (percent(self.least), percent(self.most))
    }
}

/// A workplace where we may call, as its card shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Prospect {
    pub(super) workplace: Option<OrganizerStrikeTerms>,
    pub(super) name: String,
    pub(super) chance: Chance,
    /// The steps of the ask the card tells: the most that wins, or the one that gets furthest.
    steps: u16,
    reach: Reach,
    /// The periods the call takes to win, where it wins.
    wins_after: Option<u32>,
    /// The periods its finished stock covers, to the nearest whole one.
    stock: u64,
    /// The forecast wins, but the employer could sell from stock until the strikers go back.
    stock_outlasts: bool,
    verdict: String,
    /// Who walks out, how long they hold out, and what the employer can take.
    lines: Vec<(Glyph, String)>,
    asks: Vec<u16>,
}

#[cfg(test)]
impl Prospect {
    /// Every word of the card, with how far its bar is filled.
    pub(super) fn words(&self) -> String {
        let mut words = vec![self.name.clone(), self.verdict.clone()];
        words.extend(self.lines.iter().map(|(_, line)| line.clone()));
        if self.chance != Chance::Unknown {
            let (least, most) = self.reach.percents();
            words.push(format!("filled {least}% to {most}%"));
        }
        words.join("\n")
    }
}

/// What the board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub(super) lead: String,
    pub(super) prospects: Vec<Prospect>,
}

/// The least and the most that strikes at the workplace come to cost the employer, over the year of the forecast.
fn costs(ask: &OrganizerStrikeAskForecast) -> (i128, i128) {
    ask.periods.iter().fold((0, 0), |(least, most), period| {
        let (full, any) = (
            period.count_if_full_only_micros,
            period.count_if_no_profit_micros,
        );
        (least.max(full.min(any)), most.max(full.max(any)))
    })
}

fn reach(ask: &OrganizerStrikeAskForecast) -> Reach {
    let (least, most) = costs(ask);
    let share = |cost: i128| {
        cost.checked_mul(1_000_000)
            .and_then(|scaled| scaled.checked_div(ask.year_of_ask_micros))
            .unwrap_or(0)
    };
    Reach {
        least: share(least),
        most: share(most),
    }
}

/// The ask a card tells, with what the forecast says of it: the most that wins, or else the one that gets
/// furthest among those that may win, or among them all.
fn told_ask(row: &OrganizerStrikeForecast) -> Option<(&OrganizerStrikeAskForecast, Chance)> {
    let wins = strike_sites::most_won(row).map(|(steps, _)| steps);
    if let Some(steps) = wins {
        let ask = row.asks.iter().find(|ask| ask.asked_steps == steps)?;
        return Some((ask, Chance::Wins));
    }
    let furthest = |ask: &&OrganizerStrikeAskForecast| (reach(ask).most, Reverse(ask.asked_steps));
    row.asks
        .iter()
        .filter(|ask| ask.wins_after.or(ask.wins_after_full_only).is_some())
        .max_by_key(furthest)
        .map(|ask| (ask, Chance::May))
        .or_else(|| {
            row.asks
                .iter()
                .max_by_key(furthest)
                .map(|ask| (ask, Chance::Loses))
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
    match organize_sites::members_at(view, row.workplace) {
        None => String::new(),
        Some(1) => "1 household there is with us. ".into(),
        Some(count) => format!(
            "{} households there are with us. ",
            human_numbers::grouped(count)
        ),
    }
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
    let (least, most) = costs(ask);
    let limit = human_numbers::currency_at_a_glance(ask.year_of_ask_micros);
    let told = human_numbers::currency_at_a_glance;
    if most == 0 {
        format!("The employer can take {limit} of losses.")
    } else if least == most {
        format!(
            "It costs the employer {}. They can take {limit}.",
            told(most)
        )
    } else {
        format!(
            "It costs the employer between {} and {}. They can take {limit}.",
            told(least),
            told(most)
        )
    }
}

/// Whether the employer's stock, sold before the strike costs anything, would leave too few of the strikers'
/// periods out for the call to win. The forecast counts every struck period as one with no profit (ADR349 R12).
fn outlasts(cover_millis: u64, after: u32, ask: &OrganizerStrikeAskForecast) -> bool {
    let left = u64::from(ask.struck_with_fund.saturating_sub(after)) * 1_000;
    cover_millis > left
}

/// How long the employer could go on selling from stock.
fn stock_words(cover_millis: u64, stock_outlasts: bool) -> String {
    let tenths = cover_millis.saturating_add(50) / 100;
    if cover_millis == 0 {
        return "It has no finished stock to sell from.".into();
    }
    let covers = match (tenths / 10, tenths % 10) {
        (0, 0) => "less than 0.1 periods".into(),
        (1, 0) => "1 period".into(),
        (whole, 0) => format!("{} periods", human_numbers::grouped(whole.into())),
        (whole, part) => format!("{}.{part} periods", human_numbers::grouped(whole.into())),
    };
    if stock_outlasts {
        format!("Its stock covers {covers} of sales, so it could sell on until we go back.")
    } else {
        format!("Its stock covers {covers} of sales.")
    }
}

fn unknown(view: &OrganizerView) -> &'static str {
    if view.period == 0 {
        "The first forecast comes when a period closes."
    } else if view.strike_forecast.is_empty() {
        "There's no forecast for this period."
    } else {
        "Nobody there was paid a wage last period, so there's no forecast."
    }
}

fn prospect(view: &OrganizerView, workplace: Option<OrganizerStrikeTerms>) -> Prospect {
    let row = strike_sites::forecast_at(view, workplace);
    let name = strike_sites::workplace_name(view, workplace);
    let asks = strike_sites::offered_asks(row);
    let Some((row, (ask, chance))) = row.and_then(|row| Some((row, told_ask(row)?))) else {
        return Prospect {
            workplace,
            name,
            chance: Chance::Unknown,
            steps: 0,
            reach: Reach { least: 0, most: 0 },
            wins_after: None,
            stock: 0,
            stock_outlasts: false,
            verdict: "Not known".into(),
            lines: vec![(Glyph::Lens, unknown(view).into())],
            asks,
        };
    };
    let wins_after = (chance == Chance::Wins)
        .then(|| ask.wins_after.max(ask.wins_after_full_only))
        .flatten();
    let stock_outlasts = row
        .stock_cover_millis
        .zip(wins_after)
        .is_some_and(|(cover, after)| outlasts(cover, after, ask));
    let chance = if stock_outlasts { Chance::May } else { chance };
    let raise = presentation::asked_percent(ask.asked_steps);
    let mut lines = vec![(
        Glyph::People,
        format!("{}{}", members(view, row), walk_out(row, ask)),
    )];
    if ask.struck_with_fund > 0 {
        lines.push((Glyph::Tin, hold_out(ask, wins_after)));
    }
    if let Some(cover) = row.stock_cover_millis {
        lines.push((Glyph::Crate, stock_words(cover, stock_outlasts)));
    }
    // The bar under the lines draws this one.
    lines.push((Glyph::Factory, employer(ask)));
    Prospect {
        workplace,
        name,
        chance,
        steps: ask.asked_steps,
        reach: reach(ask),
        wins_after,
        stock: row.stock_cover_millis.unwrap_or(0).saturating_add(500) / 1_000,
        stock_outlasts,
        verdict: match chance {
            Chance::Wins => format!("Can win {raise} more pay"),
            Chance::May => format!("Might win {raise}"),
            Chance::Loses | Chance::Unknown => "Can't win now".into(),
        },
        lines,
        asks,
    }
}

/// The places a call may be put, best chance first: those where the forecast wins, then those where it may, each
/// with the least stock to sell from first and then the biggest raise, and then the rest by how far a strike gets
/// there. Our own workplace leads among equals.
pub(super) fn prospects(view: &OrganizerView) -> Vec<Prospect> {
    let mut rows: Vec<_> = strike_sites::places(view)
        .into_iter()
        .map(|workplace| prospect(view, workplace))
        .collect();
    rows.sort_by_key(|row| {
        let (stock, raise) = if row.chance <= Chance::May {
            (row.stock, row.steps)
        } else {
            (0, 0)
        };
        (row.chance, stock, Reverse(raise), Reverse(row.reach.most))
    });
    rows
}

/// The board in one sentence.
fn lead(view: &OrganizerView, prospects: &[Prospect]) -> String {
    if let Some(call) = view.strike.and_then(|notice| notice.call) {
        return format!(
            "Our call stands at {} since period {}.",
            strike_sites::workplace_name(view, call.workplace),
            call.called_period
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
    match (best.chance, best.wins_after) {
        (Chance::Wins, Some(after)) => format!(
            "Best chance: {}. The forecast has a strike there winning {} more pay in {}.",
            best.name,
            presentation::asked_percent(best.steps),
            strike_sites::periods(after)
        ),
        (Chance::May, _) if best.stock_outlasts => format!(
            "Best chance: {}. The forecast has a strike winning there, unless the employer sells from stock until we go back.",
            best.name
        ),
        (Chance::May | Chance::Wins, _) => format!(
            "Best chance: {}. The forecast can't say whether a strike there would win.",
            best.name
        ),
        (Chance::Loses, _) if best.reach.most == 0 => {
            format!("Nobody would walk out for us yet.{elsewhere}")
        }
        (Chance::Loses, _) if prospects.len() == 1 => {
            format!("A strike now would lose: the employer can take more than it would cost them.{elsewhere}")
        }
        (Chance::Loses, _) => format!(
            "A strike now would lose everywhere our members work. {} comes closest.{elsewhere}",
            best.name
        ),
        (Chance::Unknown, _) if view.period == 0 => {
            "Play out a period, and this shows where a strike could win.".into()
        }
        (Chance::Unknown, _) => "There's no forecast of a strike this period.".into(),
    }
}

/// What the board shows of the live period, or `None` where there is nowhere to call.
pub(super) fn shown(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    let view = strike_fund::live_view(client, session)?;
    let prospects = prospects(view);
    (!prospects.is_empty()).then(|| Shown {
        lead: lead(view, &prospects),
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
    head.spawn(lay_out::rank(18.0)).with_children(|rules| {
        for (at, (heading, _)) in RULES.iter().enumerate() {
            rules.spawn((
                ui::text(*heading, 14.0, theme::YELLOW),
                TooltipAnchor(TooltipKey::new(format!("{RULE}{at}"))),
            ));
        }
    });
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
                        light: if prospect.chance <= Chance::May {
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
            });
        });
}

fn face(sheet: &mut ChildSpawnerCommands, theme: Theme, prospect: &Prospect) {
    sheet.spawn(ui::text(&prospect.name, 15.0, theme::PRINT));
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
    if prospect.chance != Chance::Unknown {
        let (least, most) = prospect.reach.percents();
        sheet.spawn(lay_out::gauge(&theme, least, most));
    }
}

/// What the box of `key` tells: a rule.
fn told(key: &TooltipKey) -> Option<Composed> {
    let at = key.as_str().strip_prefix(RULE)?.parse::<usize>().ok()?;
    let (heading, lines) = RULES.get(at)?;
    Some(Composed {
        heading: (*heading).into(),
        lines: lines
            .iter()
            .map(|&line| vec![Span::Words(line.into())])
            .collect(),
    })
}

fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
) {
    for request in requests.read() {
        if let Some(composed) = told(&request.key) {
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

/// The calls the board's cards hold, for a test to press.
#[cfg(test)]
pub(super) fn shown_calls(world: &mut World) -> Vec<OrganizerChoice> {
    let mut stack: Vec<Entity> = world
        .query_filtered::<Entity, With<Head>>()
        .iter(world)
        .collect();
    let mut calls = Vec::new();
    while let Some(entity) = stack.pop() {
        if let Some(ActionButton(OrganizerAction::Choose(
            choice @ OrganizerChoice::CallStrike { .. },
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
