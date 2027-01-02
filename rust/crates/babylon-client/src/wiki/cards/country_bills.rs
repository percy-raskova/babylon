//! What businesses owe each other across the economy at the committed period, on every county page.
//!
//! One card over `all_bills_for_frame` (ADR398): what stands owed, what was sold on terms and paid in the period,
//! and which businesses failed to pay and left their makers with the loss.

use babylon_persistence::observer_reader::{AllBillsReading, BillStanding};
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::production;
use crate::ui::dossier_compose::{DossierSegment, DossierTone, Named};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "How deep are businesses in debt to each other, and who failed to pay?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("country-bills");

/// The honest line when no business sold on terms.
const NO_BILLS: &str = "No business sold to another on credit in this period.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::County],
    question: QUESTION,
    render,
};

/// One authenticated frame and one typed cursor read; nothing else is consulted.
fn render(request: &CardRequest) -> CardOutcome {
    access::with_material_cursor(request, |cursor, tick_hash| {
        cursor
            .all_bills_for_frame(
                request.campaign,
                request.tick,
                request.foundation,
                tick_hash,
            )
            .map(|reading| reading_outcome(&reading))
    })
}

#[must_use]
fn reading_outcome(reading: &AllBillsReading) -> CardOutcome {
    if *reading == AllBillsReading::default() {
        return CardOutcome::Missing(NO_BILLS.to_owned());
    }
    CardOutcome::Rows(compose(reading))
}

/// Pure composition: the sums, then the largest debtors, then who failed.
#[must_use]
pub(crate) fn compose(reading: &AllBillsReading) -> Vec<Vec<DossierSegment>> {
    let money = human_numbers::money;
    let count = |n: usize| human_numbers::grouped(n as u128);
    let mut rows = vec![
        vec![access::segment(
            format!(
                "{} is owed for goods bought on credit, by {} businesses to {} makers.",
                money(reading.owed_micros),
                count(reading.debtors),
                count(reading.creditors)
            ),
            DossierTone::Bone,
        )],
        vec![access::segment(
            format!(
                "This period {} was sold on credit and {} was paid back.",
                money(reading.sold_micros),
                money(reading.paid_micros)
            ),
            DossierTone::BoneDim,
        )],
    ];
    if reading.overdue_micros > 0 {
        rows.push(vec![access::segment(
            format!(
                "{} is late. What is still unpaid as the next period opens is written off.",
                money(reading.overdue_micros)
            ),
            DossierTone::BoneDim,
        )]);
    }
    named(&mut rows, "The deepest in debt:", &reading.largest, |row| {
        row.due_micros + row.overdue_micros
    });
    if reading.written_off_micros > 0 {
        rows.push(vec![access::segment(
            format!(
                "Makers gave up {} that buyers never paid.",
                money(reading.written_off_micros)
            ),
            DossierTone::Crimson,
        )]);
        named(&mut rows, "Who failed to pay:", &reading.failed, |row| {
            row.written_off_micros
        });
    }
    rows
}

fn named(
    rows: &mut Vec<Vec<DossierSegment>>,
    heading: &str,
    businesses: &[BillStanding],
    amount: impl Fn(&BillStanding) -> i128,
) {
    if businesses.is_empty() {
        return;
    }
    rows.push(vec![access::segment(heading.to_owned(), DossierTone::Gold)]);
    for row in businesses {
        rows.push(vec![
            access::segment("  ".to_owned(), DossierTone::BoneDim),
            access::name(
                production::business_name(&row.name),
                Named::Workplace(row.site_id),
            ),
            access::segment(
                format!(", {}", human_numbers::money(amount(row))),
                DossierTone::BoneDim,
            ),
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_material_circuit::SiteId;

    fn row(name: &str, due: i128, written_off: i128) -> BillStanding {
        BillStanding {
            site_id: SiteId::from_bytes([1; 32]),
            name: name.to_owned(),
            due_micros: due * 1_000_000,
            overdue_micros: 0,
            written_off_micros: written_off * 1_000_000,
        }
    }

    #[test]
    fn the_rows_say_what_is_owed_and_who_failed() {
        let reading = AllBillsReading {
            owed_micros: 90_000_000,
            overdue_micros: 5_000_000,
            debtors: 3,
            creditors: 2,
            sold_micros: 80_000_000,
            paid_micros: 60_000_000,
            written_off_micros: 7_000_000,
            largest: vec![
                row("Wayne County: Food", 50, 0),
                row(
                    "representative capital_goods — Bethel Census Area/AtCellReserveRate",
                    30,
                    0,
                ),
            ],
            failed: vec![row("Oakland County: Energy", 0, 7)],
        };
        let text: Vec<String> = compose(&reading)
            .iter()
            .map(|row| row.iter().map(|segment| segment.text.as_str()).collect())
            .collect();
        assert_eq!(
            text,
            [
                "$90.00 is owed for goods bought on credit, by 3 businesses to 2 makers.",
                "This period $80.00 was sold on credit and $60.00 was paid back.",
                "$5.00 is late. What is still unpaid as the next period opens is written off.",
                "The deepest in debt:",
                "  Wayne County: Food, $50.00",
                "  Capital goods around Bethel Census Area, $30.00",
                "Makers gave up $7.00 that buyers never paid.",
                "Who failed to pay:",
                "  Oakland County: Energy, $7.00",
            ]
        );
    }

    #[test]
    fn a_period_without_credit_says_so() {
        assert_eq!(
            reading_outcome(&AllBillsReading::default()),
            CardOutcome::Missing(NO_BILLS.to_owned())
        );
    }
}
