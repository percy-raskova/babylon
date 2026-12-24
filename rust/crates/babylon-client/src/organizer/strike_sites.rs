//! Where to call a stoppage (ADR349): the forecast of a call at each workplace where the
//! organization may call, and the controls that draft a call there.
//!
//! The reading answers its own question. The strike fund says how long we can pay the members
//! who stop; this page says where a stoppage costs the employer more than it costs the strikers,
//! and whether a call there would win. It reads only the committed organizer view of the live
//! period. The forecast is the world's: the weighings' own rules, run on the period as it opens
//! (R5). The client computes none of it. A figure the view does not carry is stated as not known,
//! with what is missing, and is never shown as zero (UI-07). The cards of `strike_cards` lead the
//! page, and this reading holds the figures behind them, in the cards' order. The known view shows
//! the forecast at the workplaces where we have members; the full view adds who decides there, what
//! each figure is read from, and the premises and rules in words (R6).
use super::ui::OrganizerAction;
use super::{OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{
    OrganizationContract, OrganizerChoice, OrganizerStrikeAskForecast,
    OrganizerStrikeDeciderForecast, OrganizerStrikeForecast, OrganizerStrikePeriodForecast,
    OrganizerStrikeTerms, ORGANIZER_MAX_ASKED_STEPS,
};
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Where to strike";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str = "Where do we call a stoppage, and would it win?";

/// The asks the reading's controls draft at every workplace: the three the board's cards offer
/// (the Director's ruling of 2026-12-09). [`offered_asks`] adds the most that a call wins there.
const ASKS: [u16; 3] = [1, 4, ORGANIZER_MAX_ASKED_STEPS];

/// The forecast's premises, as ADR349 R5 states them on the screen.
const PREMISES: &str = "The forecast holds the world to five premises:\n1. The economy is held as the period opens: each household's cash, its hours on the rolls and its rate stay as they are.\n2. The employer's ask is on the mean hours its waged people worked over its last thirteen periods with no hours withheld there, the periods its lost profit is read from, as the employer fixes it when the call is first put. A workplace with no such hours has no forecast.\n3. A period with every waged hour there withheld costs the employer its usual profit and the wear of its machines, which age whether or not anyone runs them. Where owners or their unpaid family work there too they keep working, and the employer loses the part of that profit and wear that the waged hours make, by hours on the rolls. A maker with finished goods on hand sells from them until they run out, and keeps the profit on what it sells. A period with only some hours withheld is struck too, and what it costs the employer is not known: the forecast counts it both ways, as what a full stoppage costs and as nothing.\n4. Our fund holds its cash as the period opens and takes nothing more.\n5. It looks one year ahead, the year the households and the employer count within.";

/// The rules each figure comes from, in words (R6, the full view).
const RULES: &str = "RULES · FULL VIEW\nA household stops, or stays out, while all three hold: something is asked there; it has money of its own, or a fund pays it, or it goes without already at full work; and what stoppages there have cost it within the last year, with what this period would cost it (its pay there less what a fund pays it, never less than nothing), is less than a year of what is asked on its own hours. A member share decides apart from the rest of its group.\nA period with any hours withheld at the workplace is struck. A struck period's lost profit is the mean of the workplace's profit over its last unstruck periods, a year of them at most, less its profit in the struck period, never less than nothing.\nThe employer gives way at the close of a struck period when what stoppages at the workplace have cost it within the last year, its lost profit, is more than a year of what is asked.";

/// Whether the board offers the reading: the live view's campaign offers a call, as for the
/// strike fund.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    super::strike_fund::has_entry(client, session)
}

/// Whether `workplace` is a place the view lets us call: our own (`None`), or another where the
/// roster holds members (R1).
fn offered(view: &OrganizerView, workplace: Option<OrganizerStrikeTerms>) -> bool {
    view.strike.is_some()
        && workplace.is_none_or(|terms| view.other_strike_workplaces.contains(&terms))
}

/// Whether one of the reading's controls is shown now, or `None` for any other control: the
/// board's control that opens it, and, while it is open, the calls at the places it lists.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    match action {
        OrganizerAction::Inspect(OrganizerInspector::StrikeSites) => {
            Some(open.lists_boards() && has_entry(client, session))
        }
        OrganizerAction::Choose(OrganizerChoice::CallStrike { workplace, .. })
            if open == OrganizerInspector::StrikeSites =>
        {
            Some(
                super::strike_fund::live_view(client, session)
                    .is_some_and(|view| offered(view, workplace)),
            )
        }
        _ => None,
    }
}

