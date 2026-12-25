//! Public debt in the game's own capture (ADR362 R7, R9): the force's payroll is a row of its own, beside the
//! payroll site's reduced grant, and Wayne's account borrows from Wayne's businesses alone.

use babylon_kernel::economic_identity::EconomicFunction;
use babylon_material_circuit::{
    AccountId, PublicAccountId, PublicDebtTerms, PublicTransferTreatment, SiteId,
};
use uuid::Uuid;

use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;

#[test]
fn the_game_splits_the_force_s_payroll_and_names_wayne_s_lenders() {
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1214_deb7)),
    )
    .expect("the game captures");
    let pd = captured.city_pd_config().expect("the game has City PD");
    let opening = captured.opening();
    let public = PublicAccountId::from_bytes(pd.public_account_id);
    let site = AccountId::Site(SiteId::from_bytes(pd.payroll_site_account_id));
    let rows: Vec<_> = opening
        .institutions
        .public_allocations
        .iter()
        .filter(|row| row.public_account == public && row.recipient == site)
        .collect();
    let payroll: Vec<_> = rows
        .iter()
        .filter(|row| row.treatment == PublicTransferTreatment::AgencyPayroll)
        .collect();
    assert_eq!(payroll.len(), 1, "one payroll row");
    assert_eq!(
        payroll[0].amount_per_period.micro_units(),
        pd.payroll_micros
    );
    assert_eq!(payroll[0].priority, 0, "the force is a first-class claim");
    let terms = opening
        .market_clearing
        .as_ref()
        .and_then(|policy| policy.public_debt.as_ref())
        .expect("the game turns public debt on");
    assert_eq!(
        (
            terms.base_rate_bps,
            terms.step_bps,
            terms.highest_rate_bps,
            terms.bound_periods
        ),
        (359, 200, 1_800, 2)
    );
    let lenders = lenders_of(terms, public);
    assert_ne!(lenders.len(), 0, "Wayne has businesses that lend");
    let wayne = "county:26163".parse().expect("a county");
    for lender in lenders {
        let seed = opening
            .sites
            .iter()
            .find(|seed| seed.site_id == *lender)
            .expect("a lender is a site of the opening");
        assert_eq!(seed.location, wayne);
        assert_ne!(seed.function, EconomicFunction::PublicProvisioning);
    }
}

/// The businesses that lend to `account`.
fn lenders_of(terms: &PublicDebtTerms, account: PublicAccountId) -> &[SiteId] {
    &terms
        .borrowers
        .iter()
        .find(|row| row.account == account)
        .expect("Wayne keeps a book")
        .lenders
}

/// Wayne's governmental general obligation bonds at 30 September 2024 (ADR362 R9 as amended, Observed): the
/// county's FY2024 Annual Comprehensive Financial Report, MD&A, $534,040 thousand.
const WAYNE_OPENING_DEBT_MICROS: i128 = 534_040_000_000_000;

#[test]
fn wayne_opens_owing_its_bonds_to_its_businesses_in_proportion_to_their_idle_cash() {
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1214_deb8)),
    )
    .expect("the game captures");
    let pd = captured.city_pd_config().expect("the game has City PD");
    let opening = captured.opening();
    let public = PublicAccountId::from_bytes(pd.public_account_id);
    let terms = opening
        .market_clearing
        .as_ref()
        .and_then(|policy| policy.public_debt.as_ref())
        .expect("the game turns public debt on");
    assert_eq!(terms.opening_debt.micro_units(), WAYNE_OPENING_DEBT_MICROS);
    let books = &opening.institutions.debt_books;
    assert_eq!(books.len(), 1, "Wayne alone opens owing");
    let book = &books[0];
    assert_eq!(book.account, public);
    let lenders = lenders_of(terms, public);
    let idle: Vec<i128> = lenders
        .iter()
        .map(|lender| {
            let cash = opening
                .sites
                .iter()
                .find(|seed| seed.site_id == *lender)
                .map_or(0, |seed| seed.opening_cash.micro_units());
            let floor =
                babylon_material_circuit::lending_floor(&opening.policies.replenishment, *lender)
                    .micro_units();
            (cash - floor).max(0)
        })
        .collect();
    let total: i128 = idle.iter().sum();
    let owed: i128 = book.claims.iter().map(|c| c.principal.micro_units()).sum();
    assert_eq!(
        owed, WAYNE_OPENING_DEBT_MICROS,
        "the claims add to the debt exactly"
    );
    for claim in &book.claims {
        let at = lenders
            .iter()
            .position(|lender| *lender == claim.holder)
            .expect("a holder is a lender");
        let floor = idle[at] * WAYNE_OPENING_DEBT_MICROS / total;
        assert!(
            claim.principal.micro_units() - floor <= 1,
            "in proportion to idle cash"
        );
        assert_eq!(claim.arrears.micro_units() + claim.due.micro_units(), 0);
    }
}
