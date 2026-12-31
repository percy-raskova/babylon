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
use super::{part_walkout, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{
    OrganizerView, StrikeEnd, StruckWorkplace, WorkplaceWalkout,
};
use babylon_practice_contract::{
    OrganizationContract, OrganizerChoice, OrganizerMemberHours, OrganizerRefusal,
    OrganizerStrikeAskForecast, OrganizerStrikeCall, OrganizerStrikeDeciderForecast,
    OrganizerStrikeForecast, OrganizerStrikePeriodForecast, OrganizerStrikeTerms,
    ORGANIZER_MAX_ASKED_STEPS,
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
const PREMISES: &str = "The forecast holds the world to five premises:\n1. The economy is held as the period opens: each household's cash, its hours on the rolls and its rate stay as they are.\n2. The employer's ask is on the mean hours its waged people worked over its last thirteen periods with no hours withheld there, the periods its lost profit is read from, as the employer fixes it when the call is first put. A workplace with no such hours has no forecast.\n3. A period with every waged hour there withheld costs the employer its usual profit and the wear of its machines, which age whether or not anyone runs them. Where owners or their unpaid family work there too they keep working, and the employer loses the part of that profit and wear that the waged hours make, by hours on the rolls. A maker with finished goods on hand sells from them until they run out, and keeps the profit on what it sells.";

/// The last two premises. What a part walkout costs ends the third (`part_walkout::PREMISE`).
const LAST_PREMISES: &str = "4. Our fund holds its cash as the period opens and takes nothing more.\n5. It looks one year ahead, the year the households and the employer count within.";

/// The rules each figure comes from, in words (R6, the full view).
const RULES: &str = "RULES · FULL VIEW\nA household stops, or stays out, while all three hold: something is asked there; it has money of its own, or a fund pays it, or it goes without already at full work; and what stoppages there have cost it within the last year, with what this period would cost it (its pay there less what a fund pays it, never less than nothing), is less than a year of what is asked on its own hours. A member share decides apart from the rest of its group.\nA period with any hours withheld at the workplace is struck. A struck period's lost profit is the mean of the workplace's profit over its last unstruck periods, a year of them at most, less the profit it would make in the struck period if nothing but the hours withheld were different, never less than nothing: a walkout costs what it stops.\nThe employer gives way at the close of a struck period when what stoppages at the workplace have cost it within the last year, its lost profit, is more than a year of what is asked.";

/// Whether the board offers the reading: the live view's campaign offers a call, as for the
/// strike fund.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    super::strike_fund::has_entry(client, session)
}

/// A workplace of the county by the name its record gives it.
pub(super) fn place(view: &OrganizerView, terms: OrganizerStrikeTerms) -> String {
    let named = view
        .county_workplaces
        .iter()
        .any(|row| row.workplace == terms)
        || view.other_strike_workplaces.contains(&terms);
    workplace_name(view, named.then_some(terms))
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
        OrganizerAction::Choose(OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::Strike(_) | OrganizerMemberHours::Workplaces,
        }) if open == OrganizerInspector::StrikeSites => Some(
            super::strike_fund::live_view(client, session)
                .is_some_and(|view| view.strike_help.is_some()),
        ),
        _ => None,
    }
}

/// The calls of our standing strike, the first one first: it can stand at several workplaces (ADR506).
pub(super) fn standing_calls(
    view: &OrganizerView,
) -> impl Iterator<Item = OrganizerStrikeCall> + '_ {
    view.strike
        .and_then(|strike| strike.call)
        .into_iter()
        .chain(view.strike_spread.iter().copied())
}

/// Whether a strike of ours stands anywhere.
pub(super) fn call_stands(view: &OrganizerView) -> bool {
    standing_calls(view).next().is_some()
}

/// Whether our strike stands at `workplace`: no second call is put there.
pub(super) fn call_stands_at(
    view: &OrganizerView,
    workplace: Option<OrganizerStrikeTerms>,
) -> bool {
    standing_calls(view).any(|call| call.workplace == workplace)
}

/// What the organization's hours can do for the strike at one workplace (ADR506).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Help {
    /// Members who work where the strike doesn't stand could give their hours there.
    CanGo(OrganizerStrikeTerms),
    /// They give their hours there now.
    Sent,
}