/// The first bytes of a workplace's site, in hex: the view names no workplace but our own.
pub(super) fn site_words(terms: OrganizerStrikeTerms) -> String {
    terms.site_id[..4]
        .iter()
        .fold(String::new(), |mut words, byte| {
            let _ = write!(words, "{byte:02x}");
            words
        })
}

/// The words for a workplace a call names: ours by its label, another by the label the campaign
/// captured for a workplace of its county (ADR360 R2), or by its site where the view carries no
/// name for it.
pub(super) fn workplace_name(
    view: &OrganizerView,
    workplace: Option<OrganizerStrikeTerms>,
) -> String {
    workplace.map_or_else(
        || view.workplace_label.clone(),
        |terms| {
            view.county_workplaces
                .iter()
                .find(|row| row.workplace == terms)
                .map_or_else(
                    || {
                        format!(
                            "Another workplace of our members (site {})",
                            site_words(terms)
                        )
                    },
                    |row| row.label.clone(),
                )
        },
    )
}

/// The place a forecast row is of, as a call names it: `None` for our own workplace.
fn call_workplace(
    view: &OrganizerView,
    row: &OrganizerStrikeForecast,
) -> Option<OrganizerStrikeTerms> {
    view.other_strike_workplaces
        .contains(&row.workplace)
        .then_some(row.workplace)
}

/// The forecast of the place a call names, where the view carries one.
pub(super) fn forecast_at(
    view: &OrganizerView,
    workplace: Option<OrganizerStrikeTerms>,
) -> Option<&OrganizerStrikeForecast> {
    view.strike_forecast
        .iter()
        .find(|row| call_workplace(view, row) == workplace)
}

pub(super) fn periods(count: u32) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(u128::from(count)),
        if count == 1 { "period" } else { "periods" }
    )
}

/// An ask, as the board's cards name it: its share of the rate and its steps.
pub(super) fn ask_words(asked_steps: u16) -> String {
    let steps = if asked_steps == 1 { "step" } else { "steps" };
    format!(
        "Ask {} ({asked_steps} {steps})",
        super::presentation::asked_percent(asked_steps)
    )
}

/// L against W: what the employer loses for each dollar of pay the strikers give up, to the cent
/// and rounded down. Not counted where the strikers give up nothing.
pub(super) fn loss_per_dollar(row: &OrganizerStrikeForecast) -> String {
    if row.strikers_pay_micros <= 0 {
        return "not counted. Nobody there gives up pay in a stoppage.".into();
    }
    let micros = row
        .lost_profit_micros
        .checked_mul(100)
        .map(|scaled| scaled / row.strikers_pay_micros)
        .and_then(|cents| cents.checked_mul(10_000));
    match micros {
        Some(micros) => format!(
            "the employer loses {} for each $1 of pay the strikers give up",
            human_numbers::currency_to_cent(micros)
        ),
        None => "not counted. The figures pass what the client can divide.".into(),
    }
}

/// What of L is the wear of machines left idle, where any is (ADR406).
pub(super) fn wear_words(row: &OrganizerStrikeForecast) -> String {
    row.lost_profit_micros
        .checked_sub(row.lost_usual_profit_micros)
        .filter(|wear| *wear > 0)
        .map_or_else(String::new, |wear| {
            format!(
                ", {} of it the wear of machines left idle",
                human_numbers::currency_to_cent(wear)
            )
        })
}

/// The finished goods the employer holds, in periods of its sales, and what they do to a stoppage (ADR406 R3).
pub(super) fn stock_words(row: &OrganizerStrikeForecast) -> String {
    match row.finished_goods_bps {
        None => "none. It makes nothing it can hold, so a stoppage costs it from the first period.".into(),
        // Under a hundredth of a period reads as nothing.
        Some(bps) if bps < 100 => {
            "none. A stoppage costs it from the first period.".into()
        }
        Some(bps) => format!(
            "{}.{:02} periods of its sales. It sells from them while people are out, so a stoppage costs it little until they run out.",
            human_numbers::grouped(u128::from(bps / 10_000)),
            bps % 10_000 / 100
        ),
    }
}

/// How much a reading shows (ADR349 R6): what the organization knows, or in god mode's full view also what
/// the forecast read and the rules it ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    /// What the organization knows.
    Known,
    /// God mode's full view.
    Full,
}

