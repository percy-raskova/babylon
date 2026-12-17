//! Business accounts: what the owning company's books hold at the committed
//! period.
//!
//! One card over `company_accounts_for_frame`: the owning company is bound by
//! the page from the published opening report's member rows, and the read
//! selects exactly that company's legal parent books, consolidated books and
//! consolidation eliminations for the committed frame. The rows are the
//! returned books in their own field order with exact money; a period whose
//! books hold only zeros shows those zeros, and nothing is invented.

use babylon_kernel::currency::Currency;
use babylon_persistence::company_statements::{CompanyBookPeriod, CompanyEliminations};
use babylon_persistence::money_journal::SelectedCompanyAccounts;
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "What do the owning company's books hold in the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-accounts");

/// The honest line when no owning company is bound to this site.
const NO_BOUND_COMPANY: &str =
    "No owning company is published for this site in this view at the committed period.";

/// The honest line at the foundation, where no committed tick identity exists.
const FOUNDATION: &str = "Company-books reads begin with the first committed period.";

/// The returned balance fields, in their declared order.
const BALANCE_FIELDS: usize = 13;

/// The returned elimination lines: three opening-to-closing pairs and six
/// single amounts.
const ELIMINATION_ROWS: usize = 9;

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Workplace],
    question: QUESTION,
    render,
};