/// What members who work elsewhere can do for our strike at `workplace`, or none where it doesn't stand there or
/// nobody works elsewhere.
pub(super) fn help_at(
    view: &OrganizerView,
    workplace: Option<OrganizerStrikeTerms>,
) -> Option<Help> {
    let help = view.strike_help.as_ref()?;
    let place = help.stands_at.iter().copied().find(|place| {
        workplace.map_or_else(
            || !view.other_strike_workplaces.contains(place),
            |here| here == *place,
        )
    })?;
    if help.sent_to == Some(place) {
        return Some(Help::Sent);
    }
    help.someone_to_send.then_some(Help::CanGo(place))
}

/// Whether the contract would admit an order that sends the members to a strike, or brings them back from one. `None`
/// for an order that is about neither.
pub(super) fn admits_help(
    view: &OrganizerView,
    to: OrganizerMemberHours,
) -> Option<Result<(), OrganizerRefusal>> {
    let help = view.strike_help.as_ref();
    match to {
        OrganizerMemberHours::Strike(place) => {
            Some(match help.filter(|help| help.stands_at.contains(&place)) {
                None => Err(OrganizerRefusal::NoStrikeCalled),
                Some(help) if help.someone_to_send => Ok(()),
                Some(_) => Err(OrganizerRefusal::NoMemberToName),
            })
        }
        OrganizerMemberHours::Workplaces if help.is_some_and(|help| help.sent_to.is_some()) => {
            Some(Ok(()))
        }
        _ => None,
    }
}

/// The name of a workplace of our strike, given by its site and unit.
pub(super) fn place_name(view: &OrganizerView, place: OrganizerStrikeTerms) -> String {
    let named = view
        .other_strike_workplaces
        .contains(&place)
        .then_some(place);
    workplace_name(view, named)
}

/// The names of the workplaces our strike stands at, the first one first, joined as a sentence does.
pub(super) fn standing_places(view: &OrganizerView) -> String {
    let names: Vec<String> = standing_calls(view)
        .map(|call| workplace_name(view, call.workplace))
        .collect();
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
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

/// Missing figures alone do not tell us who earned a wage. Even a paid workforce
/// can lack a period of unstruck hours on which to price an ask (ADR349 R11).
pub(super) fn no_forecast(view: &OrganizerView) -> &'static str {
    if view.period == 0 {
        "The first forecast comes when a period closes."
    } else {
        "There's no forecast for this period. A forecast needs wage records and hours from a period without a strike."
    }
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

pub(super) fn periods(count: impl Into<u64>) -> String {
    let count = count.into();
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
            human_numbers::money(micros)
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
                human_numbers::money(wear)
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
    let _ = write!(
        text,
        "\n  The employer's count at each close · {}",
        joined(&|period| human_numbers::money(period.count_micros)),
    );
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
        human_numbers::money(ask.year_of_ask_micros),
        periods(ask.struck_with_fund),
        periods(ask.struck_without_fund),
        part_walkout::outcome(ask),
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
        part_walkout::outcome(ask),
        human_numbers::money(ask.year_of_ask_micros)
    );
    decider_lines(text, ask);
    period_lines(text, ask);
}

/// The most a call wins at a workplace, in steps, and the periods it takes.
pub(super) fn most_won(row: &OrganizerStrikeForecast) -> Option<(u16, u32)> {
    row.asks
        .iter()
        .filter_map(|ask| Some((ask.asked_steps, ask.wins_after?)))
        .max_by_key(|(steps, _)| *steps)
}

/// The raise people are ready to ask for in the next period, in steps: a unit of readiness for each (PER-56). None
/// where the campaign has no agitation terms, which asks no readiness of a call.
pub(super) fn ready_steps(view: &OrganizerView) -> Option<u16> {
    view.agitation.map(|notice| {
        u16::try_from(notice.workplace_readiness_after_fade)
            .unwrap_or(ORGANIZER_MAX_ASKED_STEPS)
            .min(ORGANIZER_MAX_ASKED_STEPS)
    })
}