/// Whether the call wins, at the close of which period, both ways premise 3 reads a period with only some hours
/// withheld.
pub(super) fn outcome_words(ask: &OrganizerStrikeAskForecast) -> String {
    match (ask.wins_after, ask.wins_after_full_only) {
        (None, None) => "LOSES".into(),
        (Some(first), Some(last)) if first == last => format!("WINS after {}", periods(first)),
        (Some(first), Some(last)) => format!(
            "WINS after {} if a part stoppage makes no profit, after {} if it makes the usual profit",
            periods(first),
            periods(last)
        ),
        (Some(first), None) => format!(
            "WINS after {} if a part stoppage makes no profit; LOSES if it makes the usual profit",
            periods(first)
        ),
        (None, Some(last)) => format!(
            "LOSES if a part stoppage makes no profit; WINS after {} if it makes the usual profit",
            periods(last)
        ),
    }
}

/// A household group's number at a workplace, in the order the forecast lists the groups there: the view names no
/// group.
fn group_number(ask: &OrganizerStrikeAskForecast, household: &[u8; 32]) -> usize {
    let mut seen = Vec::new();
    for decider in &ask.deciders {
        if !seen.contains(&&decider.household) {
            seen.push(&decider.household);
        }
    }
    seen.iter()
        .position(|group| *group == household)
        .map_or(0, |at| at + 1)
}

/// Who a decider is: a member share of a household group, the rest of a group beside its share, or a group
/// deciding whole.
fn decider_words(
    ask: &OrganizerStrikeAskForecast,
    decider: &OrganizerStrikeDeciderForecast,
) -> String {
    let group = group_number(ask, &decider.household);
    match decider.members {
        Some(members) => format!(
            "Our members, {} {} of household group {group}",
            human_numbers::grouped(u128::from(members)),
            if members == 1 {
                "household"
            } else {
                "households"
            }
        ),
        None if ask
            .deciders
            .iter()
            .any(|other| other.household == decider.household && other.members.is_some()) =>
        {
            format!("The rest of household group {group}")
        }
        None => format!("Household group {group}, deciding as one"),
    }
}

/// Each decider's periods out (PF5).
fn decider_lines(text: &mut String, ask: &OrganizerStrikeAskForecast) {
    for decider in &ask.deciders {
        let _ = write!(
            text,
            "\n  {} · {} hours a period · out {} with no strike pay, {} with our fund",
            decider_words(ask, decider),
            human_numbers::grouped(u128::from(decider.hours)),
            periods(decider.out_without_fund),
            periods(decider.out_with_fund),
        );
    }
}

/// The periods of the year with the fund behind the call, as the forecast runs them were the employer never to
/// give way: the hours withheld at each and the employer's count at each close.
fn period_lines(text: &mut String, ask: &OrganizerStrikeAskForecast) {
    let periods = &ask.periods;
    if periods.iter().all(|period| period.withheld_hours == 0) {
        text.push_str("\n  Nobody there stops, with our fund or without it.");
        return;
    }
    let joined = |figure: &dyn Fn(&OrganizerStrikePeriodForecast) -> String| {
        periods.iter().map(figure).collect::<Vec<_>>().join(" · ")
    };
    let _ = write!(
        text,
        "\n  Hours withheld each period, with our fund · {}",
        joined(&|period| human_numbers::grouped(u128::from(period.withheld_hours)))
    );
    let part = periods
        .iter()
        .any(|period| period.count_if_no_profit_micros != period.count_if_full_only_micros);
    if part {
        let _ = write!(
            text,
            "\n  The employer's count at each close, if a part stoppage makes no profit · {}\n  The employer's count at each close, if a part stoppage makes the usual profit · {}",
            joined(&|period| human_numbers::currency_to_cent(period.count_if_no_profit_micros)),
            joined(&|period| human_numbers::currency_to_cent(period.count_if_full_only_micros)),
        );
    } else {
        let _ = write!(
            text,
            "\n  The employer's count at each close · {}",
            joined(&|period| human_numbers::currency_to_cent(period.count_if_no_profit_micros)),
        );
    }
}

/// How the call goes at one ask: what makes the employer give way, how long the strikers hold out and the outcome.
fn known_ask(text: &mut String, ask: &OrganizerStrikeAskForecast) {
    let needed = ask.periods_needed.map_or_else(
        || "more than a year with everyone out".into(),
        |count| format!("{} with everyone out", periods(count)),
    );
    let _ = write!(
        text,
        "\nAsk {} · the employer gives way past {} of losses: {needed} · the strikers hold out {} with our fund, {} without · {}",
        super::presentation::asked_percent(ask.asked_steps),
        human_numbers::currency_to_cent(ask.year_of_ask_micros),
        periods(ask.struck_with_fund),
        periods(ask.struck_without_fund),
        outcome_words(ask),
    );
}

