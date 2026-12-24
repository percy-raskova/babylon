//! The strike fund behind a call of a stoppage (ADR323 PF3, PER-403).
//!
//! The reading is its own, because it answers its own question: the cards of the call say what
//! we ask, and this page says how long our fund can pay the members who stop. It reads only the
//! committed organizer view of the live period. What the fund took and paid in the period that
//! closed comes from that period's receipts, which the world discloses beside the orders. A
//! figure the view does not carry is stated as not known, with what is missing, and is never
//! shown as zero (UI-07).
use super::ui::OrganizerAction;
use super::{OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{OrganizerStrikeNotice, OrganizerView};
use babylon_practice_contract::{OrganizerStrikeFundClosed, OrganizerStrikeFundFlows};
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Strike fund";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str = "How long can we pay the members who stop?";

/// The view the reading is of: this campaign's view of the live period.
pub(super) fn live_view<'a>(
    client: &'a OrganizerClient,
    session: &ObserverSession,
) -> Option<&'a OrganizerView> {
    if client.campaign != Some(*session.campaign.as_uuid())
        || session.viewed_tick != session.durable_tick
    {
        return None;
    }
    client
        .view
        .as_ref()
        .filter(|view| view.period == session.viewed_tick)
}

/// Whether the board offers the reading: the live view's campaign offers a call.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    live_view(client, session).is_some_and(|view| view.strike.is_some())
}

/// Whether the board's control for the reading is shown now, or `None` for any other control.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    (action == OrganizerAction::Inspect(OrganizerInspector::StrikeFund))
        .then(|| open.lists_boards() && has_entry(client, session))
}

/// A count of households our slices hold.
fn households_held(count: u128) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(count),
        if count == 1 {
            "household"
        } else {
            "households"
        }
    )
}

pub(super) fn households(count: u32) -> String {
    format!(
        "{} member {}",
        human_numbers::grouped(u128::from(count)),
        if count == 1 {
            "household"
        } else {
            "households"
        }
    )
}

/// A share in basis points as a percentage, with no trailing zero.
fn percent(basis_points: u16) -> String {
    let (whole, hundredths) = (basis_points / 100, basis_points % 100);
    if hundredths == 0 {
        return format!("{whole}%");
    }
    let hundredths = format!("{hundredths:02}");
    format!("{whole}.{}%", hundredths.trim_end_matches('0'))
}

/// The pay our member households give up in a period in which every one of them stops: their
/// people's hours at the workplace at their rate. `None` where the world discloses no pay.
fn lost_pay(notice: OrganizerStrikeNotice) -> Option<i128> {
    let pay = notice.pay?;
    i128::from(pay.rate_micros_per_hour).checked_mul(i128::from(pay.member_hours))
}

/// What the fund paid the members who stopped in the period the view is of, for the period's news: a strike can
/// empty our account in one period, and the news says where the money went.
pub(super) fn paid_news(view: &OrganizerView) -> Option<String> {
    let closed = view.strike?.fund?.closed?;
    (closed.period == view.period && closed.strike_pay_households > 0).then(|| {
        format!(
            "Our strike fund paid {} to {} on strike.",
            human_numbers::money(closed.strike_pay_micros),
            households(closed.strike_pay_households)
        )
    })
}

const ORDERS_UNKNOWN: &str =
    "not known. The world did not disclose the orders on the fund for this period.";

fn append_account(text: &mut String, flows: Option<OrganizerStrikeFundFlows>) {
    match flows {
        Some(flows) => {
            let _ = writeln!(
                text,
                "Our account · {} as period {} opens",
                human_numbers::money(flows.cash_micros),
                flows.period
            );
        }
        None => text.push_str(
            "Our account · not known. The world did not disclose the fund's money for this period.\n",
        ),
    }
}

fn append_dues(text: &mut String, notice: OrganizerStrikeNotice) {
    match notice.fund.and_then(|fund| fund.dues_share_bps) {
        Some(share) => {
            let _ = writeln!(
                text,
                "Dues · {} of each member household's pay, every period",
                percent(share)
            );
        }
        None => text.push_str("Dues · none. This campaign takes no dues from its members.\n"),
    }
    match notice.fund.and_then(|fund| fund.flows) {
        Some(flows) if flows.dues_households == 0 => {
            let _ = writeln!(
                text,
                "Dues ordered for period {} · no member household is ordered to pay dues.",
                flows.period
            );
        }
        Some(flows) => {
            let pay = if flows.dues_households == 1 {
                "pays"
            } else {
                "pay"
            };
            let _ = writeln!(
                text,
                "Dues ordered for period {} · {} {pay}. The amount is not known until their wages are paid.",
                flows.period,
                households(flows.dues_households)
            );
        }
        None => {
            let _ = writeln!(text, "Dues ordered · {ORDERS_UNKNOWN}");
        }
    }
}

fn append_strike_pay(text: &mut String, flows: Option<OrganizerStrikeFundFlows>) {
    match flows {
        Some(flows) if flows.strike_pay_households == 0 => {
            let _ = writeln!(
                text,
                "Strike pay ordered for period {} · none. No member household is ordered strike pay.",
                flows.period
            );
        }
        Some(flows) => {
            let _ = writeln!(
                text,
                "Strike pay ordered for period {} · {} to {}",
                flows.period,
                human_numbers::money(flows.strike_pay_micros),
                households(flows.strike_pay_households)
            );
        }
        None => {
            let _ = writeln!(text, "Strike pay ordered · {ORDERS_UNKNOWN}");
        }
    }
}

const RECEIPTS_UNKNOWN: &str =
    "not known. The world did not disclose the receipts of the period that closed.";

