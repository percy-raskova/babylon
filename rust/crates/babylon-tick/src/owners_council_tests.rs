use super::{Council, ForcePay};
use babylon_graph::substrate::NodeId;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use std::collections::{BTreeMap, BTreeSet};

fn account(n: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([n; 32])
}

fn council(set_aside_bps: u64) -> Council {
    Council {
        node: NodeId(1),
        set_aside_bps,
        step_bps: 100,
        most_bps: 1_000,
        since: 0,
        owners: BTreeSet::from([account(1), account(2), account(4)]),
    }
}

/// R1.3 of ADR367: the council is the owners among the oppressed nations' people, and nobody else of those nations.
#[test]
fn the_contracts_come_out_of_the_force_s_pay_and_go_to_the_oppressed_nations_owners() {
    let force = ForcePay {
        site: SiteId::from_bytes([7; 32]),
        micros: 1_000_000,
        hours: 160,
    };
    // The third account owns nothing, and nobody of an oppressed nation lives in the fourth.
    let oppressed = BTreeMap::from([
        (account(1), 30),
        (account(2), 10),
        (account(3), 500),
        (account(4), 0),
    ]);
    let claim = council(250)
        .contracts(&oppressed, force)
        .expect("in range")
        .expect("something is set aside");
    assert_eq!(claim.site, force.site);
    assert_eq!(claim.asked.micro_units(), 25_000);
    assert_eq!(claim.to, [(account(1), 30), (account(2), 10)]);
    for (aside, people) in [(0, oppressed), (250, BTreeMap::from([(account(3), 500)]))] {
        assert_eq!(council(aside).contracts(&people, force), Ok(None));
    }
}
