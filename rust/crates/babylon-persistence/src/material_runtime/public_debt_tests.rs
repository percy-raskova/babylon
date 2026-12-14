//! Public debt in the game's own capture (ADR362 R7, R9): the force's payroll is a row of its own, beside the
//! payroll site's reduced grant, and Wayne's account borrows from Wayne's businesses alone.

use babylon_kernel::economic_identity::EconomicFunction;
use babylon_material_circuit::{AccountId, PublicAccountId, PublicTransferTreatment, SiteId};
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
    assert_eq!(terms.borrowers.len(), 1);
    assert_eq!(terms.borrowers[0].account, public);
    let lenders = &terms.borrowers[0].lenders;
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