/// What the fund took in dues and paid in strike pay in the period that closed, from that
/// period's receipts.
fn append_closed(text: &mut String, closed: Option<OrganizerStrikeFundClosed>) {
    match closed {
        Some(closed) if closed.dues_households == 0 => {
            let _ = writeln!(
                text,
                "Dues collected last period · none. No member household's dues took money in period {}.",
                closed.period
            );
        }
        Some(closed) => {
            let _ = writeln!(
                text,
                "Dues collected last period · {} from {} in period {}",
                human_numbers::money(closed.dues_micros),
                households(closed.dues_households),
                closed.period
            );
        }
        None => {
            let _ = writeln!(text, "Dues collected last period · {RECEIPTS_UNKNOWN}");
        }
    }
    match closed {
        Some(closed) if closed.strike_pay_households == 0 => {
            let _ = writeln!(
                text,
                "Strike pay paid last period · none. No member household was paid strike pay in period {}.",
                closed.period
            );
        }
        Some(closed) => {
            let _ = writeln!(
                text,
                "Strike pay paid last period · {} to {} in period {}",
                human_numbers::money(closed.strike_pay_micros),
                households(closed.strike_pay_households),
                closed.period
            );
        }
        None => {
            let _ = writeln!(text, "Strike pay paid last period · {RECEIPTS_UNKNOWN}");
        }
    }
}

/// Who our members are, by households where the roster holds slices of a workplace's groups.
fn append_members(text: &mut String, view: &OrganizerView) {
    match &view.meeting {
        Some(notice) => {
            let _ = writeln!(text, "Our members · {}", super::membership::members(notice));
        }
        None => text.push_str(
            "Our members · not known. This campaign keeps no organization book, so the view carries no member count.\n",
        ),
    }
}

fn append_lost_pay(text: &mut String, view: &OrganizerView, notice: OrganizerStrikeNotice) {
    match (notice.pay, lost_pay(notice)) {
        (Some(pay), Some(lost)) => {
            let _ = writeln!(
                text,
                "Members' lost pay · {} a period if every one of our households stops ({} an hour × {} hours)",
                human_numbers::money(lost),
                human_numbers::money(i128::from(pay.rate_micros_per_hour)),
                human_numbers::grouped(u128::from(pay.member_hours))
            );
            let sliced = view
                .meeting
                .as_ref()
                .map_or(0, super::membership::slice_households);
            if sliced > 0 {
                let _ = writeln!(
                    text,
                    "Our slices' lost pay · not known. The world discloses the hours of the groups we hold whole, not the {} we hold in slices.",
                    households_held(sliced)
                );
            }
        }
        _ => {
            let _ = writeln!(
                text,
                "Members' lost pay · not known. The world did not disclose our members' rate and hours at {}.",
                view.workplace_label
            );
        }
    }
}

/// How long the fund pays our households who stop. Strike pay is the pay a household gives up
/// while the money lasts, so with every member household out and nothing coming in the fund
/// carries its cash over their lost pay. That is its shortest life: a household that works
/// draws no strike pay.
fn lasts(view: &OrganizerView, notice: OrganizerStrikeNotice) -> String {
    let cash = notice
        .fund
        .and_then(|fund| fund.flows)
        .map(|flows| flows.cash_micros);
    match (cash, lost_pay(notice)) {
        (None, None) => "not known. It needs the fund's money and our members' lost pay, and the view carries neither.".into(),
        (Some(_), None) => "not known. It needs our members' lost pay, and the world did not disclose their rate and hours.".into(),
        (None, Some(_)) => "not known. It needs the fund's money, and the world did not disclose it for this period.".into(),
        (Some(_), Some(lost)) if lost <= 0 => format!(
            "not counted. Our member households have no hours at {} in this period, so a stoppage costs them no pay.",
            view.workplace_label
        ),
        (Some(cash), Some(lost)) if cash < lost => format!(
            "less than one period. If every one of our households stops, it pays {} of the {} they give up in the first period out.",
            human_numbers::money(cash),
            human_numbers::money(lost)
        ),
        (Some(cash), Some(lost)) => {
            let full = cash / lost;
            format!(
                "{} full {} if every one of our households stops and no dues or collections come in",
                human_numbers::grouped(full.unsigned_abs()),
                if full == 1 { "period" } else { "periods" }
            )
        }
    }
}

/// The body of the reading.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    let Some(view) = client
        .view
        .as_ref()
        .filter(|_| client.campaign == Some(*session.campaign.as_uuid()))
    else {
        return "No strike fund reading is available.".into();
    };
    let Some(notice) = view.strike else {
        return "This campaign offers no call of a stoppage, so it keeps no strike fund.".into();
    };
    if live_view(client, session).is_none() {
        return "The strike fund is read at the live period. Return Live to read it.".into();
    }
    let flows = notice.fund.and_then(|fund| fund.flows);
    let mut text = format!(
        "{QUESTION}\n\n{} · read at period {}\n\n",
        view.workplace_label, view.period
    );
    append_account(&mut text, flows);
    append_members(&mut text, view);
    append_dues(&mut text, notice);
    append_strike_pay(&mut text, flows);
    append_closed(
        &mut text,
        notice
            .fund
            .and_then(|fund| fund.closed)
            .filter(|closed| closed.period == view.period),
    );
    append_lost_pay(&mut text, view, notice);
    let _ = write!(
        text,
        "The fund lasts · {}\n\nStrike pay is the pay a member household gives up while it is out, for as long as the money lasts. It goes only to our own households who stop, and a household that works draws none. What we ask does not change it.",
        lasts(view, notice)
    );
    text
}