/// What people are ready to ask for, in a sentence.
pub(super) fn ready_words(view: &OrganizerView) -> String {
    match ready_steps(view) {
        None | Some(0) => "People there aren't ready to ask for a raise yet.".into(),
        Some(steps) => format!(
            "People there are ready to ask for {}.",
            super::presentation::asked_percent(steps)
        ),
    }
}

/// The least ask that wins at a workplace, in steps, where people aren't ready to ask for that much yet.
pub(super) fn out_of_reach(view: &OrganizerView, row: &OrganizerStrikeForecast) -> Option<u16> {
    let ready = ready_steps(view)?;
    row.asks
        .iter()
        .filter(|ask| ask.wins_after.is_some())
        .map(|ask| ask.asked_steps)
        .min()
        .filter(|least| *least > ready)
}

/// The workplace where a call takes the least to win, and what it takes, where a call could win but people aren't
/// ready to ask for enough at any of them.
pub(super) fn waits_for_readiness(view: &OrganizerView) -> Option<(&OrganizerStrikeForecast, u16)> {
    let wins: Vec<_> = view
        .strike_forecast
        .iter()
        .filter(|row| contract_at(view, row.workplace).is_none() && most_won(row).is_some())
        .collect();
    let short: Vec<_> = wins
        .iter()
        .filter_map(|row| Some((*row, out_of_reach(view, row)?)))
        .collect();
    (short.len() == wins.len())
        .then(|| short.into_iter().min_by_key(|(_, least)| *least))
        .flatten()
}

/// The asks a workplace's controls draft, the least first: the three every place has, and the most that the
/// forecast has a call win there, so what the reading says can be won can be called.
pub(super) fn offered_asks(row: Option<&OrganizerStrikeForecast>) -> Vec<u16> {
    let mut asks = ASKS.to_vec();
    asks.extend(row.and_then(most_won).map(|(steps, _)| steps));
    asks.sort_unstable();
    asks.dedup();
    asks
}

/// The contract we won at `workplace` that still holds in the next period, if one does: no call goes there until it
/// ends (PF11).
pub(super) fn contract_at(
    view: &OrganizerView,
    workplace: OrganizerStrikeTerms,
) -> Option<&OrganizationContract> {
    let next = view.period.checked_add(1)?;
    view.won_contracts
        .iter()
        .find(|contract| contract.workplace() == workplace && contract.covers(next))
}

/// Coverage follows the contract even when no one earned a wage and the forecast is absent.
pub(super) fn contract_for_call(
    view: &OrganizerView,
    workplace: Option<OrganizerStrikeTerms>,
) -> Option<&OrganizationContract> {
    if let Some(terms) = workplace {
        return contract_at(view, terms);
    }
    let next = view.period.checked_add(1)?;
    view.won_contracts.iter().find(|contract| {
        contract.covers(next) && super::pay_cuts::is_own(view, contract.workplace())
    })
}

/// Whether the view forecasts a call where our members work, and shows none that could win at any of them where we
/// may call.
pub(super) fn none_wins(view: &OrganizerView) -> bool {
    !view.strike_forecast.is_empty()
        && view
            .strike_forecast
            .iter()
            .filter(|row| contract_at(view, row.workplace).is_none())
            .flat_map(|row| &row.asks)
            .all(|ask| ask.wins_after.is_none())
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
    format!(
        "No ask wins here now. {} lists the county's other workplaces.",
        super::organize_sites::TITLE
    )
}

/// What a stoppage at the workplace of `row` costs both sides a period, and what the employer holds to sell.
pub(super) fn figures(row: &OrganizerStrikeForecast) -> String {
    format!(
        "The strikers' pay at today's rate · {} a period: {} hours on the rolls at {} an hour\nThe employer's loss · {} a period with everyone paid there out{}; {}\nIts finished goods on hand · {}",
        human_numbers::money(row.strikers_pay_micros),
        human_numbers::grouped(u128::from(row.hours)),
        human_numbers::money(row.rate_micros_per_hour),
        human_numbers::money(row.lost_profit_micros),
        wear_words(row),
        loss_per_dollar(row),
        stock_words(row),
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
            "\n\n{}\n{}",
            workplace_name(view, workplace),
            no_forecast(view)
        );
        return;
    };
    let _ = write!(
        text,
        "\n\n{}{}\n{}{}\n{}",
        workplace_name(view, workplace),
        if workplace.is_none() {
            " · our workplace"
        } else {
            ""
        },
        contract_at(view, row.workplace).map_or_else(
            || verdict(row),
            |contract| format!(
                "No call through period {}. The figures below are a forecast only.",
                contract.last_period
            ),
        ),
        super::pay_cuts::board_line(view, workplace)
            .map_or_else(String::new, |line| format!("\n{line}")),
        figures(row),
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
        human_numbers::money(row.employer_count_micros),
    );
    for ask in &row.asks {
        full_ask(text, ask);
    }
}

