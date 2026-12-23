//! The profit panel of the Classes workspace: the rate of profit of the world, the country, abroad and
//! Wayne County, what moves it, and the jobs machines took (ADR396).
//!
//! The figures are the rule's own (`economics/rate-of-profit`), worked out in hours of work each period and
//! kept on the graph's capital bodies. The panel works out none. They are sums over whole economies that name
//! no workplace, so both views show them.

use babylon_interface::kit::well;
use babylon_interface::theme::{text, ColorToken, InterfaceFonts, Theme, TypeStyle, SPACE_12};
use babylon_persistence::observer_reader::{CapitalBody, CapitalRates, CapitalReading};
use bevy::prelude::*;

use crate::human_numbers;

/// The widest the panel stands, in window pixels: its lines wrap inside it.
///
/// Designed, for display only.
const PANEL_WIDTH: f32 = 380.0;

/// The panel's first line, and the closing report's heading of the same figures.
pub(crate) const TITLE: &str = "The rate of profit, in hours of work";

/// What a rate below zero says of a place.
pub(crate) const BELOW_ZERO: &str =
    "Below zero, a place's wages bring back more hours of work than its \
     workers give. Its businesses' profits are made of hours worked elsewhere.";

/// What the panel says until a business has mechanized.
pub(crate) const NO_MACHINES_YET: &str =
    "Machines · no business has replaced workers with machines yet.";

/// The profit panel, a part of the overlay.
#[derive(Component)]
pub(crate) struct ProfitPanel;

/// A rate as a percentage to one decimal, rounded: "5.1%", "-0.4%".
pub(crate) fn percent(ppm: i64) -> String {
    let tenths = (ppm.unsigned_abs() + 500) / 1_000;
    let sign = if ppm < 0 && tenths > 0 { "-" } else { "" };
    format!(
        "{sign}{}.{}%",
        human_numbers::grouped((tenths / 10).into()),
        tenths % 10
    )
}

/// A ratio of hours to one decimal, rounded: "2.9".
fn ratio(ppm: i64) -> String {
    let tenths = (ppm.unsigned_abs() + 50_000) / 100_000;
    let sign = if ppm < 0 && tenths > 0 { "-" } else { "" };
    format!(
        "{sign}{}.{}",
        human_numbers::grouped((tenths / 10).into()),
        tenths % 10
    )
}

/// `figure` now, the period before and at the start: "5.1% (last period 5.4%, at the start 3.2%)".
fn moved(body: &CapitalBody, figure: fn(&CapitalRates) -> i64, shown: fn(i64) -> String) -> String {
    let now = shown(figure(&body.now));
    match &body.before {
        Some((before, _)) => format!(
            "{now} (last period {}, at the start {})",
            shown(figure(before)),
            shown(figure(&body.first))
        ),
        None => now,
    }
}

/// One place's rate of profit; a place with no capital and no wages has none.
fn rate_line(place: &str, body: &CapitalBody) -> String {
    if !body.has_rate() {
        return format!("{place} · none: no business made goods this period");
    }
    format!(
        "{place} · {}",
        moved(body, |rates| rates.profit_ppm, percent)
    )
}

/// The jobs machines took since the start, by place; one line while no business has mechanized.
fn jobs_line(capital: &CapitalReading) -> String {
    let world = &capital.world;
    if world.workplaces_mechanized == 0 {
        return NO_MACHINES_YET.to_owned();
    }
    let jobs = |body: &CapitalBody| human_numbers::grouped(body.jobs_replaced.into());
    format!(
        "Machines · {} of {} workplaces have put in machines that do the work of {} jobs: {} in this \
         country ({} of them in Wayne County) and {} abroad",
        human_numbers::grouped(world.workplaces_mechanized.into()),
        human_numbers::grouped(world.workplaces.into()),
        jobs(world),
        jobs(&capital.country),
        jobs(&capital.home_county),
        jobs(&capital.abroad),
    )
}

/// The lines under the title: each place's rate, then what moves the world's, then the jobs.
pub(crate) fn lines(capital: &CapitalReading) -> Vec<String> {
    let mut lines = vec![
        rate_line("The world", &capital.world),
        rate_line("This country", &capital.country),
        rate_line("Wayne County", &capital.home_county),
        rate_line("Abroad", &capital.abroad),
    ];
    if capital.world.has_rate() {
        lines.push(format!(
            "Pressing it down · machines and stock hold hours of work, for each hour the world's wages bring \
             back: {}",
            moved(&capital.world, |rates| rates.composition_ppm, ratio)
        ));
        lines.push(format!(
            "Holding it up · workers give unpaid hours, for each hour the world's wages bring back: {}",
            moved(&capital.world, |rates| rates.exploitation_ppm, ratio)
        ));
    }
    lines.push(jobs_line(capital));
    if [capital.country, capital.home_county, capital.abroad]
        .iter()
        .any(|body| body.now.profit_ppm < 0)
    {
        lines.push(BELOW_ZERO.to_owned());
    }
    lines
}

