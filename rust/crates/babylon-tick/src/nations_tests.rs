use super::{self as nations, Body, Member};
use crate::nation_work::NationChances;
use babylon_graph::substrate::{HyperedgeId, NodeId};
use babylon_material_circuit::FinalDemandPrincipalId;

fn member(group: u8, persons: u64, also: u64) -> Member {
    Member {
        household: NodeId(group.into()),
        principal: FinalDemandPrincipalId::from_bytes([group; 32]),
        persons,
        also,
        against: 0,
        taken: 0,
        paid: 0,
        work: [0; 5],
    }
}

fn body(at: u8, (oppressed, settler): (bool, bool), members: Vec<Member>) -> Body {
    Body {
        node: NodeId(u64::from(at) + 100),
        hyperedge: HyperedgeId(at.into()),
        county: 26_163,
        oppressed,
        settler,
        chances: NationChances::default(),
        members,
    }
}

/// Two groups of 100 persons. A person counted in two nations is taken from once, and one of no named nation is
/// neither taken from nor paid.
#[test]
fn the_program_takes_from_each_person_once_and_never_pays_the_unnamed() {
    let bodies = [
        body(0, (false, true), vec![member(1, 30, 0), member(2, 80, 0)]),
        body(1, (true, false), vec![member(1, 60, 0), member(2, 15, 0)]),
        // Five of these are counted in the nation above too.
        body(2, (true, false), vec![member(1, 11, 5), member(2, 0, 0)]),
        body(3, (false, false), vec![member(1, 4, 0), member(2, 5, 0)]),
    ];
    let rows: Vec<_> = nations::claims(&bodies, 1_000)
        .expect("the claims")
        .iter()
        .map(|row| (row.persons, row.taken_from, row.paid_to, row.cut_bps))
        .collect();
    assert_eq!(rows, [(100, 66, 30, 1_000), (100, 15, 80, 1_000)]);
    assert_eq!(
        nations::claims(&bodies, 0),
        Ok(vec![]),
        "nothing while it takes nothing"
    );
}
