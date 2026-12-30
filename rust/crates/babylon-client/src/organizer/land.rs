//! The land (ADR440): how much soil each place's farming has left, what the country's food costs its own ground,
//! and whose ground abroad it eats from.
//!
//! `land_cards` lays its places, and the order that sends the organization's members to tend common land and brings
//! them back (ADR441).
//!
//! The reading and the yearly news read one page of the organizer's snapshot, `LandPage`. The soil survey, farm
//! output and customs are published, so the reading is the same in every view.
use super::ui::OrganizerAction;
use super::{strike_fund, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_map3d::money_map;
use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_persistence::runtime_session::{LandPage, LandPlace};
use babylon_practice_contract::{
    OrganizerChoice, OrganizerMemberHours, OrganizerRefusal, OrganizerView,
};

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "The land";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str =
    "How much soil does farming leave us, and whose soil does this country eat from?";

/// The periods of a year: the soil's news comes once in each.
const YEAR: u64 = 13;
/// The state the player organizes in.
pub(super) const MICHIGAN: u64 = 26;
pub(super) const ONE: u64 = 1_000_000_000;

/// The page the client holds, where it is `period`'s.
pub(crate) fn page_at(client: &OrganizerClient, period: u64) -> Option<&LandPage> {
    client.land.as_ref().filter(|page| page.period == period)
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
    match action {
        OrganizerAction::Inspect(OrganizerInspector::Land) => {
            Some(open.lists_boards() && has_entry(client, session))
        }
        OrganizerAction::Choose(choice) if drafts(choice) => {
            Some(open == OrganizerInspector::Land && has_entry(client, session))
        }
        _ => None,
    }
}

/// Whether `choice` is one that only this reading drafts: the members' order to common land.
pub(super) const fn drafts(choice: OrganizerChoice) -> bool {
    matches!(
        choice,
        OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::CommonLand
        }
    )
}

/// Whether the contract would admit an order that sends the members to common land, to a care program or to a strike, or brings them back
/// from one.
/// `None` for any other choice, and for one that a campaign's order decides.
pub(super) fn admits(
    view: &OrganizerView,
    choice: OrganizerChoice,
) -> Option<Result<(), OrganizerRefusal>> {
    let OrganizerChoice::SendMembers { to } = choice else {
        return None;
    };
    match (to, view.common_land) {
        (OrganizerMemberHours::CommonLand, None) => Some(Err(OrganizerRefusal::InvalidCommand)),
        (OrganizerMemberHours::CommonLand, Some(land)) => Some(if land.members {
            Ok(())
        } else {
            Err(OrganizerRefusal::NoMemberToName)
        }),
        (OrganizerMemberHours::Workplaces, Some(land)) if land.ordered => Some(Ok(())),
        (OrganizerMemberHours::Care, _) => Some(match view.care {
            None => Err(OrganizerRefusal::InvalidCommand),
            Some(care) if care.members => Ok(()),
            Some(_) => Err(OrganizerRefusal::NoMemberToName),
        }),
        (OrganizerMemberHours::Workplaces, _) if view.care.is_some_and(|care| care.ordered) => {
            Some(Ok(()))
        }
        _ => super::strike_sites::admits_help(view, to),
    }
}

/// What an order for the members' hours does, on its review.
pub(super) const fn order_words(to: OrganizerMemberHours) -> &'static str {
    match to {
        OrganizerMemberHours::CommonLand => {
            "Their hours save soil and grow food for neighbors who go without · they invite nobody at work meanwhile"
        }
        OrganizerMemberHours::Care => {
            "Their hours look after people who go without care, one period later · whoever gets all they were short of has proof of us · they invite nobody at work meanwhile"
        }
        OrganizerMemberHours::Doors => {
            "Their hours carry our programme door to door · they invite nobody at work meanwhile"
        }
        OrganizerMemberHours::Strike(_) => {
            "Members who work elsewhere give their hours to the strike there: they talk with the strikers and invite whoever hasn't joined · they invite nobody at their own workplaces meanwhile"
        }
        OrganizerMemberHours::Workplaces => "Their hours go to their fellow workers again",
    }
}

/// A land's place in words.
pub(crate) fn place_name(code: u64) -> &'static str {
    const STATES: [&str; 57] = [
        "",
        "Alabama",
        "Alaska",
        "",
        "Arizona",
        "Arkansas",
        "California",
        "",
        "Colorado",
        "Connecticut",
        "Delaware",
        "the District of Columbia",
        "Florida",
        "Georgia",
        "",
        "Hawaii",
        "Idaho",
        "Illinois",
        "Indiana",
        "Iowa",
        "Kansas",
        "Kentucky",
        "Louisiana",
        "Maine",
        "Maryland",
        "Massachusetts",
        "Michigan",
        "Minnesota",
        "Mississippi",
        "Missouri",
        "Montana",
        "Nebraska",
        "Nevada",
        "New Hampshire",
        "New Jersey",
        "New Mexico",
        "New York",
        "North Carolina",
        "North Dakota",
        "Ohio",
        "Oklahoma",
        "Oregon",
        "Pennsylvania",
        "",
        "Rhode Island",
        "South Carolina",
        "South Dakota",
        "Tennessee",
        "Texas",
        "Utah",
        "Vermont",
        "Virginia",
        "",
        "Washington",
        "West Virginia",
        "Wisconsin",
        "Wyoming",
    ];
    if code == 72 {
        return "Puerto Rico and the Virgin Islands";
    }
    let region = |region: &ForeignCounterpart| code == 100 + *region as u64;
    if let Some(region) = ForeignCounterpart::ALL.iter().find(|row| region(row)) {
        return money_map::region_name(*region);
    }
    usize::try_from(code)
        .ok()
        .and_then(|code| STATES.get(code))
        .filter(|name| !name.is_empty())
        .unwrap_or(&"An unnamed place")
}

