//! The payment figures are a reading of the closed period's public rows.
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, FinalDemandPrincipalId, PublicAccountId, PublicBudgetReceipt,
    PublicTransferTreatment, SiteId,
};
use babylon_tick::material_world::MaterialWorldError;

fn payroll(county: PublicAccountId) -> PublicBudgetReceipt {
    PublicBudgetReceipt {
        period: 4,
        public_account: county,
        recipient: AccountId::Site(SiteId::from_bytes([3; 32])),
        treatment: PublicTransferTreatment::AgencyPayroll,
        priority: 0,
        requested: Currency::from_micro_units(40),
        paid: Currency::from_micro_units(30),
        unfunded: Currency::from_micro_units(10),
    }
}

#[test]
fn the_county_pays_a_workplace_and_households_once_each() {
    let county = PublicAccountId::from_bytes([1; 32]);
    let office = PublicAccountId::from_bytes([2; 32]);
    let grant = PublicBudgetReceipt {
        recipient: AccountId::Public(office),
        treatment: PublicTransferTreatment::CityOfficeGrant,
        ..payroll(county)
    };
    let local = PublicBudgetReceipt {
        treatment: PublicTransferTreatment::ProviderOperatingGrant,
        ..payroll(office)
    };
    let relief = PublicBudgetReceipt {
        recipient: AccountId::Household(FinalDemandPrincipalId::from_bytes([5; 32])),
        treatment: PublicTransferTreatment::HouseholdIncomeSupport,
        priority: 1,
        ..payroll(county)
    };
    let returned = PublicBudgetReceipt {
        recipient: AccountId::Public(PublicAccountId::from_bytes([7; 32])),
        treatment: PublicTransferTreatment::StateGrantReturn,
        priority: u32::MAX,
        paid: Currency::from_micro_units(40),
        unfunded: Currency::from_micro_units(0),
        ..payroll(county)
    };
    let rows = [grant, local, payroll(county), relief, returned];
    let sums = super::settled(county, 4, &rows).expect("the close");
    assert_eq!((sums.first_paid_micros, sums.first_cut_micros), (60, 20));
    assert_eq!((sums.force_asked_micros, sums.force_paid_micros), (40, 30));
    assert_eq!(sums.relief_paid_micros, 30);
    assert_eq!(
        super::settled(county, 3, &rows),
        Err(MaterialWorldError::PeriodMismatch)
    );
}

#[test]
fn the_ledger_refuses_an_overflow() {
    let county = PublicAccountId::from_bytes([1; 32]);
    let whole = Currency::from_micro_units(i128::MAX);
    let grant = PublicBudgetReceipt {
        requested: whole,
        paid: whole,
        unfunded: Currency::from_micro_units(0),
        treatment: PublicTransferTreatment::ProviderOperatingGrant,
        ..payroll(county)
    };
    assert_eq!(
        super::settled(county, 4, &[payroll(county), grant]),
        Err(MaterialWorldError::Arithmetic)
    );
}