/// What a won call pays, and for how long.
fn contract_words(view: &OrganizerView, contract: &OrganizationContract) -> String {
    let place = place(view, contract.workplace());
    format!(
        "{place}: {} more an hour, from period {} through {}",
        human_numbers::money(contract.rise_micros_per_hour),
        contract.from_period,
        contract.last_period
    )
}

/// Only a contact made in this term's bargaining window counts against renewal.
fn demanded(view: &OrganizerView, contract: &OrganizationContract) -> bool {
    view.organizing_demands.iter().any(|demand| {
        demand.workplace == contract.workplace()
            && demand.period >= contract.bargaining_opens()
            && demand.period <= view.period
    })
}

/// The decision is made one period before the order resolves. At a county workplace
/// the investigation must precede the contact (ADR363 R1).
pub(super) fn bargaining_contact(
    view: &OrganizerView,
    contract: &OrganizationContract,
) -> Option<&'static str> {
    let next = view.period.checked_add(1)?;
    let at = contract.workplace();
    // A county inquiry or contact needs a dues agreement (ADR360 R2).
    view.strike?.fund?.dues_share_bps?;
    if !(contract.bargaining_opens()..=contract.last_period).contains(&next)
        || !super::organize_sites::listed(view, at)
        || demanded(view, contract)
    {
        return None;
    }
    if view
        .investigated_workplaces
        .iter()
        .any(|row| row.workplace == at && row.period <= view.period)
    {
        if view.organizing_demands.iter().any(|demand| {
            demand.workplace == at
                && demand.period < contract.bargaining_opens()
                && demand.stands_after(view.period)
        }) {
            return Some("Our earlier demand won't prevent renewal. Choose Organize here to make contact again.");
        }
        Some("Choose Organize here. A successful contact puts our demand on record.")
    } else if next < contract.last_period {
        Some("Choose Investigate now, then Organize here. A successful contact puts our demand on record.")
    } else {
        None
    }
}

/// A new demand in the bargaining window, or a call for the period after the contract, prevents renewal (PF11).
pub(super) const RENEWS: &str = "Unless we ask again, the raise we have renews.";

/// The current contract can still bar a call after bargaining has opened.
pub(super) fn bargaining_line(
    view: &OrganizerView,
    contract: &OrganizationContract,
) -> Option<String> {
    let next = view.period.checked_add(1)?;
    if !(contract.bargaining_opens()..=contract.last_period).contains(&next) {
        return None;
    }
    let action = if demanded(view, contract) {
        "Our demand is on record. The contract won't renew automatically.".to_owned()
    } else if let Some(contact) = bargaining_contact(view, contract) {
        format!("{contact} {RENEWS}")
    } else {
        format!("A new strike call must wait until the contract ends. {RENEWS}")
    };
    Some(format!(
        "Bargaining through period {}. {action}",
        contract.last_period
    ))
}