/// The same with all that the forecast read (R6, the full view): each decider's periods out and the employer's
/// count over the year.
fn full_ask(text: &mut String, ask: &OrganizerStrikeAskForecast) {
    let needed = ask.periods_needed.map_or_else(
        || "a year of full stoppage would not make the employer give way".into(),
        |count| {
            format!(
                "the employer gives way after {} of full stoppage",
                periods(count)
            )
        },
    );
    let _ = write!(
        text,
        "\n{} · {needed} · hours are withheld there {} with no strike pay, {} with our fund · {} · a year of the ask: {}",
        ask_words(ask.asked_steps),
        periods(ask.struck_without_fund),
        periods(ask.struck_with_fund),
        outcome_words(ask),
        human_numbers::currency_to_cent(ask.year_of_ask_micros)
    );
    decider_lines(text, ask);
    period_lines(text, ask);
}

/// The most a call is sure to win at a workplace, in steps, and the periods it takes.
pub(super) fn most_won(row: &OrganizerStrikeForecast) -> Option<(u16, u32)> {
    row.asks
        .iter()
        .filter_map(|ask| {
            Some((
                ask.asked_steps,
                ask.wins_after?.max(ask.wins_after_full_only?),
            ))
        })
        .max_by_key(|(steps, _)| *steps)
}

/// The asks a workplace's controls draft, the least first: the three every place has, and the most that the
/// forecast is sure a call wins there, so what the reading says can be won can be called.
pub(super) fn offered_asks(row: Option<&OrganizerStrikeForecast>) -> Vec<u16> {
    let mut asks = ASKS.to_vec();
    asks.extend(row.and_then(most_won).map(|(steps, _)| steps));
    asks.sort_unstable();
    asks.dedup();
    asks
}

/// Whether the view forecasts a call where our members work, and shows none that could win at any of them.
pub(super) fn none_wins(view: &OrganizerView) -> bool {
    !view.strike_forecast.is_empty()
        && view
            .strike_forecast
            .iter()
            .flat_map(|row| &row.asks)
            .all(|ask| ask.wins_after.or(ask.wins_after_full_only).is_none())
}

/// What a call at a workplace can win, in a line above its figures.
fn verdict(row: &OrganizerStrikeForecast) -> String {
    if let Some((steps, after)) = most_won(row) {
        return format!(
            "The most a call wins here · {} after {}",
            super::presentation::asked_percent(steps),
            periods(after)
        );
    }
    if row
        .asks
        .iter()
        .any(|ask| ask.wins_after.or(ask.wins_after_full_only).is_some())
    {
        return "No ask is sure to win here now. One may, by how a part stoppage goes.".into();
    }
    format!(
        "No ask wins here now. {} lists the county's other workplaces.",
        super::organize_sites::TITLE
    )
}

/// One workplace's forecast, or what is missing where the view carries none for it.
fn append_workplace(
    text: &mut String,
    view: &OrganizerView,
    workplace: Option<OrganizerStrikeTerms>,
    shown: Shown,
) {
    let Some(row) = forecast_at(view, workplace) else {
        let _ = write!(
            text,
            "\n\n{}\nThe forecast · not known. The world disclosed none here: nobody there was paid a wage in the period that closed.",
            workplace_name(view, workplace)
        );
        return;
    };
    let _ = write!(
        text,
        "\n\n{}{}\n{}{}\nThe strikers' pay · {} a period: {} hours on the rolls at {} an hour\nThe employer's loss · {} a period with everyone paid there out{}; {}\nIts finished goods on hand · {}",
        workplace_name(view, workplace),
        if workplace.is_none() { " · our workplace" } else { "" },
        verdict(row),
        super::pay_cuts::board_line(view, workplace)
            .map_or_else(String::new, |line| format!("\n{line}")),
        human_numbers::currency_to_cent(row.strikers_pay_micros),
        human_numbers::grouped(u128::from(row.hours)),
        human_numbers::currency(row.rate_micros_per_hour),
        human_numbers::currency_to_cent(row.lost_profit_micros),
        wear_words(row),
        loss_per_dollar(row),
        stock_words(row),
    );
    if shown == Shown::Known {
        let asks = offered_asks(Some(row));
        for ask in &row.asks {
            if asks.contains(&ask.asked_steps) {
                known_ask(text, ask);
            }
        }
        return;
    }
    let _ = write!(
        text,
        "\nRead from · the mean profit of {} unstruck {}; stoppages there have cost the employer {} within the year",
        human_numbers::grouped(u128::from(row.unstruck_periods)),
        if row.unstruck_periods == 1 { "period" } else { "periods" },
        human_numbers::currency_to_cent(row.employer_count_micros),
    );
    for ask in &row.asks {
        full_ask(text, ask);
    }
}

