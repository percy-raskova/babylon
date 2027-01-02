//! The strike fund behind a call of a stoppage (ADR323 PF3, PER-403).
//!
//! The page is its own, because it answers its own question: the cards of the call say what
//! we ask, and this page says how long our fund can pay the members who stop. Its cards are
//! `fund_cards`, and what they say is reckoned here, from the committed organizer view of the
//! live period alone. What the fund took and paid in the period that
//! closed comes from that period's receipts, which the world discloses beside the orders. A
//! figure the view does not carry is stated as not known, with what is missing, and is never
//! shown as zero (UI-07).
use super::ui::OrganizerAction;
use super::{OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{OrganizerStrikeNotice, OrganizerView};
use babylon_practice_contract::OrganizerStrikeFundClosed;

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
pub(super) fn households_held(count: u128) -> String {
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
pub(super) fn percent(basis_points: u16) -> String {
    let (whole, hundredths) = (basis_points / 100, basis_points % 100);
    if hundredths == 0 {
        return format!("{whole}%");
    }
    let hundredths = format!("{hundredths:02}");
    format!("{whole}.{}%", hundredths.trim_end_matches('0'))
}

/// The pay our member households give up in a period in which every one of them stops: their
/// people's hours at the workplace at their rate. `None` where the world discloses no pay.
pub(super) fn lost_pay(notice: OrganizerStrikeNotice) -> Option<i128> {
    let pay = notice.pay?;
    i128::from(pay.rate_micros_per_hour).checked_mul(i128::from(pay.member_hours))
}

/// What the fund paid the members who stopped in the period the view is of, for the period's news: a strike can
/// empty our account in one period, and the news says where the money went.
pub(super) fn paid_news(view: &OrganizerView) -> Option<String> {
    let closed = view.strike?.fund?.closed?;
    (closed.period == view.period && closed.strike_pay_households > 0)
        .then(|| paid_words(closed.strike_pay_micros, closed.strike_pay_households))
}

/// What the fund paid, and to how many.
pub(super) fn paid_words(micros: i128, paid: u32) -> String {
    format!(
        "Our strike fund paid {} to {} on strike.",
        human_numbers::money(micros),
        households(paid)
    )
}

/// What the fund took and paid in the period the view is of, by its receipts.
pub(super) fn closed(
    view: &OrganizerView,
    notice: OrganizerStrikeNotice,
) -> Option<OrganizerStrikeFundClosed> {
    notice
        .fund?
        .closed
        .filter(|closed| closed.period == view.period)
}

/// How long the fund could pay our households.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lasts {
    /// The view doesn't carry what it takes to say.
    Unknown { missing: &'static str },
    /// Our households have no hours at the workplace, so a stoppage costs them no pay.
    NothingLost,
    /// Less than one period: the money we have, and the pay they give up in one.
    PartOfOne { cash: i128, lost: i128 },
    /// This many full periods, at least one.
    Periods(u128),
}

/// How long the fund pays our households who stop. Strike pay is the pay a household gives up
/// while the money lasts, so with every member household out and nothing coming in the fund
/// carries its cash over their lost pay. That is its shortest life: a household that works
/// draws no strike pay.
pub(super) fn lasts(notice: OrganizerStrikeNotice) -> Lasts {
    let cash = notice
        .fund
        .and_then(|fund| fund.flows)
        .map(|flows| flows.cash_micros);
    match (cash, lost_pay(notice)) {
        (None, None) => Lasts::Unknown {
            missing: "the fund's money or the pay our members would give up",
        },
        (Some(_), None) => Lasts::Unknown {
            missing: "the pay our members would give up",
        },
        (None, Some(_)) => Lasts::Unknown {
            missing: "the fund's money",
        },
        (Some(_), Some(lost)) if lost <= 0 => Lasts::NothingLost,
        (Some(cash), Some(lost)) if cash < lost => Lasts::PartOfOne { cash, lost },
        (Some(cash), Some(lost)) => Lasts::Periods((cash / lost).unsigned_abs()),
    }
}

/// The households that paid dues in the period that closed, and the pay they took home in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Payers {
    pub(super) households: u32,
    pub(super) period: u64,
    /// The dues over their share of it: a share is taken of the pay after tax (PF3).
    pub(super) take_home_micros: i128,
}

impl Payers {
    /// The most of them `cash` could pay for one period, at their average. Strike pay is the pay before tax, so it
    /// reaches fewer.
    pub(super) fn carried(self, cash: i128) -> i128 {
        (cash.max(0).saturating_mul(self.households.into()) / self.take_home_micros)
            .min(self.households.into())
    }
}

/// Everyone who paid dues, where members joined at work: their hours are not on the view, and their dues tell their
/// pay. None where nobody joined at work, or no dues came in with a share the view carries.
pub(super) fn payers(view: &OrganizerView, notice: OrganizerStrikeNotice) -> Option<Payers> {
    if super::membership::slice_households(view.meeting.as_ref()?) == 0 {
        return None;
    }
    let share = notice.fund?.dues_share_bps.filter(|share| *share > 0)?;
    let closed = closed(view, notice).filter(|closed| closed.dues_households > 0)?;
    let take_home_micros = closed.dues_micros.checked_mul(10_000)? / i128::from(share);
    (take_home_micros > 0).then_some(Payers {
        households: closed.dues_households,
        period: closed.period,
        take_home_micros,
    })
}

/// The body of the reading: nothing where the cards of `fund_cards` tell the fund, and otherwise why there is none.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    let Some(view) = client
        .view
        .as_ref()
        .filter(|_| client.campaign == Some(*session.campaign.as_uuid()))
    else {
        return "No strike fund reading is available.".into();
    };
    if view.strike.is_none() {
        return "This campaign offers no call of a stoppage, so it keeps no strike fund.".into();
    }
    if live_view(client, session).is_none() {
        return "The strike fund is read at the live period. Return Live to read it.".into();
    }
    String::new()
}
