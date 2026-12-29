//! The contradictions the game measures (ADR361, ADR420 R3, ADR422): which side of each leads, and how far
//! apart the two are.
//!
//! The reading is the full view's alone, because City PD's file and hours, and what a movement abroad fields, are
//! not public. It reads two pages of the organizer's snapshot: the organization's own contradictions
//! (`ContradictionsPage`), and each region's rulers against its movement (`AbroadPage`). The pages carry both
//! sides of each, and the kernel's one measure (`Reading`) gives the lead and the gap. Beside them stands how far each
//! fight reaches and where it is decided (ADR426).
use super::ui::OrganizerAction;
use super::{abroad, strike_fund, strike_sites, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;
use babylon_kernel::level::Level;
use babylon_kernel::opposition::{Pole, Reading, Share, Sides};
use babylon_persistence::runtime_session::{
    AbroadPage, AgentSheet, Barred, ContradictionsPage, LocalAgainstPolice, OrganizationMemberId,
    OrganizerView, RegionHolder, SheetAct, SheetActor, SheetOption, Standing, StrikeLevels,
    StruckWorkplace,
};
use babylon_practice_contract::{ForceKind, DETENTION_WATCH_PERIODS};
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Contradictions";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str =
    "In each struggle the game measures, which side leads, and how far apart are the two?";

const MEASURE: &str = "The lead is how far one side is ahead, out of every 100 of both together. The gap adds up how far apart the two sides are in every part, so parts that pull opposite ways do not cancel out. City PD decides by its own. In the others the gap decides nothing: it is only measured.";

/// The page the client holds, where it is `period`'s.
fn page_at(client: &OrganizerClient, period: u64) -> Option<&ContradictionsPage> {
    client
        .contradictions
        .as_ref()
        .filter(|page| page.period == period)
}

/// The page of a snapshot that the client holds: a read of the full view holds it, and a read of the
/// organization's own knowledge holds none, because its figures are not public.
pub(super) fn held(
    page: Option<ContradictionsPage>,
    view: Perspective,
) -> Option<ContradictionsPage> {
    page.filter(|_| view == Perspective::FullObserver)
}

/// Whether the board offers the reading: a page of the live period.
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
    (action == OrganizerAction::Inspect(OrganizerInspector::Contradictions))
        .then(|| open.lists_boards() && has_entry(client, session))
}

/// A share in whole parts of a hundred.
fn in_a_hundred(share: Share) -> String {
    let (part, whole) = (share.part(), share.whole());
    let parts = part
        .checked_mul(100)
        .map_or_else(|| part / (whole / 100), |hundreds| hundreds / whole);
    if parts == 0 && part > 0 {
        "under 1 in 100".into()
    } else {
        format!("{parts} in 100")
    }
}

/// The names of a contradiction's two sides.
#[derive(Clone, Copy)]
struct Poles {
    a: &'static str,
    b: &'static str,
}

impl Poles {
    /// Who leads, and by how much where the reading says it.
    fn lead(self, leading: Option<Pole>, by: Option<Share>) -> String {
        let name = match leading {
            Some(Pole::A) => self.a,
            Some(Pole::B) => self.b,
            None => return "the two sides are equal".into(),
        };
        by.map_or_else(
            || format!("{name} lead"),
            |share| format!("{name} lead, by {}", in_a_hundred(share)),
        )
    }

    /// The measure over every part, on one line.
    fn measured(self, members: impl IntoIterator<Item = Sides>) -> String {
        match Reading::of(members) {
            Ok(Some(reading)) => format!(
                "{} · the gap is {}",
                self.lead(reading.leading(), Some(reading.balance())),
                in_a_hundred(reading.gap())
            ),
            Ok(None) => "nothing on either side yet".into(),
            Err(error) => format!("not measured: {error}"),
        }
    }
}

const WATCH: Poles = Poles {
    a: "the new ties",
    b: "the public acts",
};
const OWNER: Poles = Poles {
    a: "the owner's reasons to refuse",
    b: "the strikers' stoppages",
};
const POLICE: Poles = Poles {
    a: "the police hours",
    b: "our members' hours",
};
const REGION: Poles = Poles {
    a: "the rulers",
    b: "the movement's people",
};

