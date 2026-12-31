//! The strike fund as cards: one sentence that says how long it could pay our people who stop, then what we have,
//! what comes in, what went out and what a strike would cost us. The rules stand in boxes over their headings. A
//! figure the view does not carry is stated as not known, with what is missing (UI-07).

use super::rule_boxes::{self, Rules};
use super::sheets::{self, Sheet, FOUR_IN_A_ROW};
use super::strike_fund::{self, Lasts, Payers};
use super::ui::{self, DetailControls};
use super::{membership, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip;
use babylon_interface::kit::{TooltipBodyRequested, TooltipSystems};
use babylon_interface::theme::{CardStock, Glyph, InterfaceFonts, SheetLight, Theme};
use babylon_persistence::runtime_session::{OrganizerStrikeNotice, OrganizerView};
use babylon_practice_contract::{
    OrganizerStrikeFundClosed, OrganizerStrikeFundFlows, MICHIGAN_COUNTY_FILING_FEE_MICROS,
};
use bevy::prelude::*;

const RULE: &str = "fund/rule/";

/// The rules of the fund, each in a box over its heading.
const RULES: &Rules = &[
    (
        "Strike pay",
        &[
            "It's the pay a member household gives up while it's out, for as long as our money lasts.",
            "It goes only to our own households who stop. One that works draws none.",
            "What we ask for doesn't change it.",
        ],
    ),
    (
        "Dues",
        &[
            "Each member household pays a share of the pay it takes home, every period.",
            "We know how much once their wages are paid.",
        ],
    ),
    (
        "How long it lasts",
        &[
            "We count every one of our households out at once, with nothing coming in.",
            "That's the shortest it could last, because one that works draws no strike pay.",
            "Those who joined at work are counted by their dues: we don't see their hours, and dues are a share of the pay they take home.",
        ],
    ),
];

/// What the board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    lead: String,
    cards: Vec<Sheet>,
}

#[cfg(test)]
impl Shown {
    /// Every word of the board, a card to a line.
    pub(super) fn words(&self) -> String {
        let mut words = vec![self.lead.clone()];
        words.extend(self.cards.iter().map(Sheet::words));
        words.join("\n")
    }
}

/// The money we have as the period opens, where the view carries it.
fn cash(notice: OrganizerStrikeNotice) -> Option<i128> {
    Some(notice.fund?.flows?.cash_micros)
}

/// How long our money would last with everyone who pays dues out at once. Strike pay is the pay before tax and the
/// count is of pay after it, so what would not last a period does not, and any other count is the most there could be.
fn with_all_payers(payers: Payers, cash: i128) -> String {
    let out = format!(
        "If all {} who paid us dues stopped, our {}",
        strike_fund::households_held(payers.households.into()),
        human_numbers::money(cash)
    );
    match cash / payers.take_home_micros {
        periods if periods < 1 => format!("{out} wouldn't last one period."),
        1 => format!("{out} would last one period at most."),
        periods => format!(
            "{out} would last {} periods at most.",
            human_numbers::grouped(periods.unsigned_abs())
        ),
    }
}

/// How long the fund could pay everyone, in one sentence.
fn lead(view: &OrganizerView, notice: OrganizerStrikeNotice) -> String {
    if let (Some(payers), Some(cash)) = (strike_fund::payers(view, notice), cash(notice)) {
        return with_all_payers(payers, cash);
    }
    let who = if joined_at_work(view) > 0 {
        format!("all our own households at {}", view.workplace_label)
    } else {
        "all our households".into()
    };
    match strike_fund::lasts(notice) {
        Lasts::Unknown { missing } => {
            format!("We can't tell how long our fund lasts. We don't know {missing}.")
        }
        Lasts::NothingLost => format!(
            "A stoppage costs our households no pay: they have no hours at {} this period.",
            view.workplace_label
        ),
        Lasts::PartOfOne { cash, lost } => format!(
            "Our fund can't carry one period. If {who} stop, it covers {} of the {} they give up.",
            human_numbers::money(cash),
            human_numbers::money(lost)
        ),
        Lasts::Periods(1) => format!("Our fund can pay {who} for one full period on strike."),
        Lasts::Periods(full) => format!(
            "Our fund can pay {who} for {} full periods on strike.",
            human_numbers::grouped(full)
        ),
    }
}

fn card(name: String, lines: Vec<(Glyph, String)>) -> Sheet {
    Sheet {
        lines,
        ..Sheet::named(CardStock::Bill, name)
    }
}