/// What a won call pays, and for how long.
fn contract_words(view: &OrganizerView, contract: &OrganizationContract) -> String {
    let place = view
        .county_workplaces
        .iter()
        .find(|row| {
            (row.workplace.site_id, row.workplace.unit_id) == (contract.site_id, contract.unit_id)
        })
        .map_or(&view.workplace_label, |row| &row.label);
    format!(
        "{place}: {} more an hour, from period {} through {}",
        human_numbers::currency_to_cent(contract.rise_micros_per_hour),
        contract.from_period,
        contract.last_period
    )
}

/// The calls the employer gave way to in the period the view is of, for the period's news: a won raise holds from
/// the period after.
pub(super) fn won_news(view: &OrganizerView) -> Vec<String> {
    view.won_contracts
        .iter()
        .filter(|contract| Some(contract.from_period) == view.period.checked_add(1))
        .map(|contract| {
            format!(
                "WE WON THE STRIKE. The employer gave way.\n{}.",
                contract_words(view, contract)
            )
        })
        .collect()
}

/// How the standing call goes, for the period's news: what is asked, and what stoppages there have cost the
/// employer of what makes it give way, where the view carries a forecast there.
pub(super) fn standing_news(view: &OrganizerView) -> Option<String> {
    let call = view.strike.and_then(|notice| notice.call)?;
    let mut news = format!(
        "OUR CALL STANDS at {} since period {}: {} more an hour.",
        workplace_name(view, call.workplace),
        call.called_period,
        super::presentation::asked_percent(call.asked_steps)
    );
    let figures = forecast_at(view, call.workplace).and_then(|row| {
        let ask = row
            .asks
            .iter()
            .find(|ask| ask.asked_steps == call.asked_steps)?;
        Some((row.employer_count_micros, ask.year_of_ask_micros))
    });
    if let Some((lost, gives_way)) = figures {
        let _ = write!(
            news,
            " Stoppages there have cost the employer {} within the year; it gives way past {}.",
            human_numbers::currency_to_cent(lost),
            human_numbers::currency_to_cent(gives_way)
        );
    }
    Some(news)
}

/// The contracts we have won and the raise each holds.
fn append_won(text: &mut String, view: &OrganizerView) {
    if view.won_contracts.is_empty() {
        return;
    }
    text.push_str("\n\nWhat our calls have won:");
    for contract in &view.won_contracts {
        let _ = write!(text, "\n{}", contract_words(view, contract));
    }
}

/// The standing call, where one stands: a call elsewhere waits until it is withdrawn.
fn append_standing(text: &mut String, view: &OrganizerView) {
    if let Some(call) = view.strike.and_then(|notice| notice.call) {
        let _ = write!(
            text,
            "\n\nA call stands at {} since period {}. Withdraw it before calling anywhere else: one call stands at a time.",
            workplace_name(view, call.workplace),
            call.called_period
        );
    }
}

/// The body of the reading.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    view_shown: Perspective,
    god_mode: GodMode,
) -> String {
    let Some(view) = client
        .view
        .as_ref()
        .filter(|_| client.campaign == Some(*session.campaign.as_uuid()))
    else {
        return "No forecast of a call is available.".into();
    };
    if view.strike.is_none() {
        return "This campaign offers no call of a stoppage, so there is nowhere to strike.".into();
    }
    let Some(view) = super::strike_fund::live_view(client, session) else {
        return "Where to strike is read at the live period. Return Live to read it.".into();
    };
    let shown = if god_mode == GodMode::On && view_shown == Perspective::FullObserver {
        Shown::Full
    } else {
        Shown::Known
    };
    let mut text = String::new();
    if view.strike_forecast.is_empty() {
        text.push_str("The forecast · not known. It is read from the receipts of the period that closed, and the world disclosed none for this period. Before the first close there is none.");
    } else {
        let _ = write!(
            text,
            "The figures behind the cards, for a call put in period {}",
            view.period
        );
        for prospect in super::strike_cards::prospects(view) {
            append_workplace(&mut text, view, prospect.workplace, shown);
        }
    }
    append_standing(&mut text, view);
    append_won(&mut text, view);
    if shown == Shown::Full {
        let _ = write!(text, "\n\n{PREMISES}\n\n{RULES}");
    }
    text
}

/// The places a call may be put, our own first, as the view lists them.
pub(super) fn places(view: &OrganizerView) -> Vec<Option<OrganizerStrikeTerms>> {
    if view.strike.is_none() {
        return Vec::new();
    }
    std::iter::once(None)
        .chain(view.other_strike_workplaces.iter().copied().map(Some))
        .collect()
}