/// The panel's words.
pub(crate) fn panel_text(capital: &CapitalReading) -> String {
    let mut all = vec![TITLE.to_owned()];
    all.extend(lines(capital));
    all.join("\n")
}

/// Spawns the panel in the upper right corner of the overlay `root`, across from the plate's title, and
/// returns it.
pub(crate) fn spawn(
    commands: &mut Commands,
    root: Entity,
    capital: &CapitalReading,
    theme: Theme,
    fonts: &InterfaceFonts,
) -> Entity {
    let panel = well::well(commands, &theme);
    commands
        .entity(panel)
        .insert((ProfitPanel, Pickable::IGNORE, ChildOf(root)))
        .entry::<Node>()
        .and_modify(|mut node| {
            node.position_type = PositionType::Absolute;
            node.right = px(SPACE_12);
            node.top = px(SPACE_12);
            node.max_width = px(PANEL_WIDTH);
        });
    commands.spawn((
        text::text(
            &theme,
            fonts,
            TypeStyle::Caption,
            ColorToken::Ink,
            &panel_text(capital),
        ),
        Pickable::IGNORE,
        ChildOf(panel),
    ));
    panel
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::{CapitalBody, CapitalRates, CapitalReading};

    fn body(profit_ppm: i64, jobs: u64) -> CapitalBody {
        CapitalBody {
            hours_worked: 1_000_000,
            hours_used: 400_000,
            hours_paid: 700_000,
            hours_advanced: 2_030_000,
            hours_attended: 1_200_000,
            hours_replaced: 90_000,
            people: 7_500,
            workplaces: 8_412,
            workplaces_mechanized: 1_204,
            jobs_replaced: jobs,
            now: CapitalRates {
                profit_ppm,
                composition_ppm: 2_900_000,
                exploitation_ppm: 430_000,
            },
            before: Some((
                CapitalRates {
                    profit_ppm: profit_ppm + 3_000,
                    composition_ppm: 2_840_000,
                    exploitation_ppm: 440_000,
                },
                jobs / 2,
            )),
            first: CapitalRates {
                profit_ppm: 32_400,
                composition_ppm: 2_500_000,
                exploitation_ppm: 200_000,
            },
        }
    }

    /// A period in which businesses have mechanized and the country's rate is below zero.
    pub(crate) fn capital() -> CapitalReading {
        CapitalReading {
            world: body(51_000, 2_300_000),
            country: body(-55_300, 300_000),
            abroad: body(82_000, 2_000_000),
            home_county: body(-41_000, 1_200),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fixture, lines, panel_text, percent, BELOW_ZERO, NO_MACHINES_YET, TITLE};
    use babylon_persistence::observer_reader::{CapitalBody, CapitalReading};

    #[test]
    fn the_panel_gives_each_places_rate_what_moves_it_and_the_jobs() {
        let words = panel_text(&fixture::capital());
        assert_eq!(
            words.lines().collect::<Vec<_>>(),
            [
                TITLE,
                "The world · 5.1% (last period 5.4%, at the start 3.2%)",
                "This country · -5.5% (last period -5.2%, at the start 3.2%)",
                "Wayne County · -4.1% (last period -3.8%, at the start 3.2%)",
                "Abroad · 8.2% (last period 8.5%, at the start 3.2%)",
                "Pressing it down · machines and stock hold hours of work, for each hour the world's wages \
                 bring back: 2.9 (last period 2.8, at the start 2.5)",
                "Holding it up · workers give unpaid hours, for each hour the world's wages bring back: 0.4 (last period \
                 0.4, at the start 0.2)",
                "Machines · 1,204 of 8,412 workplaces have put in machines that do the work of 2,300,000 \
                 jobs: 300,000 in this country (1,200 of them in Wayne County) and 2,000,000 abroad",
                BELOW_ZERO,
            ]
        );
    }

    #[test]
    fn the_first_period_compares_with_nothing() {
        let mut capital = fixture::capital();
        for body in [
            &mut capital.world,
            &mut capital.country,
            &mut capital.abroad,
            &mut capital.home_county,
        ] {
            body.before = None;
        }
        assert_eq!(lines(&capital)[0], "The world · 5.1%");
    }

    #[test]
    fn a_world_without_steps_and_a_place_without_business_say_so() {
        let mut capital = fixture::capital();
        capital.world.workplaces_mechanized = 0;
        assert!(lines(&capital).contains(&NO_MACHINES_YET.to_owned()));
        let empty = CapitalReading {
            country: CapitalBody::default(),
            ..capital
        };
        assert_eq!(
            lines(&empty)[1],
            "This country · none: no business made goods this period"
        );
    }

    #[test]
    fn a_rate_rounds_to_a_tenth_and_never_reads_minus_zero() {
        assert_eq!(percent(-400), "0.0%");
        assert_eq!(percent(-600), "-0.1%");
        assert_eq!(percent(1_234_567_000), "123,456.7%");
    }
}
