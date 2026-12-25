//! The land (ADR440, ADR511): how much soil each place's farming has left, how much well water, what the country's
//! food costs its own ground, and whose ground abroad it eats from.
//!
//! It is also where the player sends the organization's members to tend common land and brings them back (ADR441).
//!
//! The reading and the yearly news read one page of the organizer's snapshot, `LandPage`. The soil survey, farm
//! output and customs are published, so the reading is the same in every view.
use super::campaign;
use super::government::{self, Control};
use super::ui::{self, DetailControls, OrganizerAction};
use super::{strike_fund, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_map3d::money_map;
use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_persistence::runtime_session::{LandPage, LandPlace};
use babylon_practice_contract::{
    OrganizerChoice, OrganizerCommonLand, OrganizerMemberHours, OrganizerRefusal, OrganizerView,
};
use bevy::prelude::*;
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "The land";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str =
    "How much soil does farming leave us, and whose soil does this country eat from?";

/// The periods of a year: the soil's news comes once in each.
const YEAR: u64 = 13;
/// How many of the country's places the reading lists: the most worn.
const WORST: usize = 12;
/// The state the player organizes in, listed wherever it stands.
const MICHIGAN: u64 = 26;
const ONE: u64 = 1_000_000_000;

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

/// Whether the contract would admit an order that sends the members to common land, or brings them back from it.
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
        _ => None,
    }
}

/// What an order for the members' hours does, on its review.
pub(super) const fn order_words(to: OrganizerMemberHours) -> &'static str {
    match to {
        OrganizerMemberHours::CommonLand => {
            "Their hours save soil and grow food for neighbors who go without · they invite nobody at work meanwhile"
        }
        OrganizerMemberHours::Doors => {
            "Their hours carry our programme door to door · they invite nobody at work meanwhile"
        }
        OrganizerMemberHours::Workplaces => "Their hours go to their fellow workers again",
    }
}

/// The reading's controls: the order that would change where the members' hours go.
pub(super) fn controls(client: &OrganizerClient, session: &ObserverSession) -> Vec<Control> {
    let view = strike_fund::live_view(client, session).filter(|_| has_entry(client, session));
    let Some((view, land)) = view.and_then(|view| Some((view, view.common_land?))) else {
        return Vec::new();
    };
    let (to, words) = if land.ordered {
        (
            OrganizerMemberHours::Workplaces,
            "Bring the members back to their workplaces",
        )
    } else {
        (
            OrganizerMemberHours::CommonLand,
            "Send the members to tend common land",
        )
    };
    let choice = OrganizerChoice::SendMembers { to };
    vec![Control::act(
        format!("{words} · a standing order, no hours"),
        choice,
        campaign::refusal(client, view, choice),
    )]
}

/// The panel that holds the reading's controls.
#[derive(Component, Default)]
pub(super) struct LandRows {
    shown: Option<Vec<Control>>,
}

/// The panel of controls, empty until a view and a page are held.
pub(super) fn spawn_rows(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Land),
        LandRows::default(),
    ));
}

/// Rebuilds the controls when what they would say changes.
fn sync_rows(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    mut panels: Query<(Entity, &mut LandRows)>,
    mut commands: Commands,
) {
    let shown = controls(&client, &session);
    for (panel, mut rows) in &mut panels {
        if rows.shown.as_ref() == Some(&shown) {
            continue;
        }
        rows.shown = Some(shown.clone());
        government::spawn_controls(&mut commands, panel, shown.clone());
    }
}