/// A part of a whole in percent, to a tenth, the nearest.
pub(super) fn percent(part: u64, whole: u64) -> String {
    let tenths = (u128::from(part) * 1_000 + u128::from(whole) / 2)
        .checked_div(u128::from(whole))
        .unwrap_or(0);
    format!("{}.{}%", tenths / 10, tenths % 10)
}

/// Tons in words: whole millions from ten of them up, a tenth of a million from one, else grouped.
pub(super) fn tons(tons: u128) -> String {
    if tons >= 10_000_000 {
        format!(
            "{} million tons",
            human_numbers::grouped((tons + 500_000) / 1_000_000)
        )
    } else if tons >= 1_000_000 {
        let tenths = (tons + 50_000) / 100_000;
        match (tenths / 10, tenths % 10) {
            (whole, 0) => format!("{whole} million tons"),
            (whole, tenth) => format!("{whole}.{tenth} million tons"),
        }
    } else {
        format!("{} tons", human_numbers::grouped(tons))
    }
}

/// The land of one side of the border together.
pub(super) struct Side {
    pub(super) lost: u128,
    for_others: u128,
    /// What forms in a period.
    pub(super) returns: u128,
    /// The hours a batch takes against the opening's, weighted by the food made.
    pub(super) hours_factor: u64,
}

fn side<'a>(places: impl Iterator<Item = &'a LandPlace> + Clone) -> Side {
    let places = || places.clone();
    let sum = |read: fn(&LandPlace) -> u64| places().map(|row| u128::from(read(row))).sum::<u128>();
    let made = sum(|row| row.made);
    let weighted: u128 = places()
        .map(|row| u128::from(row.made) * u128::from(row.hours_factor_ppb))
        .sum();
    Side {
        lost: sum(|row| row.tons_lost),
        for_others: sum(|row| row.tons_lost_for_others),
        returns: sum(|row| row.formed_tons) / u128::from(YEAR),
        hours_factor: weighted
            .checked_div(made)
            .and_then(|factor| u64::try_from(factor).ok())
            .unwrap_or(ONE),
    }
}

/// What worn soil does to the work of a harvest.
pub(super) fn more_work(hours_factor: u64) -> String {
    let more = hours_factor.saturating_sub(ONE);
    if more < ONE / 2_000 {
        "The same food takes the work it took on the day we began.".to_owned()
    } else {
        format!(
            "The same food takes {} more work than on the day we began.",
            percent(more, ONE)
        )
    }
}

/// The country's own land together.
pub(super) fn home(page: &LandPage) -> Side {
    side(page.places.iter().filter(|place| !place.abroad()))
}

/// The country's lines, in the news.
fn home_lines(page: &LandPage) -> String {
    let home = home(page);
    let abroad = side(page.places.iter().filter(|place| place.abroad()));
    format!(
        "This country's fields lost {} of soil in the period, and {} can form in that time. {}\nThe food it \
         bought abroad cost other people {} of theirs.",
        tons(home.lost),
        tons(home.returns),
        more_work(home.hours_factor),
        tons(abroad.for_others),
    )
}

/// Once a year, what a year of farming has done to the land.
pub(super) fn news(page: &LandPage) -> Option<String> {
    if page.period == 0 || !page.period.is_multiple_of(YEAR) {
        return None;
    }
    let worst = page
        .places
        .iter()
        .filter(|place| !place.abroad())
        .min_by_key(|place| place.soil_ppb)?;
    Some(format!(
        "THE LAND, AT THE YEAR'S END. {}\nThe most worn is {}, with {} of its soil left.",
        home_lines(page),
        place_name(worst.code),
        percent(worst.soil_ppb, ONE)
    ))
}

/// The body of the reading: why the board lays no cards, and nothing where it does.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    if strike_fund::live_view(client, session).is_none() {
        return "The land is read at the live period. Return Live to read it.".into();
    }
    if page_at(client, session.viewed_tick).is_none() {
        return "This campaign's farms stand on no land that wears.".into();
    }
    String::new()
}

/// What feeding this country cost the soil of the places abroad.
pub(super) fn cost_abroad(page: &LandPage) -> String {
    let abroad = side(page.places.iter().filter(|place| place.abroad()));
    format!(
        "The food it bought abroad cost other people {} of their soil.",
        if abroad.for_others == 0 {
            "none".into()
        } else {
            tons(abroad.for_others)
        }
    )
}
