//! The nations of Wayne (ADR480): who lives in the county, what each nation's people spent against those who hold
//! power over them, and the public record of the fascist program, whom it takes from and whom it pays (R2 and R4 of
//! ADR367). It also says who works, who is shut out of work, and whom employers turn away (ADR482).
//!
//! The reading and the period's news read one page of the organizer's snapshot, `NationsPage`. All of it is public.
//! The game's fascists call their program the Homestead Preference, a name of the game's own.
use super::ui::OrganizerAction;
use super::{strike_fund, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{NationRow, NationsPage};
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "The nations of Wayne";

/// How often employers call back and let go someone they treat like everybody else, in ten-thousandths.
const ORDINARY: u64 = 10_000;
/// The game's own figure for the Black nation, by which the sources below are the ones that a page is read from.
const SHIPPED: (&str, u64) = ("black", 7_400);
/// Where the game's figures come from (ADR482).
const SOURCES: &str = "Calls back: 28 hiring experiments in this country, pooled in 2017, and for a prison record men in New York City, 2004. Let go: Federal Reserve counts from 1994 to 2016, women and men, which count people who quit too.\n";

/// The page the client holds, where it is `period`'s.
pub(super) fn page_at(client: &OrganizerClient, period: u64) -> Option<&NationsPage> {
    client.nations.as_ref().filter(|page| page.period == period)
}

/// Whether the board offers the reading: a page of the live view.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    strike_fund::live_view(client, session).is_some()
        && page_at(client, session.viewed_tick).is_some()
}

/// Whether the board's control for the reading is shown now, or `None` for any other control.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    (action == OrganizerAction::Inspect(OrganizerInspector::Nations))
        .then(|| open.lists_boards() && has_entry(client, session))
}

/// A nation at the head of a line. A mod's own nation goes by its key.
fn name(row: &NationRow) -> String {
    match row.key.as_str() {
        "settler" => "The Settler nation".into(),
        "black" => "The Black nation".into(),
        "chicano" => "The Chicano nation".into(),
        "indigenous" => "The Indigenous nations".into(),
        "arab" => "The Arab community".into(),
        "migrants" => "Migrants from the Third World".into(),
        "unnamed" => "People of no nation named here".into(),
        key => key.replace('-', " "),
    }
}

/// How much of the relief the program takes next, in words.
fn next_cut(cut_bps: u64) -> String {
    match cut_bps {
        0 => "It takes nothing next period.".into(),
        10_000.. => "Next period it takes all of that relief.".into(),
        cut => format!(
            "Next period it takes ${} of every $100 of that relief.",
            cut.div_ceil(100)
        ),
    }
}

/// The period's news: the program becomes law, or ends. None in any other period.
pub(super) fn news(page: &NationsPage) -> Option<String> {
    let program = page.program;
    if program.since == 0 && program.next_cut_bps > 0 {
        return Some(
            "THE HOMESTEAD PREFERENCE IS LAW. The order draws less from abroad, so from next period it takes relief from oppressed nations and migrants and pays it to Settler households.".into(),
        );
    }
    (program.since > 0 && program.next_cut_bps == 0).then(|| {
        "THE HOMESTEAD PREFERENCE ENDS. The order draws enough from abroad again, and from next period everyone gets the relief they are owed.".into()
    })
}

fn append_program(text: &mut String, page: &NationsPage) {
    let program = page.program;
    text.push_str("THE HOMESTEAD PREFERENCE\n");
    if program.since == 0 && program.next_cut_bps == 0 {
        text.push_str(
            "The fascists' offer to Settler households. It is no law while the order draws what it did from abroad.\n",
        );
        return;
    }
    if program.since > 0 {
        let _ = writeln!(
            text,
            "This period it took {} of relief from oppressed nations and migrants and paid Settler households {}. It has done so since period {}.",
            human_numbers::money(program.taken_micros.into()),
            human_numbers::money(program.paid_micros.into()),
            program.since
        );
    }
    let _ = writeln!(text, "{}", next_cut(program.next_cut_bps));
}

