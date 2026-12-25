//! Company hold: what the company that owns this workplace held back for its stopped plants before it paid its
//! shareholders.
//!
//! One card over `site_company_hold_for_frame` (ADR464). A company keeps profit back for a plant of its own that
//! stopped and would pay again, and pays out the rest. The card says what it held, what its plants took of it and what
//! is still in its cash.

use babylon_persistence::observer_reader::CompanyHoldReading;
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "Did its owning company keep profit back to start a stopped plant again?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("company-hold");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line when the company held nothing back.
const NOTHING_HELD: &str =
    "No company held profit back here: no stopped plant of its owner would pay enough to start again.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Workplace],
    question: QUESTION,
    render,
};

/// One authenticated frame and one typed cursor read; nothing else is consulted.
fn render(request: &CardRequest) -> CardOutcome {
    let Some(site) = request.workplace_site else {
        return CardOutcome::Missing(NO_BOUND_SITE.to_owned());
    };
    access::with_material_cursor(request, |cursor, tick_hash| {
        cursor
            .site_company_hold_for_frame(
                request.campaign,
                request.tick,
                site,
                request.foundation,
                tick_hash,
            )
            .map(reading_outcome)
    })
}

#[must_use]
fn reading_outcome(reading: Option<CompanyHoldReading>) -> CardOutcome {
    reading.map_or_else(
        || CardOutcome::Missing(NOTHING_HELD.to_owned()),
        |reading| CardOutcome::Rows(compose(&reading)),
    )
}

fn row(label: &str, value: String) -> Vec<DossierSegment> {
    vec![
        access::segment(format!("{label}  "), DossierTone::BoneDim),
        access::segment(value, DossierTone::Bone),
    ]
}

/// Pure composition: what happened in a sentence, then the money.
#[must_use]
pub(crate) fn compose(reading: &CompanyHoldReading) -> Vec<Vec<DossierSegment>> {
    let what = match (reading.restarted, reading.held_micros) {
        (0, 0) => "It had no profit to keep back, so its stopped plants stay shut".to_owned(),
        (0, _) => "It kept profit back, and no plant could start again yet".to_owned(),
        (1, _) => "It started a stopped plant again".to_owned(),
        (plants, _) => format!("It started {plants} stopped plants again"),
    };
    vec![
        vec![access::segment(what, DossierTone::Gold)],
        row("Stopped plants that would pay", reading.plants.to_string()),
        row("They asked", human_numbers::money(reading.asked_micros)),
        row(
            "Kept from the shareholders",
            human_numbers::money(reading.held_micros),
        ),
        row(
            "Put into its plants",
            human_numbers::money(reading.put_in_micros),
        ),
        row(
            "Still in its cash, to be judged again next turn",
            human_numbers::money(reading.held_micros - reading.put_in_micros),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELD: CompanyHoldReading = CompanyHoldReading {
        plants: 2,
        asked_micros: 90_000_000,
        held_micros: 60_000_000,
        put_in_micros: 45_000_000,
        restarted: 1,
    };

    fn text(reading: &CompanyHoldReading) -> Vec<String> {
        compose(reading)
            .iter()
            .map(|row| row.iter().map(|segment| segment.text.as_str()).collect())
            .collect()
    }

    #[test]
    fn what_was_held_is_what_was_put_in_and_what_is_left() {
        assert_eq!(
            text(&HELD),
            [
                "It started a stopped plant again",
                "Stopped plants that would pay  2",
                "They asked  $90.00",
                "Kept from the shareholders  $60.00",
                "Put into its plants  $45.00",
                "Still in its cash, to be judged again next turn  $15.00",
            ]
        );
    }

    #[test]
    fn a_company_that_started_nothing_says_whether_it_had_the_money() {
        let waiting = CompanyHoldReading {
            put_in_micros: 0,
            restarted: 0,
            ..HELD
        };
        assert_eq!(
            text(&waiting)[0],
            "It kept profit back, and no plant could start again yet"
        );
        let broke = CompanyHoldReading {
            held_micros: 0,
            ..waiting
        };
        assert_eq!(
            text(&broke)[0],
            "It had no profit to keep back, so its stopped plants stay shut"
        );
    }

    #[test]
    fn a_company_that_held_nothing_says_so() {
        assert_eq!(
            reading_outcome(None),
            CardOutcome::Missing(NOTHING_HELD.to_owned())
        );
    }
}
