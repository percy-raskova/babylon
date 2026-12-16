//! Business balance sheet: what this workplace's site owns and owes.
//!
//! One card over `published_site_period`: the read must be the exact
//! committed observation the page shows, and the rows keep the published
//! line order with exact grouped money. A period with physical books only
//! says so; it never renders invented monetary lines.

use babylon_kernel::currency::Currency;
use babylon_persistence::site_financial_statements::SiteStatementSummary;
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "What does this business own and owe at the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-balance-sheet");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line when the period kept physical books only.
const PHYSICAL_BOOKS_ONLY: &str =
    "This period kept physical books only; no monetary balance sheet was published.";

/// The honest line when the published period is not the observed one.
const SOURCE_CHANGED: &str = "The published site period did not match the committed observation.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Workplace],
    question: QUESTION,
    render,
};

/// One typed read and one pure composition; nothing else is consulted.
fn render(request: &CardRequest) -> CardOutcome {
    let Some(site) = request.workplace_site else {
        return CardOutcome::Missing(NO_BOUND_SITE.to_owned());
    };
    let reader = match access::economy_reader(request.visibility) {
        Ok(reader) => reader,
        Err(error) => return CardOutcome::Refused(error.to_string()),
    };
    match reader.published_site_period(request.campaign, request.tick, site) {
        Ok(period) if access::published_identity_matches(&period, request) => {
            match &period.statement {
                Some(statement) => CardOutcome::Rows(compose(statement)),
                None => CardOutcome::Missing(PHYSICAL_BOOKS_ONLY.to_owned()),
            }
        }
        Ok(_) => CardOutcome::Refused(SOURCE_CHANGED.to_owned()),
        Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

/// Pure composition: the published balance lines in order, opening to
/// closing, with exact grouped money.
#[must_use]
pub(crate) fn compose(statement: &SiteStatementSummary) -> Vec<Vec<DossierSegment>> {
    let lines: [(&str, &Currency, &Currency); 20] = [
        (
            "Spendable cash",
            &statement.opening.cash,
            &statement.closing.cash,
        ),
        (
            "Purchase reserves",
            &statement.opening.purchase_reserves,
            &statement.closing.purchase_reserves,
        ),
        (
            "Payroll reserves",
            &statement.opening.payroll_reserves,
            &statement.closing.payroll_reserves,
        ),
        (
            "Inventory",
            &statement.opening.inventory,
            &statement.closing.inventory,
        ),
        (
            "Cargo in transit",
            &statement.opening.freight,
            &statement.closing.freight,
        ),
        (
            "Equipment",
            &statement.opening.equipment,
            &statement.closing.equipment,
        ),
        (
            "Wage receivables",
            &statement.opening.wage_receivables,
            &statement.closing.wage_receivables,
        ),
        (
            "Equity investments",
            &statement.opening.equity_investments,
            &statement.closing.equity_investments,
        ),
        (
            "Advances paid on equipment",
            &statement.opening.equipment_advances_paid,
            &statement.closing.equipment_advances_paid,
        ),
        (
            "Bills receivable",
            &statement.opening.bills_receivable,
            &statement.closing.bills_receivable,
        ),
        (
            "Public debt held",
            &statement.opening.public_debt_held,
            &statement.closing.public_debt_held,
        ),
        (
            "Assets",
            &statement.opening.total_assets,
            &statement.closing.total_assets,
        ),
        (
            "Wage payables",
            &statement.opening.wage_payables,
            &statement.closing.wage_payables,
        ),
        (
            "Advances received on equipment",
            &statement.opening.equipment_advances_received,
            &statement.closing.equipment_advances_received,
        ),
        (
            "Bills payable",
            &statement.opening.bills_payable,
            &statement.closing.bills_payable,
        ),
        (
            "Liabilities",
            &statement.opening.total_liabilities,
            &statement.closing.total_liabilities,
        ),
        (
            "Opening capital",
            &statement.opening.opening_capital,
            &statement.closing.opening_capital,
        ),
        (
            "Contributed capital",
            &statement.opening.contributed_capital,
            &statement.closing.contributed_capital,
        ),
        (
            "Retained earnings",
            &statement.opening.retained_earnings,
            &statement.closing.retained_earnings,
        ),
        (
            "Equity",
            &statement.opening.total_equity,
            &statement.closing.total_equity,
        ),
    ];
    lines
        .into_iter()
        .map(|(label, opening, closing)| {
            vec![
                DossierSegment {
                    text: format!("{label}  "),
                    tone: DossierTone::BoneDim,
                },
                DossierSegment {
                    text: human_numbers::currency(opening.micro_units()),
                    tone: DossierTone::Bone,
                },
                DossierSegment {
                    text: " → ".to_owned(),
                    tone: DossierTone::Gold,
                },
                DossierSegment {
                    text: human_numbers::currency(closing.micro_units()),
                    tone: DossierTone::Bone,
                },
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EnvVarGuard;
    use babylon_material_circuit::{AccountId, IncomeReceipt, IncomeStatement, SiteId};
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::site_financial_statements::{SiteBalanceSheet, SiteCashFlowTotals};
    use babylon_persistence::ArchivePageRef;
    use uuid::Uuid;

    fn money(micros: i128) -> Currency {
        Currency::from_micro_units(micros)
    }

    fn balance(cash: i128) -> SiteBalanceSheet {
        SiteBalanceSheet {
            cash: money(cash),
            purchase_reserves: money(0),
            payroll_reserves: money(0),
            wage_receivables: money(0),
            inventory: money(0),
            freight: money(0),
            equity_investments: money(0),
            equipment: money(0),
            equipment_advances_paid: money(0),
            bills_receivable: money(0),
            public_debt_held: money(0),
            total_assets: money(0),
            wage_payables: money(0),
            equipment_advances_received: money(0),
            bills_payable: money(0),
            total_liabilities: money(0),
            opening_capital: money(0),
            contributed_capital: money(0),
            retained_earnings: money(0),
            total_equity: money(0),
        }
    }

    fn income() -> IncomeReceipt {
        IncomeReceipt {
            account: AccountId::Site(SiteId::from_bytes([4; 32])),
            period: 3,
            opening_capital: money(0),
            opening_retained_earnings: money(0),
            opening_contributed_capital: money(0),
            contributions_received: money(0),
            closing_contributed_capital: money(0),
            distributions_paid: money(0),
            statement: IncomeStatement {
                sales: money(0),
                wage_income: money(0),
                cost_of_goods_sold: money(0),
                productive_labor_capitalized: money(0),
                installation_labor_capitalized: money(0),
                equipment_wear_capitalized: money(0),
                idle_labor_expense: money(0),
                handling_expense: money(0),
                maintenance_labor_expense: money(0),
                maintenance_material_expense: money(0),
                freight_loss_expense: money(0),
                consumption_expense: money(0),
                final_demand_outlay: money(0),
                unused_service_expense: money(0),
                tax_income: money(0),
                tax_expense: money(0),
                public_transfer_income: money(0),
                public_transfer_expense: money(0),
                distribution_income: money(0),
                gift_income: money(0),
                gift_expense: money(0),
                agency_observation_labor_expense: money(0),
            },
            net_income: money(0),
            closing_retained_earnings: money(0),
        }
    }

    fn summary(opening_cash: i128, closing_cash: i128) -> SiteStatementSummary {
        SiteStatementSummary {
            site_id: SiteId::from_bytes([4; 32]),
            opening: balance(opening_cash),
            closing: balance(closing_cash),
            income: income(),
            change_in_equity: money(0),
            cash_flow: SiteCashFlowTotals {
                operating: money(0),
                investing: money(0),
                financing: money(0),
                reserve_reclassification: money(0),
            },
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
            workplace_company: None,
        }
    }

    fn row_text(row: &[DossierSegment]) -> String {
        row.iter().map(|segment| segment.text.as_str()).collect()
    }

    #[test]
    fn balance_rows_keep_the_published_line_order_with_exact_money() {
        let rows = compose(&summary(1_000_000, 2_000_000));
        assert_eq!(rows.len(), 20);
        assert_eq!(row_text(&rows[0]), "Spendable cash  $1.00 → $2.00");
        assert_eq!(row_text(&rows[5]), "Equipment  $0.00 → $0.00");
        assert_eq!(
            row_text(&rows[8]),
            "Advances paid on equipment  $0.00 → $0.00"
        );
        assert_eq!(row_text(&rows[9]), "Bills receivable  $0.00 → $0.00");
        assert_eq!(row_text(&rows[10]), "Public debt held  $0.00 → $0.00");
        assert_eq!(row_text(&rows[11]), "Assets  $0.00 → $0.00");
        assert_eq!(
            row_text(&rows[13]),
            "Advances received on equipment  $0.00 → $0.00"
        );
        assert_eq!(row_text(&rows[14]), "Bills payable  $0.00 → $0.00");
        assert_eq!(row_text(&rows[15]), "Liabilities  $0.00 → $0.00");
        assert_eq!(row_text(&rows[19]), "Equity  $0.00 → $0.00");
    }

    #[test]
    fn zero_lines_stay_explicit_and_never_read_as_missing() {
        let mut statement = summary(0, 0);
        statement.closing.equipment = money(3_500_000);
        let rows = compose(&statement);
        assert_eq!(row_text(&rows[5]), "Equipment  $0.00 → $3.50");
        for row in &rows {
            assert!(row_text(row).contains("$0.00"), "zero stays explicit");
        }
    }

    #[test]
    fn render_reports_a_missing_binding_before_any_read() {
        let request = CardRequest {
            workplace_site: None,
            workplace_company: None,
            ..request()
        };
        match render(&request) {
            CardOutcome::Missing(reason) => assert_eq!(
                reason,
                "No economy site is published for this workplace in this view at the committed period."
            ),
            other => panic!("expected a missing binding, got {other:?}"),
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