fn city_pd(text: &mut String, page: &ContradictionsPage) {
    let _ = write!(
        text,
        "\n\nCITY PD: WATCH A MEMBER OR DETAIN THEM\nCity PD watches a member while that still leads it to new people. It detains the first whose public acts outrun those new ties. Counted over the last {DETENTION_WATCH_PERIODS} periods."
    );
    if page.documented.is_empty() {
        text.push_str("\nIts file documents nobody it may detain.");
        return;
    }
    let _ = write!(
        text,
        "\nOver everyone it weighs, {}",
        WATCH.measured(
            page.documented
                .iter()
                .map(babylon_practice_contract::RankedParticipant::watch_against_detain)
        )
    );
    for (index, row) in page.documented.iter().enumerate() {
        let sides = row.watch_against_detain();
        let _ = write!(
            text,
            "\n{} · {} · new ties {} · public acts {} · {}",
            index + 1,
            OrganizationMemberId::from_bytes(row.participant_id).party_name(),
            human_numbers::grouped(sides.a),
            human_numbers::grouped(sides.b),
            WATCH.lead(sides.leading(), None)
        );
    }
}

fn workplace_line(view: &OrganizerView, row: &StruckWorkplace) -> String {
    format!(
        "{} · a year of what is asked {} · stoppages this year cost the owner {} · {}",
        strike_sites::place(view, row.workplace),
        human_numbers::currency_to_dollar(i128::from(row.year_of_ask_micros)),
        human_numbers::currency_to_dollar(i128::from(row.stoppages_micros)),
        OWNER.lead(row.sides().leading(), None)
    )
}

/// Where a fight stands, or is decided.
const fn level_words(level: Level) -> &'static str {
    match level {
        Level::Household => "one household",
        Level::Crew => "one crew",
        Level::County => "the county",
        Level::State => "the state",
        Level::Country => "the country",
        Level::World => "the world",
    }
}

/// Where a fight stands and is decided. `country` names the country it is in: ours, or a region's own.
fn standing_line(standing: Standing, country: &str) -> String {
    let words = |level| match level {
        Level::Country => country,
        level => level_words(level),
    };
    format!(
        "stands at {}, decided at {}",
        words(standing.stands),
        words(standing.decided)
    )
}

/// The ask the reading shows: two steps, a raise of 5 in 100.
const SHOWN_STEPS: u16 = 2;

fn strike_line(view: &OrganizerView, row: &StrikeLevels) -> Option<String> {
    let ask = row.asks.iter().find(|ask| ask.asked_steps == SHOWN_STEPS)?;
    let turns = ask
        .turns_out
        .map(|turns| turns.map_or_else(|| "no win".to_owned(), |turns| turns.to_string()));
    Some(format!(
        "{} · {} · {} · turns out to win, counting buyers in the county {}, the state {}, the country {}, the world {}",
        strike_sites::place(view, row.workplace),
        row.stands.map_or_else(
            || "nobody out in a year".to_owned(),
            |stands| format!("stands at {}", level_words(stands))
        ),
        ask.decided.map_or_else(
            || {
                let wins = ask.turns_out[3].is_some();
                if wins {
                    "nobody bought there last turn, so no place decides it yet"
                } else {
                    "a year out would not win it"
                }
                .to_owned()
            },
            |decided| format!("decided at {}", level_words(decided))
        ),
        turns[0],
        turns[1],
        turns[2],
        turns[3]
    ))
}

fn strikes(text: &mut String, page: &ContradictionsPage, view: &OrganizerView) {
    if page.strikes.is_empty() {
        return;
    }
    text.push_str("\n\nWHERE A STRIKE IS DECIDED\nA walkout hurts an owner through the people who buy. It is decided at the smallest place whose own buyers win it as fast as everybody's do. It stands at the smallest place that holds everyone who walked out. For a raise of 5 in 100, with everybody out:");
    for line in page.strikes.iter().filter_map(|row| strike_line(view, row)) {
        let _ = write!(text, "\n- {line}");
    }
}