/// One typed read and one pure composition; nothing else is consulted.
fn render(request: &CardRequest) -> CardOutcome {
    let Some(company) = request.workplace_company else {
        return CardOutcome::Missing(NO_BOUND_COMPANY.to_owned());
    };
    let Some(tick_hash) = request.tick_hash else {
        return CardOutcome::Missing(FOUNDATION.to_owned());
    };
    let reader = match access::economy_reader(request.visibility) {
        Ok(reader) => reader,
        Err(error) => return CardOutcome::Refused(error.to_string()),
    };
    // The read addresses the committed frame by its hex digests.
    let foundation = crate::dossier::hex_bytes(request.foundation);
    let hash = crate::dossier::hex_bytes(tick_hash);
    match reader.company_accounts_for_frame(
        request.campaign,
        request.tick,
        company,
        &foundation,
        &hash,
    ) {
        Ok(accounts) => CardOutcome::Rows(compose(&accounts)),
        Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

/// Pure composition: the legal parent books, the consolidated books and the
/// consolidation eliminations as returned, each balance line opening to
/// closing with exact grouped money.
#[must_use]
pub(crate) fn compose(accounts: &SelectedCompanyAccounts) -> Vec<Vec<DossierSegment>> {
    let mut rows = Vec::with_capacity(3 + BALANCE_FIELDS * 2 + ELIMINATION_ROWS);
    rows.push(heading("Parent books"));
    rows.extend(book_rows(&accounts.parent));
    rows.push(heading("Consolidated books"));
    rows.extend(book_rows(&accounts.consolidated));
    rows.push(heading("Consolidation eliminations"));
    rows.extend(elimination_rows(&accounts.eliminations));
    rows
}

/// One book's balance lines: opening to closing, in the returned field order.
#[must_use]
fn book_rows(books: &CompanyBookPeriod) -> Vec<Vec<DossierSegment>> {
    let opening = &books.opening;
    let closing = &books.closing;
    vec![
        pair_row("Spendable cash", &opening.cash, &closing.cash),
        pair_row("Restricted funds", &opening.reserves, &closing.reserves),
        pair_row("Receivables", &opening.receivables, &closing.receivables),
        pair_row(
            "Advances on equipment",
            &opening.advances,
            &closing.advances,
        ),
        pair_row("Inventory", &opening.inventory, &closing.inventory),
        pair_row("Freight", &opening.freight, &closing.freight),
        pair_row("Equipment", &opening.equipment, &closing.equipment),
        pair_row("Investments", &opening.investments, &closing.investments),
        pair_row(
            "Public debt held",
            &opening.public_debt,
            &closing.public_debt,
        ),
        pair_row("Assets", &opening.assets, &closing.assets),
        pair_row("Liabilities", &opening.liabilities, &closing.liabilities),
        pair_row("Equity", &opening.equity, &closing.equity),
        pair_row(
            "Retained earnings",
            &opening.retained_earnings,
            &closing.retained_earnings,
        ),
    ]
}

/// The returned eliminations exactly: paired openings and closes where the
/// struct carries both, single amounts where it carries one.
#[must_use]
fn elimination_rows(eliminations: &CompanyEliminations) -> Vec<Vec<DossierSegment>> {
    vec![
        pair_row(
            "Member investments",
            &eliminations.opening_investments,
            &eliminations.closing_investments,
        ),
        pair_row(
            "Intercompany claims",
            &eliminations.opening_intercompany_claims,
            &eliminations.closing_intercompany_claims,
        ),
        value_row("Internal distributions", &eliminations.distributions),
        value_row("Internal contributions", &eliminations.contributions),
        value_row("Internal sales", &eliminations.sales),
        value_row("Internal seller cost", &eliminations.seller_cost),
        value_row("Margin created", &eliminations.margin_created),
        value_row("Margin realized", &eliminations.margin_realized),
        pair_row(
            "Unrealized margin",
            &eliminations.opening_unrealized_margin,
            &eliminations.closing_unrealized_margin,
        ),
    ]
}

/// A group heading above its lines.
fn heading(text: &str) -> Vec<DossierSegment> {
    vec![DossierSegment {
        text: text.to_owned(),
        tone: DossierTone::Gold,
    }]
}

/// One field that the returned books carry at both opening and close.
fn pair_row(label: &str, opening: &Currency, closing: &Currency) -> Vec<DossierSegment> {
    vec![field(label), amount(opening), separator(), amount(closing)]
}

/// One field that the returned books carry as a single amount.
fn value_row(label: &str, value: &Currency) -> Vec<DossierSegment> {
    vec![field(label), amount(value)]
}

/// De-emphasized field name.
fn field(label: &str) -> DossierSegment {
    DossierSegment {
        text: format!("{label}  "),
        tone: DossierTone::BoneDim,
    }
}

/// Primary returned amount.
fn amount(value: &Currency) -> DossierSegment {
    DossierSegment {
        text: human_numbers::currency(value.micro_units()),
        tone: DossierTone::Bone,
    }
}

/// ASCII opening-to-closing separator; the card font carries no middle dot.
fn separator() -> DossierSegment {
    DossierSegment {
        text: " \u{2192} ".to_owned(),
        tone: DossierTone::Gold,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EnvVarGuard;
    use crate::wiki::card::{ClassReading, OrganizerKnowledge};
    use babylon_material_circuit::{CompanyId, SiteId};
    use babylon_persistence::company_statements::{CompanyBalance, CompanyCashFlow, CompanyIncome};
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::ArchivePageRef;
    use uuid::Uuid;

    fn money(micros: i128) -> Currency {
        Currency::from_micro_units(micros)
    }

    /// One book whose only nonzero field is the spendable cash the test sets.
    fn books(opening_cash: i128, closing_cash: i128) -> CompanyBookPeriod {
        CompanyBookPeriod {
            opening: CompanyBalance {
                cash: money(opening_cash),
                ..CompanyBalance::default()
            },
            closing: CompanyBalance {
                cash: money(closing_cash),
                ..CompanyBalance::default()
            },
            income: CompanyIncome::default(),
            cash_flow: CompanyCashFlow::default(),
        }
    }

    fn accounts() -> SelectedCompanyAccounts {
        SelectedCompanyAccounts {
            parent: books(1_000_000, 1_500_000),
            consolidated: books(2_000_000, 2_500_000),
            eliminations: CompanyEliminations::default(),
        }
    }

    fn request() -> CardRequest {
        CardRequest {
            campaign: CampaignId::from_uuid(Uuid::nil()),
            subject: ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, "7".to_owned())
                .expect("the authored fixture satisfies the constructor invariants"),
            tick: 3,
            foundation: [0xab; 32],
            tick_hash: Some([0xcd; 32]),
            visibility: ObserverVisibility::FullObserver,
            workplace_site: Some(SiteId::from_bytes([4; 32])),
            workplace_company: Some(CompanyId::from_bytes([6; 32])),
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
        }
    }

    fn row_text(row: &[DossierSegment]) -> String {
        row.iter().map(|segment| segment.text.as_str()).collect()
    }

    #[test]
    fn compose_keeps_the_returned_book_order_with_exact_money() {
        let rows = compose(&accounts());
        assert_eq!(rows.len(), 3 + 2 * BALANCE_FIELDS + ELIMINATION_ROWS);
        assert_eq!(row_text(&rows[0]), "Parent books");
        assert_eq!(row_text(&rows[1]), "Spendable cash  $1.00 → $1.50");
        assert_eq!(row_text(&rows[2]), "Restricted funds  $0.00 → $0.00");
        assert_eq!(row_text(&rows[4]), "Advances on equipment  $0.00 → $0.00");
        assert_eq!(row_text(&rows[9]), "Public debt held  $0.00 → $0.00");
        assert_eq!(row_text(&rows[13]), "Retained earnings  $0.00 → $0.00");
        assert_eq!(row_text(&rows[14]), "Consolidated books");
        assert_eq!(row_text(&rows[15]), "Spendable cash  $2.00 → $2.50");
        assert_eq!(row_text(&rows[28]), "Consolidation eliminations");
        assert_eq!(row_text(&rows[29]), "Member investments  $0.00 → $0.00");
        assert_eq!(row_text(&rows[37]), "Unrealized margin  $0.00 → $0.00");
    }

    #[test]
    fn zero_lines_stay_explicit_and_never_read_as_missing() {
        let mut accounts = accounts();
        accounts.parent = books(0, 0);
        accounts.consolidated = books(0, 0);
        let rows = compose(&accounts);
        assert_eq!(rows.len(), 3 + 2 * BALANCE_FIELDS + ELIMINATION_ROWS);
        for (index, row) in rows.iter().enumerate() {
            let text = row_text(row);
            if matches!(index, 0 | 14 | 28) {
                assert!(!text.contains('$'), "a heading carries no amount: {text}");
            } else {
                assert!(text.contains("$0.00"), "zero stays explicit: {text}");
            }
        }
        accounts.eliminations.margin_created = money(1_250_000);
        let rows = compose(&accounts);
        assert_eq!(row_text(&rows[35]), "Margin created  $1.25");
    }

    #[test]
    fn compose_rows_stay_in_the_card_font_without_the_middle_dot() {
        for row in compose(&accounts()) {
            let text = row_text(&row);
            assert!(!text.contains('\u{00b7}'), "no middle dot: {text}");
            assert!(
                text.chars()
                    .all(|character| character.is_ascii() || character == '→'),
                "only ASCII and the safe arrow glyph: {text}"
            );
        }
    }

    #[test]
    fn render_reports_a_missing_company_binding_before_any_read() {
        let request = CardRequest {
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
            ..request()
        };
        match render(&request) {
            CardOutcome::Missing(reason) => assert_eq!(
                reason,
                "No owning company is published for this site in this view at the committed period."
            ),
            other => panic!("expected a missing binding, got {other:?}"),
        }
    }

    #[test]
    fn render_at_the_foundation_reports_where_company_books_begin() {
        let request = CardRequest {
            tick: 0,
            tick_hash: None,
            ..request()
        };
        match render(&request) {
            CardOutcome::Missing(reason) => assert_eq!(reason, FOUNDATION),
            other => panic!("expected the foundation line, got {other:?}"),
        }
    }

    #[test]
    fn an_absent_observer_credential_is_a_named_refusal_not_content() {
        let observer = EnvVarGuard::lock("BABYLON_OBSERVER_DSN");
        observer.remove();
        match render(&request()) {
            CardOutcome::Refused(reason) => {
                assert!(
                    reason.contains("MissingDsn"),
                    "refusal names its cause: {reason}"
                );
            }
            other => panic!("expected a named refusal, got {other:?}"),
        }
    }

    #[test]
    fn an_absent_known_credential_refuses_without_inventing_content() {
        let known = EnvVarGuard::lock("BABYLON_READER_DSN");
        known.remove();
        let request = CardRequest {
            visibility: ObserverVisibility::KnownPreview,
            ..request()
        };
        match render(&request) {
            CardOutcome::Refused(reason) => {
                assert!(
                    reason.contains("MissingDsn"),
                    "refusal names its cause: {reason}"
                );
            }
            other => panic!("expected a named refusal, got {other:?}"),
        }
    }
}