/// Registers the controls' rebuild.
pub(super) fn install(app: &mut App) {
    app.add_systems(Update, sync_rows.in_set(ObserverSet::Paint));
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
fn percent(part: u64, whole: u64) -> String {
    let tenths = (u128::from(part) * 1_000 + u128::from(whole) / 2)
        .checked_div(u128::from(whole))
        .unwrap_or(0);
    format!("{}.{}%", tenths / 10, tenths % 10)
}

/// Tons in words: whole millions from ten of them up, else grouped.
fn tons(tons: u128) -> String {
    if tons >= 10_000_000 {
        format!(
            "{} million tons",
            human_numbers::grouped((tons + 500_000) / 1_000_000)
        )
    } else {
        format!("{} tons", human_numbers::grouped(tons))
    }
}

/// The land of one side of the border together.
struct Side {
    lost: u128,
    for_others: u128,
    /// What forms in a period.
    returns: u128,
    /// The hours a batch takes against the opening's, weighted by the food made.
    hours_factor: u64,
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
fn more_work(hours_factor: u64) -> String {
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

/// The country's lines, in the news and at the head of the reading.
fn home_lines(page: &LandPage) -> String {
    let home = side(page.places.iter().filter(|place| !place.abroad()));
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

fn row(place: &LandPlace) -> String {
    let mut line = format!(
        "{} · {} of its soil left · lost {}",
        place_name(place.code),
        percent(place.soil_ppb, ONE),
        tons(place.tons_lost.into())
    );
    let years = place.tons_lost.checked_div(place.formed_tons).unwrap_or(0);
    if years > 1 {
        let _ = write!(line, ", which takes {years} years to form");
    }
    if place.abroad() && place.tons_lost > 0 {
        let _ = write!(
            line,
            ", {} of it to feed this country",
            percent(place.tons_lost_for_others, place.tons_lost)
        );
    }
    if place.hours_factor_ppb >= ONE + ONE / 1_000 {
        let _ = write!(
            line,
            " · food takes {} more work",
            percent(place.hours_factor_ppb - ONE, ONE)
        );
    }
    line
}

/// The states whose wells have a published stock, the emptiest first, and what of their harvest needs that water.
fn wells(home: &[&LandPlace]) -> String {
    let mut known: Vec<_> = home
        .iter()
        .filter_map(|place| Some((place.wells_ppb?, *place)))
        .collect();
    if known.is_empty() {
        return String::new();
    }
    known.sort_by_key(|(left, place)| (*left, place.code));
    let mut text = "\nTHE WELLS\n".to_owned();
    for (left, place) in known {
        let _ = writeln!(
            text,
            "{} · {} of its well water left · {} of its harvest needs that water",
            place_name(place.code),
            percent(left, ONE),
            percent(place.wells_loss_bps, 10_000)
        );
    }
    text.push_str("Each is a whole state's average, so the driest counties run out first. Nobody publishes how much well water the other states have left.\n");
    text
}

/// What common land takes from our members and gives the place and its people.
fn common_land(land: OrganizerCommonLand, page: &LandPage) -> String {
    let mut text = "\nCOMMON LAND\n".to_owned();
    text.push_str(match (land.ordered, land.members) {
        (true, _) => "Our members tend common land. That order stands until we bring them back.",
        (false, true) => "Our members could tend common land. An hour of theirs saves the soil that an hour of farm work wears away, and grows food for neighbors who go without.",
        (false, false) => "Members could tend common land, saving the soil and growing food for neighbors who go without. We have nobody to send yet.",
    });
    if land.hours > 0 {
        let _ = write!(
            text,
            "\nThey gave it {} hours in the period. What they save and grow shows within two periods.",
            human_numbers::grouped(land.hours.into())
        );
    }
    let tended = page
        .places
        .iter()
        .find(|place| place.common_food > 0 || place.acres_kept > 0);
    if let Some(place) = tended {
        let _ = write!(
            text,
            "\nIn the period their work kept {} acres in {} from wearing and saved {} of soil, where its fields lost \
             {}. It grew {} units of food, which went first to neighbors who would have gone without.",
            human_numbers::grouped(place.acres_kept.into()),
            place_name(place.code),
            tons(place.tons_kept.into()),
            tons(place.tons_lost.into()),
            human_numbers::grouped(place.common_food.into())
        );
    }
    text.push('\n');
    text
}

/// The body of the reading.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    let Some(view) = strike_fund::live_view(client, session) else {
        return "The land is read at the live period. Return Live to read it.".into();
    };
    let Some(page) = page_at(client, session.viewed_tick) else {
        return "This campaign's farms stand on no land that wears.".into();
    };
    let mut text = format!(
        "{QUESTION}\n\nPERIOD {}\n{}\n",
        page.period,
        home_lines(page)
    );
    let mut home: Vec<_> = page.places.iter().filter(|row| !row.abroad()).collect();
    home.sort_by_key(|place| (place.soil_ppb, place.code));
    text.push_str("\nTHE MOST WORN HERE\n");
    for place in home.iter().take(WORST) {
        let _ = writeln!(text, "{}", row(place));
    }
    if let Some(place) = home.iter().skip(WORST).find(|row| row.code == MICHIGAN) {
        let _ = writeln!(text, "\nWHERE WE ARE\n{}", row(place));
    }
    text.push_str(&wells(&home));
    if let Some(land) = view.common_land {
        text.push_str(&common_land(land, page));
    }
    text.push_str("\nTHE LAND ABROAD\n");
    for place in page.places.iter().filter(|row| row.abroad()) {
        let _ = writeln!(text, "{}", row(place));
    }
    text.push_str("\nSoil forms so slowly that what the fields lose is gone for anyone alive. Farming that takes it faster wears it thin, and thin soil yields a little less for the same work, here and abroad. Land that is worked less hard wears less, and land that is worked harder wears faster.");
    text
}