fn owners(text: &mut String, page: &ContradictionsPage, view: &OrganizerView) {
    text.push_str("\n\nAN OWNER AGAINST ITS STRIKERS\nAn owner gives way at a workplace once stoppages there have cost it more in a year than a year of what is asked.");
    if page.owners.is_empty() {
        text.push_str("\nNo call stands anywhere.");
        return;
    }
    for workplaces in &page.owners {
        let _ = write!(
            text,
            "\n{} · {}",
            if workplaces.len() == 1 {
                "One workplace".to_owned()
            } else {
                format!("One owner, {} workplaces", workplaces.len())
            },
            OWNER.measured(workplaces.iter().map(StruckWorkplace::sides))
        );
        for row in workplaces {
            let _ = write!(text, "\n{}", workplace_line(view, row));
        }
    }
}

fn police(text: &mut String, page: &ContradictionsPage, view: &OrganizerView) {
    text.push_str("\n\nTHE POLICE AGAINST THE ORGANIZATION\nWhat the movement provides counts for less where the police spend more hours against it than its members give.");
    let Some(row) = page.police else {
        text.push_str("\nNo movement is read yet.");
        return;
    };
    let _ = write!(
        text,
        "\nPaid police hours spent against us {} · hours our members gave {}\n{}",
        human_numbers::grouped(u128::from(row.police_hours)),
        human_numbers::grouped(u128::from(row.member_hours)),
        POLICE.measured([row.sides()])
    );
    if let Some(standing) = row.level() {
        let _ = write!(text, "\nIt {}", standing_line(standing, "the country"));
    }
    if page.locals.is_empty() {
        return;
    }
    text.push_str("\nBy local, with what falls on the organization as a whole last:");
    let mut rest = row.sides();
    for local in &page.locals {
        let sides = local.sides();
        rest = Sides {
            a: rest.a.saturating_sub(sides.a),
            b: rest.b.saturating_sub(sides.b),
        };
        let _ = write!(
            text,
            "\n- {} · police hours {} · our hours {} · {}",
            strike_sites::place(view, local.workplace),
            human_numbers::grouped(sides.a),
            human_numbers::grouped(sides.b),
            POLICE.lead(sides.leading(), None)
        );
    }
    let _ = write!(
        text,
        "\n- No local\u{2019}s own · police hours {} · our hours {}\nOver those parts, {}",
        human_numbers::grouped(rest.a),
        human_numbers::grouped(rest.b),
        POLICE.measured(
            page.locals
                .iter()
                .map(LocalAgainstPolice::sides)
                .chain([rest])
        )
    );
}

fn regions(text: &mut String, page: Option<&AbroadPage>) {
    text.push_str("\n\nRULERS ABROAD AGAINST THEIR PEOPLE\nThe rulers hold with their police and with what wages bring back. The movement fights with its hours and with what is taken. A region whose rulers live on a cut breaks away once its movement leads.");
    let held: Vec<_> = page
        .into_iter()
        .flat_map(|page| &page.regions)
        .filter(|row| row.standing.holder == RegionHolder::RulersOnACut)
        .collect();
    if held.is_empty() {
        text.push_str("\nNo region abroad is held by rulers on a cut.");
        return;
    }
    let _ = write!(
        text,
        "\nAll of them together: {}",
        REGION.measured(held.iter().map(|row| row.standing.sides()))
    );
    for row in held {
        let _ = write!(
            text,
            "\n{} · {}",
            abroad::name(row),
            REGION.measured([row.standing.sides()])
        );
        if let Some(standing) = row.standing.level() {
            let _ = write!(text, " · {}", standing_line(standing, "its own country"));
        }
    }
}

