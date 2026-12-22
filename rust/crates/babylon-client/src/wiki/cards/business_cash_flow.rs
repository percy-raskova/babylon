//! Business cash flow: where this workplace's spendable cash moved.
//!
//! One card over `published_site_period`: the read must be the exact
//! committed observation the page shows. The rows carry the published cash
//! categories with exact grouped money, the change in spendable cash is
//! derived by checked subtraction only, and the card closes with the
//! published basis line: spendable cash excludes purchase and payroll
//! reserves.

use babylon_kernel::currency::Currency;
use babylon_persistence::site_financial_statements::SiteStatementSummary;
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "Where did this business's spendable cash move in the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-cash-flow");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line when the period kept physical books only.
const PHYSICAL_BOOKS_ONLY: &str =
    "This period kept physical books only; no monetary cash flow was published.";

/// The honest line when the published period is not the observed one.
const SOURCE_CHANGED: &str = "The published site period did not match the committed observation.";

/// The honest line when the cash change cannot be derived by checked money.
const UNPROVED_CHANGE: &str =
    "The change in spendable cash could not be derived from the published balance lines.";

/// The published basis line; it also holds when no cash moved.
const SPENDABLE_BASIS: &str = "Spendable cash excludes purchase and payroll reserves.";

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

/// One published money line: label and exact grouped value.
fn money_row(label: &str, value: &Currency) -> Vec<DossierSegment> {
    vec![
        DossierSegment {
            text: format!("{label}  "),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: human_numbers::currency(value.micro_units()),
            tone: DossierTone::Bone,
        },
    ]
}

/// Pure composition: the published cash categories, the checked change in
/// spendable cash, and the published basis line.
#[must_use]
pub(crate) fn compose(statement: &SiteStatementSummary) -> Vec<Vec<DossierSegment>> {
    let flow = &statement.cash_flow;
    let mut rows = vec![
        money_row("Operating", &flow.operating),
        money_row("Investing", &flow.investing),
        money_row("Financing", &flow.financing),
        money_row("Reserve reclassification", &flow.reserve_reclassification),
    ];
    match statement.closing.cash.checked_sub(statement.opening.cash) {
        Ok(change) => rows.push(money_row("Change in cash", &change)),
        Err(_) => rows.push(vec![DossierSegment {
            text: UNPROVED_CHANGE.to_owned(),
            tone: DossierTone::Crimson,
        }]),
    }
    rows.push(vec![DossierSegment {
        text: SPENDABLE_BASIS.to_owned(),
        tone: DossierTone::Dim,
    }]);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wiki::card::{ClassReading, OrganizerKnowledge};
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

    fn summary(opening_cash: i128, closing_cash: i128) -> SiteStatementSummary {
        SiteStatementSummary {
            site_id: SiteId::from_bytes([4; 32]),
            opening: balance(opening_cash),
            closing: balance(closing_cash),
            income: IncomeReceipt {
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
            },
            change_in_equity: money(0),
            cash_flow: SiteCashFlowTotals {
                operating: money(7_500_000),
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
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
        }
    }

    fn row_text(row: &[DossierSegment]) -> String {
        row.iter().map(|segment| segment.text.as_str()).collect()
    }

    #[test]
    fn cash_rows_carry_the_published_categories_and_the_checked_change() {
        let rows = compose(&summary(1_000_000, 2_000_000));
        assert_eq!(rows.len(), 6);
        assert_eq!(row_text(&rows[0]), "Operating  $7.50");
        assert_eq!(row_text(&rows[1]), "Investing  $0.00");
        assert_eq!(row_text(&rows[2]), "Financing  $0.00");
        assert_eq!(row_text(&rows[3]), "Reserve reclassification  $0.00");
        assert_eq!(row_text(&rows[4]), "Change in cash  $1.00");
        assert_eq!(row_text(&rows[5]), SPENDABLE_BASIS);
    }

    #[test]
    fn an_underivable_change_reports_the_fault_instead_of_a_value() {
        let mut statement = summary(0, 0);
        statement.opening.cash = money(i128::MAX);
        statement.closing.cash = money(i128::MIN);
        let rows = compose(&statement);
        assert!(rows
            .iter()
            .map(|row| row_text(row))
            .any(|text| text == UNPROVED_CHANGE));
    }

    #[test]
    fn render_reports_a_missing_binding_before_any_read() {
        let request = CardRequest {
            workplace_site: None,
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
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
}
