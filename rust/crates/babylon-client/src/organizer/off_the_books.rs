//! Living off the books (ADR490): what employers keep by paying under the legal minimum, and how people in the county
//! who go short make some of it up: by selling, by taking, or by going without.
//!
//! The page reads only the organizer view of the live period and orders nothing. It opens with the stolen pay, because
//! that is as large as what is stolen on the street and almost nobody polices it. It names nobody.
use super::ui::OrganizerAction;
use super::{government_words as words, prisons, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::PrisonRow;
use babylon_practice_contract::OrganizerStreet;
use std::fmt::Write as _;

/// The title of the page, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Living off the books";

/// The decision question the page answers (UI-10).
pub(super) const QUESTION: &str =
    "What do wages and relief leave people here short of, and what fills the gap?";

/// What the page leaves the reader with.
const CLOSE: &str = "People who live this way owe the order nothing, and they aren't ours yet either. Relief, jobs and mutual aid make the street smaller.";

/// Which figures were counted by somebody and which are the game's own arithmetic (ADR490, ADR491, ADR493).
const SOURCES: &str = "WHERE THESE NUMBERS COME FROM\nPublished: what the whole country spends on drugs (RAND, 2016) and loses to theft (FBI, 2019), what employers steal in Michigan (Economic Policy Institute, 2017), and how many people Wayne's jail holds and for how long (Michigan Public, 2022).\nOur own math: Wayne's part of the drug money, the theft and the stolen pay, and how many people are taken to jail in a period. That counts only people who stay: the jail booked at least 24,000 people in the year to June 2019 (Vera Institute). So is how many have a felony record: the country's shares for 2010, one for Black adults and one for everyone else (Shannon and others, 2017), by the kinds of household here.";

/// Whether the board offers the page: the live view holds the county's street economy.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    super::strike_fund::live_view(client, session).is_some_and(|view| view.street.is_some())
}

/// Whether the board's control that opens the page is shown now, or `None` for any other control.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    (action == OrganizerAction::Inspect(OrganizerInspector::OffTheBooks))
        .then(|| open.lists_boards() && has_entry(client, session))
}

fn dollars(micros: i128) -> String {
    human_numbers::currency_to_dollar(micros)
}

/// The figures of one period, in words.
fn figures(street: &OrganizerStreet) -> String {
    let homes = street.taken_micros - street.from_shops_micros;
    let mut text = format!(
        "PAY STOLEN BY EMPLOYERS · {}\nWhat they kept by paying less than the legal minimum. It is an estimate: almost nobody checks.",
        dollars(street.stolen_pay_micros),
    );
    if street.short_micros == 0 {
        text.push_str("\n\nNO KIND OF HOUSEHOLD WENT SHORT\nWages and relief covered needs and rent in each kind of household taken together, so nobody sold or stole. This misses people who go short in a kind that gets by.");
        return text;
    }
    let _ = write!(
        text,
        "\n\nPEOPLE WENT SHORT BY · {}\nWhat needs and rent cost beyond wages and relief, by whole kinds of household. It misses people who go short in a kind that gets by.\nSelling drugs brought them · {}\nThey took · {}, of it {} from homes across the county and {} from shops\nThey went without · {}",
        dollars(street.short_micros),
        dollars(street.earned_micros),
        dollars(street.taken_micros),
        dollars(homes),
        dollars(street.from_shops_micros),
        dollars(street.gone_without_micros()),
    );
    if street.hours > 0 {
        let an_hour = (street.earned_micros + street.taken_micros) / i128::from(street.hours);
        let _ = write!(
            text,
            "\nIt took them {} hours, about {} an hour",
            human_numbers::grouped(u128::from(street.hours)),
            dollars(an_hour),
        );
    }
    let _ = write!(
        text,
        "\n\nWHO ELSE LIVES OFF IT\nThe owners who run the trade · {}\nTheir supplier abroad · {}",
        dollars(street.runners_micros),
        dollars(street.supplier_micros),
    );
    text
}