/// Who a sheet is of, and how its rule chooses.
fn actor_words(view: &OrganizerView, actor: &SheetActor) -> (String, &'static str) {
    match actor {
        SheetActor::Force(ForceKind::CityPd) => (
            "City PD".into(),
            "It detains the first member whose public acts outrun the new ties, where it can pay for it.",
        ),
        SheetActor::Force(ForceKind::StatePolice) => (
            "The State Police".into(),
            "They detain the member with the most ties once records stop naming them.",
        ),
        SheetActor::Force(ForceKind::Federal) => (
            "The federal force".into(),
            "It detains the member with the most ties once records stop naming anyone of ours.",
        ),
        SheetActor::Owner(places) => (
            match places.as_slice() {
                [only] => format!("The owner of {}", strike_sites::place(view, *only)),
                [first, rest @ ..] => format!(
                    "The owner of {} and {} more",
                    strike_sites::place(view, *first),
                    rest.len()
                ),
                [] => "An owner".into(),
            },
            "It buys machines from its best rate of profit down until its money is gone, and gives way to a call once refusing costs more.",
        ),
    }
}

const fn barred_words(barred: Barred) -> &'static str {
    match barred {
        Barred::StillLeadsToPeople => "watching them still leads to new people",
        Barred::FileStillGrows => "watching still brings records",
        Barred::RanksBehind => "another ranks before them",
        Barred::CostsLessThanTheAsk => "refusing still costs less than the ask",
        Barred::EarnsTooLittle => "it earns too little",
        Barred::MoneyGone => "the owner's money ran out first",
    }
}

fn option_line(view: &OrganizerView, option: &SheetOption) -> String {
    let mut line = match option.act {
        SheetAct::Wait => "Wait".to_owned(),
        SheetAct::Detain { member } => format!(
            "Detain {}",
            OrganizationMemberId::from_bytes(member).party_name()
        ),
        SheetAct::GiveWay(terms) => format!("Give way at {}", strike_sites::place(view, terms)),
        SheetAct::OrderMachines(terms) => {
            format!("Order machines for {}", strike_sites::place(view, terms))
        }
    };
    if let Some(price) = option.price {
        if price.hours > 0 {
            let _ = write!(
                line,
                " · {} hours",
                human_numbers::grouped(price.hours.into())
            );
        }
        let _ = write!(
            line,
            " · {}",
            human_numbers::currency_to_dollar(price.money_micros)
        );
    }
    if let Some(barred) = option.barred {
        let _ = write!(line, " · no: {}", barred_words(barred));
    }
    if option.chosen {
        line.push_str(" · CHOSEN");
    }
    line
}

fn sheets(text: &mut String, view: &OrganizerView, sheets: &[AgentSheet]) {
    text.push_str("\n\nWHAT EACH OF THEM COULD DO, AND WHAT IT CHOSE\nThe police and the owners of the county's workplaces that had something to answer.");
    if sheets.is_empty() {
        text.push_str("\nNobody had anything to answer.");
    }
    for sheet in sheets {
        let (who, how) = actor_words(view, &sheet.actor);
        let _ = write!(text, "\n\n{who}\n{how}");
        for option in &sheet.options {
            let _ = write!(text, "\n- {}", option_line(view, option));
        }
    }
}

/// The body of the reading.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    view_shown: Perspective,
    god_mode: GodMode,
) -> String {
    if god_mode == GodMode::Off || view_shown != Perspective::FullObserver {
        return "What City PD has on file and what a movement abroad fields are not public. God mode's full view shows this reading.".into();
    }
    let Some(view) = strike_fund::live_view(client, session) else {
        return "The contradictions are read at the live period. Return Live to read them.".into();
    };
    let Some(page) = page_at(client, session.viewed_tick) else {
        return "No contradiction was measured for this period.".into();
    };
    let mut text = format!(
        "{QUESTION}\n\nMeasured as period {} closed · FULL VIEW · god mode\n{MEASURE}",
        page.period
    );
    city_pd(&mut text, page);
    owners(&mut text, page, view);
    strikes(&mut text, page, view);
    police(&mut text, page, view);
    regions(&mut text, abroad::page_at(client, session.viewed_tick));
    sheets(&mut text, view, &page.sheets);
    text
}
