//! Business bills: what this workplace's business owes its makers, and what its buyers owe it.
//!
//! One card over `site_bills_for_frame` (ADR398). A maker sells to a business that is short of cash against a
//! bill due as the next period opens, before wages. A bill that is not paid then is late, and a period later the
//! maker writes it off and takes the loss. The rows name who owes whom, so a reader can follow a debt from one
//! business to the next. A business with no bills says so.

use babylon_persistence::observer_reader::{BillStanding, SiteBillsReading};
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::production;
use crate::ui::dossier_compose::{DossierSegment, DossierTone, Named};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "Whom does this business owe, and who owes it?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-bills");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line when the business neither owes nor is owed.
const NO_BILLS: &str = "It paid cash for what it bought, and nobody owes it for what it sold.";

/// How many businesses a side names before it adds up the rest.
const NAMED: usize = 8;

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
            .site_bills_for_frame(
                request.campaign,
                request.tick,
                site,
                request.foundation,
                tick_hash,
            )
            .map(|reading| reading_outcome(&reading))
    })
}

#[must_use]
fn reading_outcome(reading: &SiteBillsReading) -> CardOutcome {
    if reading.owes.is_empty() && reading.owed.is_empty() {
        return CardOutcome::Missing(NO_BILLS.to_owned());
    }
    CardOutcome::Rows(compose(reading))
}

/// Pure composition: what it owes, then what it is owed, each side the largest first.
#[must_use]
pub(crate) fn compose(reading: &SiteBillsReading) -> Vec<Vec<DossierSegment>> {
    let mut rows = Vec::new();
    for (heading, side) in [
        ("It owes its makers", &reading.owes),
        ("Its buyers owe it", &reading.owed),
    ] {
        if side.is_empty() {
            continue;
        }
        rows.push(vec![
            access::segment(format!("{heading}  "), DossierTone::Gold),
            access::segment(
                human_numbers::money(side.iter().map(standing).sum()),
                DossierTone::Bone,
            ),
        ]);
        rows.extend(side.iter().take(NAMED).map(standing_row));
        if let Some(rest) = side.get(NAMED..).filter(|rest| !rest.is_empty()) {
            rows.push(vec![access::segment(
                format!(
                    "  and {} more, {}",
                    rest.len(),
                    human_numbers::money(rest.iter().map(standing).sum())
                ),
                DossierTone::Dim,
            )]);
        }
    }
    rows
}

const fn standing(row: &BillStanding) -> i128 {
    row.due_micros + row.overdue_micros
}

/// One business: what is due as the next period opens, what is late and what was given up.
fn standing_row(row: &BillStanding) -> Vec<DossierSegment> {
    let mut segments = vec![
        access::segment("  ".to_owned(), DossierTone::BoneDim),
        access::name(
            production::business_name(&row.name),
            Named::Workplace(row.site_id),
        ),
    ];
    for (words, micros, tone) in [
        ("due next period", row.due_micros, DossierTone::Bone),
        ("late", row.overdue_micros, DossierTone::Crimson),
        (
            "written off this period",
            row.written_off_micros,
            DossierTone::Crimson,
        ),
    ] {
        if micros != 0 {
            segments.push(access::segment(" | ".to_owned(), DossierTone::Gold));
            segments.push(access::segment(
                format!("{} {words}", human_numbers::money(micros)),
                tone,
            ));
        }
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_material_circuit::SiteId;

    fn row(name: &str, due: i128, overdue: i128, written_off: i128) -> BillStanding {
        BillStanding {
            site_id: SiteId::from_bytes([1; 32]),
            name: name.to_owned(),
            due_micros: due * 1_000_000,
            overdue_micros: overdue * 1_000_000,
            written_off_micros: written_off * 1_000_000,
        }
    }

    fn text(rows: &[Vec<DossierSegment>]) -> Vec<String> {
        rows.iter()
            .map(|row| row.iter().map(|segment| segment.text.as_str()).collect())
            .collect()
    }

    #[test]
    fn the_rows_name_who_owes_whom_and_what_is_late() {
        let reading = SiteBillsReading {
            owes: vec![row("Wayne County: Materials", 40, 10, 0)],
            owed: vec![row("Oakland County: Food", 0, 0, 7)],
        };
        assert_eq!(
            text(&compose(&reading)),
            [
                "It owes its makers  $50.00",
                "  Wayne County: Materials | $40.00 due next period | $10.00 late",
                "Its buyers owe it  $0.00",
                "  Oakland County: Food | $7.00 written off this period",
            ]
        );
    }

    #[test]
    fn a_long_side_adds_up_the_rest() {
        let reading = SiteBillsReading {
            owes: vec![row("A maker", 1, 0, 0); NAMED + 2],
            owed: Vec::new(),
        };
        let rows = text(&compose(&reading));
        assert_eq!(rows.len(), NAMED + 2);
        assert_eq!(rows[NAMED + 1], "  and 2 more, $2.00");
    }

    #[test]
    fn a_business_without_bills_says_it_paid_cash() {
        assert_eq!(
            reading_outcome(&SiteBillsReading::default()),
            CardOutcome::Missing(NO_BILLS.to_owned())
        );
    }
}
