use super::grant_returns::{self, Totals};
use super::{PublicBudgetReceipt, PublicTransferTreatment};
use crate::{AccountId, PublicAccountId};
use babylon_kernel::geography::CountyGeoid;
use std::collections::BTreeMap;

fn id(n: u8) -> PublicAccountId {
    PublicAccountId::from_bytes([n; 32])
}
fn place(s: &str) -> CountyGeoid {
    CountyGeoid::try_from(s).expect("county")
}

#[test]
fn divide_between_counties_before_splitting_a_county_into_budget_parts() {
    let mut rows = vec![];
    // Two people in each county. The lower county code wins the odd micro-unit.
    // The other county's single unit then goes to its first account.
    let places = BTreeMap::from([
        (place("26163"), Totals::from([(id(1), 1), (id(2), 1)])),
        (place("26125"), Totals::from([(id(3), 2)])),
    ]);
    grant_returns::distribute(8, Totals::from([(id(4), 3)]), &places, &mut rows)
        .expect("settlement");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].recipient, AccountId::Public(id(1)));
    assert_eq!(rows[0].paid.micro_units(), 1);
    assert_eq!(rows[1].recipient, AccountId::Public(id(3)));
    assert_eq!(rows[1].paid.micro_units(), 2);
    for row in rows {
        assert_eq!(row.period, 8);
        assert_eq!(row.public_account, id(4));
        assert_eq!(row.treatment, PublicTransferTreatment::StateGrantReturn);
        row.validate().expect("balanced payment");
    }
}

#[test]
fn offset_the_local_share_before_posting_any_transfers() {
    let places = BTreeMap::from([(place("26163"), Totals::from([(id(0), 3), (id(1), 1)]))]);
    let mut rows = vec![];
    grant_returns::distribute(
        2,
        Totals::from([(id(0), 6), (id(1), 2)]),
        &places,
        &mut rows,
    )
    .expect("retained");
    assert_eq!(rows, [] as [PublicBudgetReceipt; 0]);
    grant_returns::distribute(
        2,
        Totals::from([(id(0), 1), (id(1), 7)]),
        &places,
        &mut rows,
    )
    .expect("netted");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].public_account, id(1));
    assert_eq!(rows[0].recipient, AccountId::Public(id(0)));
    assert_eq!(rows[0].paid.micro_units(), 5);
}

#[test]
fn several_payers_share_two_recipients_without_duplicate_pairs() {
    let places = BTreeMap::from([(place("26163"), Totals::from([(id(0), 4), (id(1), 5)]))]);
    let mut rows = vec![];
    grant_returns::distribute(
        6,
        Totals::from([(id(2), 3), (id(3), 6)]),
        &places,
        &mut rows,
    )
    .expect("settlement");
    let payments = rows
        .iter()
        .map(|r| (r.public_account, r.recipient, r.paid.micro_units()))
        .collect::<Vec<_>>();
    assert_eq!(
        payments,
        vec![
            (id(2), AccountId::Public(id(0)), 3),
            (id(3), AccountId::Public(id(0)), 1),
            (id(3), AccountId::Public(id(1)), 5),
        ]
    );
}

#[test]
fn a_nonempty_pool_without_residents_fails_closed() {
    let mut rows = vec![];
    assert!(
        grant_returns::distribute(3, Totals::from([(id(0), 1)]), &BTreeMap::new(), &mut rows)
            .is_err()
    );
    assert_eq!(rows, [] as [PublicBudgetReceipt; 0]);
}