/// Tell the player before choosing the first order that can prevent renewal (PF11).
pub(super) fn bargaining_news(view: &OrganizerView, contract: &OrganizationContract) -> String {
    let mut news = format!(
        "BARGAINING OPENS at {} in period {}. We won {} more an hour through period {}.",
        place(view, contract.workplace()),
        contract.bargaining_opens(),
        human_numbers::money(contract.rise_micros_per_hour),
        contract.last_period
    );
    let condition = if let Some(action) = bargaining_contact(view, contract) {
        let _ = write!(news, " {action}");
        "a new demand or "
    } else {
        ""
    };
    if let Some(after) = contract.last_period.checked_add(1) {
        let _ = write!(
            news,
            " Without {condition}a strike call for period {after}, the contract renews."
        );
    }
    news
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

/// Whether we won a contract at `workplace` that no longer runs, and none runs there now.
pub(super) fn contract_ended(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> bool {
    let mut there = view
        .won_contracts
        .iter()
        .filter(|contract| contract.workplace() == workplace)
        .peekable();
    there.peek().is_some() && there.all(|contract| contract.last_period < view.period)
}

/// How our standing strike goes, for the period's news: at each workplace what is asked, and what stoppages there have
/// cost the employer of what makes it give way. Both amounts are the ones the rule weighs: the forecast prices a new
/// call on today's hours, and a standing one keeps the hours it was put on (ADR349 R11).
pub(super) fn standing_news(view: &OrganizerView, weighed: &[StruckWorkplace]) -> Option<String> {
    let news: Vec<String> = standing_calls(view)
        .map(|call| {
            let row = weighed.iter().find(|row| {
                call.workplace.map_or_else(
                    || !view.other_strike_workplaces.contains(&row.workplace),
                    |there| there == row.workplace,
                )
            });
            call_news(view, call, row)
        })
        .collect();
    (!news.is_empty()).then(|| news.join("\n"))
}

fn call_news(
    view: &OrganizerView,
    call: OrganizerStrikeCall,
    weighed: Option<&StruckWorkplace>,
) -> String {
    let mut news = format!(
        "OUR CALL STANDS at {} since period {}: {} more an hour.",
        workplace_name(view, call.workplace),
        call.called_period,
        super::presentation::asked_percent(call.asked_steps)
    );
    if let Some(weighed) = weighed {
        let _ = write!(
            news,
            " Stoppages there have cost the employer {} within the year; it gives way past {}.",
            human_numbers::money(weighed.stoppages_micros.into()),
            human_numbers::money(weighed.year_of_ask_micros.into())
        );
    }
    news
}

/// The contracts we have won and the raise each holds.
fn append_won(text: &mut String, view: &OrganizerView) {
    if view.won_contracts.is_empty() {
        return;
    }
    text.push_str("\n\nWhat our calls have won:");
    for contract in &view.won_contracts {
        let _ = write!(text, "\n{}", contract_words(view, contract));
        if let Some(line) = bargaining_line(view, contract) {
            let _ = write!(text, "\n{line}");
        }
    }
}

/// Where our strike stands, and what a call at another workplace does to it (ADR506).
fn append_standing(text: &mut String, view: &OrganizerView) {
    if !call_stands(view) {
        return;
    }
    text.push_str("\n\nOur strike stands:");
    for call in standing_calls(view) {
        let _ = write!(
            text,
            "\n{} since period {}",
            workplace_name(view, call.workplace),
            call.called_period
        );
    }
    text.push_str("\nA call at another workplace takes the same strike there. One fund pays everyone out, so each figure above for another workplace is what the fund would do for it alone.");
}

fn append_walkouts(text: &mut String, view: &OrganizerView, reports: &[WorkplaceWalkout]) {
    for report in reports.iter().filter(|row| offered(view, row.workplace)) {
        let walkout = report.walkout;
        let outcome = match walkout.end {
            // The tie of a walkout learns that the employer gave way a period after the contract does.
            StrikeEnd::Standing if super::strike_over::won_now(view, report.workplace) => {
                "The employer gave way"
            }
            StrikeEnd::Standing => "Workers were out last period",
            StrikeEnd::Won => "The employer gave way",
            StrikeEnd::CalledOff => "We withdrew the call",
            StrikeEnd::WentBack => "Workers returned to work",
        };
        let _ = write!(
            text,
            "Last walkout at {} · {outcome}\n{} {} withheld over {} starting in period {}\n\n",
            workplace_name(view, report.workplace),
            human_numbers::grouped(u128::from(walkout.hours)),
            if walkout.hours == 1 { "hour" } else { "hours" },
            periods(walkout.turns),
            walkout.began,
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
    append_walkouts(&mut text, view, &client.walkouts);
    // With no forecast yet, the card on the page says so and says when it comes.
    if !view.strike_forecast.is_empty() {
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
        let _ = write!(
            text,
            "\n\n{PREMISES} {}\n{LAST_PREMISES}\n\n{RULES}",
            part_walkout::PREMISE
        );
    }
    text.trim().to_owned()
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
