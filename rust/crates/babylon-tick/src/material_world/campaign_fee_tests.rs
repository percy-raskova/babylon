//! The filing fee moves as an organization payment (ADR364; elections and government design B.6,
//! F.3 step 3): the period's filing owes the fee from the organization's own account to the
//! county's, and the weighing of that close writes it among the next period's orders with the
//! period's bail. No cash purpose is added: it is the organization's payment bail already is.

use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, OrganizationAccountId, OrganizationPaymentOrder, PublicAccountId,
};
use babylon_practice_contract::{
    OrganizationMemberId, OrganizerCampaignPayment, OrganizerChoice, OrganizerConfig,
    OrganizerElectionCycle, OrganizerElectionTerms, OrganizerPeriodJournal,
    OrganizerPeriodJournalEntries, Road, MICHIGAN_COUNTY_FILING_FEE_MICROS,
};

use super::campaign_fee;
use super::county_review_tests;
use super::doctrine_purchase;
use super::pay_fight_tests;
use super::MaterialWorldError;

/// The fixture organization's own account.
const ACCOUNT: [u8; 32] = [96; 32];

fn campaigning() -> OrganizerConfig {
    let (config, _) = pay_fight_tests::funded_organizer();
    campaigning_with(config)
}

/// `config` with Wayne's election terms and the first election of the game, without parties.
pub(super) fn campaigning_with(mut config: OrganizerConfig) -> OrganizerConfig {
    config.election = Some(OrganizerElectionTerms {
        county_geoid: "26163".to_owned(),
        seats: 15,
        home_seat: 3,
        canvass_cell: 0x0872_8308_28ff_ffff,
        filing_fee_micros: MICHIGAN_COUNTY_FILING_FEE_MICROS,
        parties: None,
        cycles: vec![OrganizerElectionCycle {
            election_year: 2028,
            filing_closes: 44,
            qualifying_closes: 47,
            count: 51,
            seated: 53,
        }],
    });
    config
}

fn filed(period: u64, payer: [u8; 32]) -> OrganizerPeriodJournal {
    let mut entries = OrganizerPeriodJournalEntries::new(period);
    entries.campaign_payment = Some(OrganizerCampaignPayment {
        receipt_id: [5; 32],
        payer_account_id: payer,
        seat: 3,
        amount_micros: MICHIGAN_COUNTY_FILING_FEE_MICROS,
    });
    OrganizerPeriodJournal {
        periods: vec![entries],
    }
}

fn county_account() -> AccountId {
    AccountId::Public(PublicAccountId::from_bytes(
        county_review_tests::config(1).public_account_id,
    ))
}

#[test]
fn a_filing_fee_is_one_payment_from_the_organizations_account_to_the_countys() {
    let config = campaigning();
    let county = county_review_tests::config(1);
    assert_eq!(
        campaign_fee::payee(&config, Some(&county)),
        Some(county_account())
    );
    let fee = OrganizationPaymentOrder {
        organization: OrganizationAccountId::from_bytes(ACCOUNT),
        payee: county_account(),
        amount: Currency::from_micro_units(MICHIGAN_COUNTY_FILING_FEE_MICROS),
    };
    let journal = filed(6, ACCOUNT);
    assert_eq!(
        campaign_fee::order(Some(&config), Some(&journal), Some(&county), 6),
        Ok(Some(fee))
    );
    assert_eq!(
        campaign_fee::order(Some(&config), Some(&journal), Some(&county), 7),
        Ok(None),
        "a fee is ordered by the weighing of its own close"
    );
    assert_eq!(
        campaign_fee::order(
            Some(&config),
            Some(&OrganizerPeriodJournal::empty()),
            Some(&county),
            6
        ),
        Ok(None)
    );
    // Bail and the fee both pay the county: one row of their exact sum.
    let bail = OrganizationPaymentOrder {
        amount: Currency::from_micro_units(7),
        ..fee
    };
    assert_eq!(
        doctrine_purchase::merged([bail, fee]).expect("small sums"),
        vec![OrganizationPaymentOrder {
            organization: OrganizationAccountId::from_bytes(ACCOUNT),
            payee: county_account(),
            amount: Currency::from_micro_units(MICHIGAN_COUNTY_FILING_FEE_MICROS + 7),
        }]
    );
}

#[test]
fn a_fee_the_world_cannot_carry_is_refused() {
    let config = campaigning();
    let county = county_review_tests::config(1);
    assert_eq!(
        campaign_fee::order(Some(&config), Some(&filed(6, [1; 32])), Some(&county), 6),
        Err(MaterialWorldError::Wire),
        "only the organization's own account pays"
    );
    assert_eq!(
        campaign_fee::order(Some(&config), Some(&filed(6, ACCOUNT)), None, 6),
        Err(MaterialWorldError::Wire),
        "a world without the county's account cannot carry a fee"
    );
    let mut elsewhere = county.clone();
    elsewhere.county = *b"26125";
    assert_eq!(campaign_fee::payee(&config, Some(&elsewhere)), None);
    let mut without = config.clone();
    without.election = None;
    assert_eq!(campaign_fee::payee(&without, Some(&county)), None);
}

/// A filing spends from the organization's account only where the county's account can take the
/// fee; every other act reads the doctrine's figure.
#[test]
fn only_a_filing_reads_the_fees_funds() {
    let member = OrganizationMemberId::derive(101, [21; 32]);
    assert!(campaign_fee::pays_fee(OrganizerChoice::FileCandidacy {
        seat: 3,
        member,
        road: Road::WithoutAffiliation,
    }));
    assert!(!campaign_fee::pays_fee(OrganizerChoice::Canvass {
        site: 0x0872_8308_28ff_ffff
    }));
    assert!(!campaign_fee::pays_fee(OrganizerChoice::DeclareDoctrine {
        node: [1; 32]
    }));
}