fn append_nation(text: &mut String, row: &NationRow) {
    let _ = write!(
        text,
        "{} · {} people",
        name(row),
        human_numbers::grouped(row.persons.into())
    );
    if row.also_counted > 0 {
        let _ = write!(
            text,
            ", {} of them counted in another nation too",
            human_numbers::grouped(row.also_counted.into())
        );
    }
    if row.taken_micros > 0 {
        let _ = write!(
            text,
            " · lost {} of relief",
            human_numbers::money(row.taken_micros.into())
        );
    }
    if row.paid_micros > 0 {
        let _ = write!(
            text,
            " · got {}",
            human_numbers::money(row.paid_micros.into())
        );
    }
    text.push('\n');
}

/// The people counted in a line of work, by how many.
fn people(count: u64) -> String {
    human_numbers::grouped(count.into())
}

/// Who works and who looks for work, by nation, and who of them has looked for a year.
fn append_work(text: &mut String, page: &NationsPage) {
    text.push_str("\nWHO WORKS AND WHO IS SHUT OUT\n");
    for row in &page.nations {
        let work = row.work;
        let _ = write!(
            text,
            "{} · {} at work · {} looking for work",
            name(row),
            people(work.at_work),
            people(work.looking)
        );
        if work.shut_out > 0 {
            let _ = write!(text, " · {} of them for a year", people(work.shut_out));
        }
        text.push('\n');
    }
    let sum = |of: fn(&NationRow) -> u64| page.nations.iter().map(of).sum::<u64>();
    let (shut_out, record) = (
        sum(|row| row.work.shut_out),
        sum(|row| row.work.shut_out_with_record),
    );
    if shut_out > 0 {
        let _ = writeln!(
            text,
            "{} have looked for a year. {} of them have a prison record.",
            people(shut_out),
            people(record)
        );
    }
}

/// How many of a hundred others an employer treats as it does a hundred of these.
fn of_a_hundred(bps: u64) -> u64 {
    (bps + 50) / 100
}

/// Whom employers turn away and let go more often than others, with where the shipped figures come from.
fn append_employers(text: &mut String, page: &NationsPage) {
    let mut lines = Vec::new();
    for row in &page.nations {
        let work = row.work;
        if work.called_bps < ORDINARY {
            lines.push(format!(
                "{} · 100 who apply are called back as often as {} others",
                name(row),
                of_a_hundred(work.called_bps)
            ));
        }
        if work.let_go_bps > ORDINARY {
            lines.push(format!(
                "{} · 100 at work are let go as often as {} others",
                name(row),
                of_a_hundred(work.let_go_bps)
            ));
        }
    }
    let record = page
        .nations
        .iter()
        .map(|row| row.work.called_with_record_bps);
    if let Some(least) = record.min().filter(|least| *least < ORDINARY) {
        lines.push(format!(
            "People with a prison record · 100 who apply are called back as often as {} without one",
            of_a_hundred(least)
        ));
    }
    if lines.is_empty() {
        return;
    }
    text.push_str("\nWHOM EMPLOYERS TURN AWAY\n");
    for line in lines {
        text.push_str(&line);
        text.push('\n');
    }
    if page
        .nations
        .iter()
        .any(|row| (row.key.as_str(), row.work.called_bps) == SHIPPED)
    {
        text.push_str(SOURCES);
    }
}

fn append_hours(text: &mut String, page: &NationsPage) {
    text.push_str("\nHOURS AGAINST THE BOSSES, THE LANDLORDS AND THE POLICE\n");
    let mut any = false;
    for row in page.nations.iter().filter(|row| row.hours_against > 0) {
        any = true;
        let hours = human_numbers::grouped(row.hours_against.into());
        let _ = if row.liberation_hours > 0 {
            writeln!(
                text,
                "{} · {hours} hours, for national liberation",
                name(row)
            )
        } else {
            writeln!(text, "{} · {hours} hours", name(row))
        };
    }
    if !any {
        text.push_str("Nobody struck or organized this period.\n");
    }
}

fn body(page: &NationsPage) -> String {
    let mut text = String::new();
    append_program(&mut text, page);
    text.push_str("\nWHO LIVES HERE\n");
    for row in &page.nations {
        append_nation(&mut text, row);
    }
    append_work(&mut text, page);
    append_employers(&mut text, page);
    append_hours(&mut text, page);
    text
}

/// The body of the reading.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    if strike_fund::live_view(client, session).is_none() {
        return "The nations are read at the live period. Return Live to read them.".into();
    }
    page_at(client, session.viewed_tick).map_or_else(
        || "This campaign's world counts nobody's nation.".into(),
        body,
    )
}

#[cfg(test)]
#[path = "nations_tests.rs"]
mod tests;