/// A card for a figure the view does not carry.
fn unknown(name: &str, missing: &str) -> Sheet {
    Sheet {
        light: SheetLight::Shaded,
        ..card(name.into(), vec![(Glyph::Lens, missing.into())])
    }
}

/// Our account, and the share of pay that fills it.
fn account(notice: OrganizerStrikeNotice, flows: Option<OrganizerStrikeFundFlows>) -> Sheet {
    let dues = notice
        .fund
        .and_then(|fund| fund.dues_share_bps)
        .map_or_else(
            || "This campaign takes no dues from its members.".into(),
            |share| {
                format!(
                    "Dues are {} of the pay each member household takes home, every period.",
                    strike_fund::percent(share)
                )
            },
        );
    let mut sheet = flows.map_or_else(
        || {
            unknown(
                "What we have",
                "Not known: the fund's money for this period.",
            )
        },
        |flows| {
            card(
                format!("We have {}", human_numbers::money(flows.cash_micros)),
                vec![(
                    Glyph::Clock,
                    format!("That's as period {} opens.", flows.period),
                )],
            )
        },
    );
    sheet.lines.push((Glyph::Coin, dues));
    sheet
}

/// Money that moved in one period: how much, how many households it came from or went to, and when.
struct Receipt {
    money: i128,
    households: u32,
    period: u64,
}

/// Some money that moved in the period that closed, and what is ordered for the one that opens.
fn moved(
    (name, glyph): (&str, Glyph),
    closed: Option<Receipt>,
    ordered: String,
    (from_or_to, none): (&str, &str),
) -> Sheet {
    let last = match closed {
        Some(Receipt {
            households: 0,
            period,
            ..
        }) => format!("{none} in period {period}."),
        Some(Receipt {
            money,
            households,
            period,
        }) => {
            return card(
                format!("{name}: {}", human_numbers::money(money)),
                vec![
                    (
                        glyph,
                        format!(
                            "{from_or_to} {} in period {period}.",
                            strike_fund::households(households)
                        ),
                    ),
                    (Glyph::Clock, ordered),
                ],
            )
        }
        None => "We don't know yet: it's counted when a period closes.".into(),
    };
    card(name.into(), vec![(glyph, last), (Glyph::Clock, ordered)])
}

const ORDERS_UNKNOWN: &str = "We don't know yet who is due to pay or be paid this period.";

/// The dues that came in, and who pays next.
fn dues(
    closed: Option<OrganizerStrikeFundClosed>,
    flows: Option<OrganizerStrikeFundFlows>,
) -> Sheet {
    let ordered = flows.map_or_else(
        || ORDERS_UNKNOWN.into(),
        |flows| match flows.dues_households {
            0 => format!("No household is ordered to pay in period {}.", flows.period),
            households => format!(
                "{} {} dues in period {}.",
                strike_fund::households(households),
                if households == 1 { "pays" } else { "pay" },
                flows.period
            ),
        },
    );
    moved(
        ("Dues in", Glyph::Coin),
        closed.map(|closed| Receipt {
            money: closed.dues_micros,
            households: closed.dues_households,
            period: closed.period,
        }),
        ordered,
        ("From", "We took no dues"),
    )
}

/// The strike pay that went out, and what is ordered next.
fn strike_pay(
    closed: Option<OrganizerStrikeFundClosed>,
    flows: Option<OrganizerStrikeFundFlows>,
) -> Sheet {
    let ordered = flows.map_or_else(
        || ORDERS_UNKNOWN.into(),
        |flows| match flows.strike_pay_households {
            0 => format!("None is ordered for period {}.", flows.period),
            households => format!(
                "{} is ordered for period {}, to {}.",
                human_numbers::money(flows.strike_pay_micros),
                flows.period,
                strike_fund::households(households)
            ),
        },
    );
    moved(
        ("Strike pay out", Glyph::BrokenGear),
        closed.map(|closed| Receipt {
            money: closed.strike_pay_micros,
            households: closed.strike_pay_households,
            period: closed.period,
        }),
        ordered,
        ("To", "We paid nobody"),
    )
}

/// The households that joined at work, which our notice of the call doesn't count.
fn joined_at_work(view: &OrganizerView) -> u128 {
    view.meeting
        .as_ref()
        .map_or(0, membership::slice_households)
}

