//! Business income: what this workplace's site earned and spent.
//!
//! One card over `published_site_period`: the read must be the exact
//! committed observation the page shows. The rows keep the shipped income
//! discipline — sales, cost of goods sold and tax expense always, every
//! other statement line only when it carries money, capitalized costs and
//! equity movements as their own sections — and a zero line stays explicit
//! where the discipline publishes it.

use babylon_kernel::currency::Currency;
use babylon_persistence::site_financial_statements::SiteStatementSummary;
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "What did this business earn and spend in the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-income");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line when the period kept physical books only.
const PHYSICAL_BOOKS_ONLY: &str =
    "This period kept physical books only; no monetary income was published.";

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

/// One section header row.
fn section_row(title: &str) -> Vec<DossierSegment> {
    vec![DossierSegment {
        text: title.to_owned(),
        tone: DossierTone::Gold,
    }]
}

/// Pure composition: the published income lines in their shipped order.
#[must_use]
pub(crate) fn compose(statement: &SiteStatementSummary) -> Vec<Vec<DossierSegment>> {
    let income = &statement.income;
    let lines = &income.statement;
    let mut rows = vec![
        money_row("Sales", &lines.sales),
        money_row("Cost of goods sold", &lines.cost_of_goods_sold),
        money_row("Tax expense", &lines.tax_expense),
    ];
    for (label, value) in [
        ("Wage income", &lines.wage_income),
        ("Tax income", &lines.tax_income),
        ("Public transfers received", &lines.public_transfer_income),
        ("Distributions received", &lines.distribution_income),
        ("Debts written off by its makers", &lines.gift_income),
        ("Idle labor expense", &lines.idle_labor_expense),
        ("Handling expense", &lines.handling_expense),
        (
            "Maintenance labor expense",
            &lines.maintenance_labor_expense,
        ),
        (
            "Maintenance material expense",
            &lines.maintenance_material_expense,
        ),
        ("Freight loss expense", &lines.freight_loss_expense),
        ("Consumption expense", &lines.consumption_expense),
        ("Final demand outlay", &lines.final_demand_outlay),
        ("Unused service expense", &lines.unused_service_expense),
        ("Public transfers paid", &lines.public_transfer_expense),
        ("Unpaid bills written off", &lines.gift_expense),
        (
            "Agency observation labor expense",
            &lines.agency_observation_labor_expense,
        ),
    ] {
        if value.micro_units() != 0 {
            rows.push(money_row(label, value));
        }
    }
    rows.push(money_row("Net profit or loss", &income.net_income));
    let capitalized = [
        (
            "Production labor capitalized",
            &lines.productive_labor_capitalized,
        ),
        (
            "Installation labor capitalized",
            &lines.installation_labor_capitalized,
        ),
        (
            "Equipment wear capitalized",
            &lines.equipment_wear_capitalized,
        ),
    ];
    if capitalized
        .iter()
        .any(|(_, value)| value.micro_units() != 0)
    {
        rows.push(section_row("Capitalized costs"));
        rows.extend(
            capitalized
                .into_iter()
                .filter(|(_, value)| value.micro_units() != 0)
                .map(|(label, value)| money_row(label, value)),
        );
    }
    let equity = [
        (
            "Capital contributions received",
            &income.contributions_received,
        ),
        ("Distributions paid", &income.distributions_paid),
        ("Change in equity", &statement.change_in_equity),
    ];
    if equity.iter().any(|(_, value)| value.micro_units() != 0) {
        rows.push(section_row("Equity movements"));
        rows.extend(
            equity
                .into_iter()
                .filter(|(_, value)| value.micro_units() != 0)
                .map(|(label, value)| money_row(label, value)),
        );
    }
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

    fn summary() -> SiteStatementSummary {
        SiteStatementSummary {
            site_id: SiteId::from_bytes([4; 32]),
            opening: SiteBalanceSheet {
                cash: money(1_000_000),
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
            },
            closing: SiteBalanceSheet {
                cash: money(2_000_000),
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
            },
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
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
        }
    }

    fn row_text(row: &[DossierSegment]) -> String {
        row.iter().map(|segment| segment.text.as_str()).collect()
    }

    #[test]
    fn income_rows_keep_the_shipped_line_discipline() {
        let mut statement = summary();
        statement.income.statement.sales = money(10_000_000);
        statement.income.statement.cost_of_goods_sold = money(4_000_000);
        statement.income.statement.idle_labor_expense = money(500_000);
        statement.income.net_income = money(6_000_000);
        let texts: Vec<String> = compose(&statement)
            .iter()
            .map(|row| row_text(row))
            .collect();
        assert_eq!(texts[0], "Sales  $10.00");
        assert_eq!(texts[1], "Cost of goods sold  $4.00");
        assert_eq!(texts[2], "Tax expense  $0.00");
        assert!(texts.contains(&"Idle labor expense  $0.50".to_owned()));
        assert_eq!(
            texts.last().expect("the net line closes the card"),
            "Net profit or loss  $6.00"
        );
        assert!(
            !texts.iter().any(|row| row.starts_with("Wage income")),
            "zero lines are omitted where the discipline omits them"
        );
    }

    #[test]
    fn capitalized_and_equity_sections_appear_only_when_money_moves() {
        let statement = summary();
        assert!(!compose(&statement)
            .iter()
            .map(|row| row_text(row))
            .any(|text| text.starts_with("Capitalized costs")
                || text.starts_with("Equity movements")));

        let mut moving = summary();
        moving.income.statement.productive_labor_capitalized = money(2_000_000);
        moving.income.contributions_received = money(1_250_000);
        let texts: Vec<String> = compose(&moving).iter().map(|row| row_text(row)).collect();
        assert!(texts.contains(&"Capitalized costs".to_owned()));
        assert!(texts.contains(&"Production labor capitalized  $2.00".to_owned()));
        assert!(texts.contains(&"Equity movements".to_owned()));
        assert!(texts.contains(&"Capital contributions received  $1.25".to_owned()));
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