/// What the police made of it: the people taken to the county's jail, those of them for selling or stealing, and the
/// policy the police go by from here on (ADR491, ADR492); then who is away from their household, and who came home
/// (ADR493).
pub(super) fn arrests(jail: &PrisonRow) -> String {
    let policy = jail.policing.map_or(
        "jail for selling and for stealing, as before. The county's board can change it.",
        words::policing_words,
    );
    format!(
        "\n\nTAKEN TO JAIL · {}\nFor selling or stealing · {}\nHow the police go about it · {policy}\n\nAWAY FROM HOME, IN JAIL OR PRISON · {}\nCame home, looking for work · {}\nWhoever is taken is gone from their household: no pay, no care, no hours. The rent stays.",
        human_numbers::grouped(u128::from(jail.taken)),
        human_numbers::grouped(u128::from(jail.taken_street)),
        human_numbers::grouped(u128::from(jail.held) + u128::from(jail.in_prison)),
        human_numbers::grouped(u128::from(jail.home)),
    )
}

/// How many of the county's people have a felony record (ADR495).
fn records(street: &OrganizerStreet) -> String {
    format!(
        "\n\nPEOPLE WITH A FELONY RECORD · about {}\nWhoever comes home from state prison keeps one.",
        human_numbers::grouped(u128::from((street.records + 500) / 1_000 * 1_000)),
    )
}

/// The body of the page.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    let Some(view) = super::strike_fund::live_view(client, session) else {
        return "Living off the books is read at the live period. Return Live to read it.".into();
    };
    view.street.as_ref().map_or_else(
        || "This shows once the first period closes.".into(),
        |street| {
            format!(
                "{QUESTION}\n\nRead at period {}\n\n{}{}{}\n\n{CLOSE}\n\n{SOURCES}",
                view.period,
                figures(street),
                prisons::page_at(client, view.period)
                    .and_then(|page| page.prisons.iter().find(|row| row.jail))
                    .map(arrests)
                    .unwrap_or_default(),
                records(street),
            )
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{figures, records, SOURCES};
    use babylon_practice_contract::OrganizerStreet;

    const MILLION: i128 = 1_000_000_000_000;

    fn street() -> OrganizerStreet {
        OrganizerStreet {
            short_micros: 50 * MILLION,
            earned_micros: 20 * MILLION,
            taken_micros: 7 * MILLION,
            from_shops_micros: MILLION,
            runners_micros: 10 * MILLION,
            supplier_micros: 10 * MILLION,
            hours: 3_857_142,
            stolen_pay_micros: 6 * MILLION,
            records: 161_732,
        }
    }

    #[test]
    fn stolen_pay_comes_first_and_every_part_of_what_people_lacked_is_told() {
        let text = figures(&street());
        assert!(
            text.starts_with("PAY STOLEN BY EMPLOYERS · $6,000,000"),
            "{text}"
        );
        for words in [
            "PEOPLE WENT SHORT BY · $50,000,000",
            "Selling drugs brought them · $20,000,000",
            "They took · $7,000,000, of it $6,000,000 from homes",
            "and $1,000,000 from shops",
            "They went without · $23,000,000",
            "3,857,142 hours, about $7 an hour",
            "The owners who run the trade · $10,000,000",
        ] {
            assert!(text.contains(words), "{words}: {text}");
        }
    }

    #[test]
    fn the_people_with_a_record_are_an_estimate_to_the_thousand() {
        assert!(records(&street()).contains("RECORD · about 162,000\n"));
        assert!(SOURCES.contains("have a felony record"));
    }

    #[test]
    fn a_county_where_nobody_goes_short_has_a_quiet_street() {
        let text = figures(&OrganizerStreet {
            short_micros: 0,
            earned_micros: 0,
            taken_micros: 0,
            from_shops_micros: 0,
            runners_micros: 0,
            supplier_micros: 0,
            hours: 0,
            ..street()
        });
        assert!(text.contains("NO KIND OF HOUSEHOLD WENT SHORT"), "{text}");
        assert!(text.contains("misses people who go short"), "{text}");
        assert!(!text.contains("The owners who run the trade"), "{text}");
    }

    #[test]
    fn the_page_tells_a_published_count_from_our_own_math() {
        let (published, ours) = SOURCES
            .split_once("Our own math: ")
            .expect("both kinds of figure");
        assert!(published.contains("Published: what the whole country spends on drugs"));
        assert!(ours.contains("Wayne's part of the drug money"));
        assert!(ours.contains("taken to jail in a period"));
    }
}