/// The pay of everyone who paid dues, how many of them our money reaches, and what our own households are of it.
fn everyone_out(view: &OrganizerView, notice: OrganizerStrikeNotice, payers: Payers) -> Sheet {
    let mut sheet = card(
        format!(
            "Everyone's take-home pay: {} a period",
            human_numbers::money(payers.take_home_micros)
        ),
        vec![(
            Glyph::People,
            format!(
                "That's what the {} who paid dues took home in period {}. Strike pay is counted before tax, so it comes to more.",
                strike_fund::households_held(payers.households.into()),
                payers.period
            ),
        )],
    );
    if let Some(cash) = cash(notice) {
        sheet.lines.push((
            Glyph::Coin,
            format!(
                "Our money pays {} of them for one period, at most.",
                human_numbers::grouped(payers.carried(cash).unsigned_abs())
            ),
        ));
    }
    if let (Some(pay), Some(lost)) = (notice.pay, strike_fund::lost_pay(notice)) {
        sheet.lines.push((
            Glyph::BrokenGear,
            format!(
                "Our own households at {} would give up {}: {} hours at {} an hour.",
                view.workplace_label,
                human_numbers::money(lost),
                human_numbers::grouped(u128::from(pay.member_hours)),
                human_numbers::money(i128::from(pay.rate_micros_per_hour))
            ),
        ));
    }
    sheet
}

/// What our account pays for besides a strike.
fn other_uses() -> Sheet {
    card(
        "What else it pays for".into(),
        vec![
            (
                Glyph::BallotBox,
                format!(
                    "Filing for a seat in a party's primary: {} each.",
                    human_numbers::currency_to_dollar(MICHIGAN_COUNTY_FILING_FEE_MICROS)
                ),
            ),
            (
                Glyph::Cell,
                "Freeing a member City PD holds, one period sooner.".into(),
            ),
            (
                Glyph::People,
                "A cadre who leaves the job to work for us full time.".into(),
            ),
            (
                Glyph::Crate,
                "Help for our partners, and a line that costs money to take up.".into(),
            ),
        ],
    )
}

/// The pay our households would give up, and who it leaves out.
fn lost_pay(view: &OrganizerView, notice: OrganizerStrikeNotice) -> Sheet {
    if let Some(payers) = strike_fund::payers(view, notice) {
        return everyone_out(view, notice, payers);
    }
    let mut sheet = match (notice.pay, strike_fund::lost_pay(notice)) {
        (Some(pay), Some(lost)) => card(
            format!("All out costs us {}", human_numbers::money(lost)),
            vec![(
                Glyph::BrokenGear,
                format!(
                    "That's a period's pay for our households: {} hours at {} an hour.",
                    human_numbers::grouped(u128::from(pay.member_hours)),
                    human_numbers::money(i128::from(pay.rate_micros_per_hour))
                ),
            )],
        ),
        _ => unknown(
            "What a strike costs us",
            &format!(
                "Not known: our members' rate and hours at {}.",
                view.workplace_label
            ),
        ),
    };
    let at_work = joined_at_work(view);
    if at_work > 0 {
        sheet.lines.push((
            Glyph::People,
            format!(
                "It leaves out {} who joined at work: we don't know their hours.",
                strike_fund::households_held(at_work)
            ),
        ));
    }
    sheet
}

/// What the board shows of the live period, or `None` where there is no fund to read.
pub(super) fn shown(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    let view = strike_fund::live_view(client, session)?;
    let notice = view.strike?;
    let flows = notice.fund.and_then(|fund| fund.flows);
    let closed = strike_fund::closed(view, notice);
    Some(Shown {
        lead: lead(view, notice),
        cards: vec![
            account(notice, flows),
            dues(closed, flows),
            strike_pay(closed, flows),
            lost_pay(view, notice),
            other_uses(),
        ],
    })
}

/// The board, laid again when what it shows changes.
#[derive(Component, Default)]
pub(super) struct Head {
    laid: Option<Shown>,
}

/// Spawns the empty board above the reading, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::StrikeFund),
        Head::default(),
    ));
}

fn lay(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    mut heads: Query<(Entity, &mut Head)>,
    mut commands: Commands,
) {
    if heads.is_empty() || !(client.is_changed() || session.is_changed()) {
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
    head.spawn(ui::text(strike_fund::QUESTION, 14.0, theme::GRAY));
    head.spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
        .insert(ObserverFontRole::Display);
    rule_boxes::headings(head, RULE, RULES);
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
