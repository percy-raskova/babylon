//! Business money use: what this workplace's business did with its profit, and the yearly profit rates it compared.
//!
//! One card over `site_money_use_for_frame` (ADR463). A business puts its money where it earns most a year: more of
//! the same machines, machines that save labor, or its owners' pockets. The card gives the choice first, then the
//! rates behind it and what the business could order.

use babylon_material_circuit::MoneyUse;
use babylon_persistence::observer_reader::MoneyUseReading;
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "What did this business do with its profit, and why?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-money-use");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line when the business is not judged by profit.
const NOT_JUDGED: &str =
    "It doesn't weigh one profit against another: public money carries it, it sells at no \
     price, or it buys no machines.";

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
            .site_money_use_for_frame(
                request.campaign,
                request.tick,
                site,
                request.foundation,
                tick_hash,
            )
            .map(|readings| reading_outcome(&readings))
    })
}

#[must_use]
fn reading_outcome(readings: &[MoneyUseReading]) -> CardOutcome {
    if readings.is_empty() {
        return CardOutcome::Missing(NOT_JUDGED.to_owned());
    }
    CardOutcome::Rows(readings.iter().flat_map(compose).collect())
}

/// What the business did and why, in a sentence each.
const fn choice(reading: &MoneyUseReading) -> (&'static str, &'static str) {
    match reading.chosen {
        MoneyUse::Grow if reading.size_after > reading.size_before => (
            "It is growing",
            "Another machine earns more than its owners ask, and it sells all it makes.",
        ),
        MoneyUse::Grow => (
            "It means to grow",
            "Another machine earns more than its owners ask. It waits for machines it ordered before, or is too \
             small to add one every turn.",
        ),
        MoneyUse::SaveLabor => (
            "It is changing to machines that save labor",
            "They earn more than another of the machines it has. It will need fewer hours for the same goods.",
        ),
        MoneyUse::LetGo if reading.machine_yearly_bps < 0 => (
            "It is running down",
            "Another machine would lose money, so it buys none and wears out those it has.",
        ),
        MoneyUse::LetGo => (
            "It is shrinking",
            "Another machine earns less than its owners ask, so they take the profit and some worn machines \
             aren't replaced.",
        ),
        MoneyUse::LetIdleGo => (
            "It is shedding idle machines",
            "A machine still pays here, but too many stand idle, so some worn ones aren't replaced.",
        ),
        MoneyUse::Keep => (
            "It is staying the same size",
            "Another machine would pay, but it has goods unsold or room left in the machines it has.",
        ),
    }
}

/// A yearly rate: basis points as a percentage with one decimal.
fn rate(bps: i64) -> String {
    let tenths = bps.div_euclid(10);
    let sign = if tenths < 0 { "-" } else { "" };
    let size = tenths.unsigned_abs();
    format!("{sign}{}.{}%", size / 10, size % 10)
}

fn row(label: &str, value: String) -> Vec<DossierSegment> {
    vec![
        access::segment(format!("{label}  "), DossierTone::BoneDim),
        access::segment(value, DossierTone::Bone),
    ]
}

/// Pure composition: the choice, its reason, the rates it compared, and its machines.
#[must_use]
pub(crate) fn compose(reading: &MoneyUseReading) -> Vec<Vec<DossierSegment>> {
    let (did, why) = choice(reading);
    let mut rows = vec![
        vec![access::segment(did.to_owned(), DossierTone::Gold)],
        vec![access::segment(why.to_owned(), DossierTone::Bone)],
        row(
            "Another machine earns a year",
            rate(reading.machine_yearly_bps),
        ),
    ];
    if let Some(step) = reading.step_yearly_bps {
        rows.push(row("Machines that save labor earn a year", rate(step)));
    }
    rows.push(row(
        "Its owners ask at least",
        rate(i64::from(reading.least_yearly_bps)),
    ));
    rows.push(row(
        "Machines it means to have",
        if reading.size_after == reading.size_before {
            reading.size_after.to_string()
        } else {
            format!("{} → {}", reading.size_before, reading.size_after)
        },
    ));
    if reading.wanted > 0 {
        rows.push(row(
            "It ordered",
            format!(
                "{} of the {} it wanted, at {} each",
                reading.ordered,
                reading.wanted,
                human_numbers::money(reading.price_micros)
            ),
        ));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROWING: MoneyUseReading = MoneyUseReading {
        chosen: MoneyUse::Grow,
        machine_yearly_bps: 1_437,
        step_yearly_bps: Some(906),
        least_yearly_bps: 1_000,
        size_before: 200,
        size_after: 202,
        wanted: 5,
        ordered: 3,
        price_micros: 40_000_000,
    };

    fn text(reading: &MoneyUseReading) -> Vec<String> {
        compose(reading)
            .iter()
            .map(|row| row.iter().map(|segment| segment.text.as_str()).collect())
            .collect()
    }

    #[test]
    fn the_choice_comes_first_and_then_the_rates_it_compared() {
        assert_eq!(
            text(&GROWING),
            [
                "It is growing",
                "Another machine earns more than its owners ask, and it sells all it makes.",
                "Another machine earns a year  14.3%",
                "Machines that save labor earn a year  9.0%",
                "Its owners ask at least  10.0%",
                "Machines it means to have  200 → 202",
                "It ordered  3 of the 5 it wanted, at $40.00 each",
            ]
        );
    }

    #[test]
    fn a_business_that_earns_too_little_on_a_machine_shrinks_and_one_that_loses_runs_down() {
        let shrinking = text(&MoneyUseReading {
            chosen: MoneyUse::LetGo,
            machine_yearly_bps: 0,
            step_yearly_bps: None,
            size_after: 199,
            wanted: 0,
            ..GROWING
        });
        assert_eq!(shrinking[0], "It is shrinking");
        let rows = text(&MoneyUseReading {
            chosen: MoneyUse::LetGo,
            machine_yearly_bps: -55,
            step_yearly_bps: None,
            size_after: 200,
            wanted: 0,
            ..GROWING
        });
        assert_eq!(rows[0], "It is running down");
        assert_eq!(rows[2], "Another machine earns a year  -0.6%");
        assert_eq!(rows.last().expect("rows"), "Machines it means to have  200");
    }

    #[test]
    fn a_business_that_isnt_judged_by_profit_says_so() {
        assert_eq!(
            reading_outcome(&[]),
            CardOutcome::Missing(NOT_JUDGED.to_owned())
        );
    }
}
