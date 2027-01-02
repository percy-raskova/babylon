use super::{self as nations, Body, Member};
use crate::nation_homes::NationHomes;
use crate::nation_jail::NationJail;
use crate::nation_work::{NationChances, WorkBook, Workers};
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
        lumpen: 0,
        homes: NationHomes::default(),
        jail: NationJail::default(),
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
/// neither taken from nor paid. The relief of a group whose people look for work is theirs, not everyone's.
#[test]
fn the_program_takes_from_each_person_once_and_never_pays_the_unnamed() {
    let bodies = [
        body(0, (false, true), vec![member(1, 30, 0), member(2, 80, 0)]),
        body(1, (true, false), vec![member(1, 60, 0), member(2, 15, 0)]),
        // Five of these are counted in the nation above too.
        body(2, (true, false), vec![member(1, 11, 5), member(2, 0, 0)]),
        body(3, (false, false), vec![member(1, 4, 0), member(2, 5, 0)]),
    ];
    let rows = |remembered: Option<&WorkBook>| -> Vec<_> {
        nations::claims(&bodies, &nations::relief(&bodies, remembered), 1_000)
            .expect("the claims")
            .iter()
            .map(|row| (row.persons, row.on_relief, row.taken_from, row.paid_to))
            .collect()
    };
    assert_eq!(rows(None), [(100, 100, 66, 30), (100, 100, 15, 80)]);
    // Ten of the first group look for work, seven of the first oppressed nation with a record or without and one of the
    // second. Nobody of the second group does, so its relief is for all of its people.
    let looking = |clean: u64, record: u64| {
        [clean, record].map(|people| Workers {
            at_work: 9,
            looking: vec![0, people],
        })
    };
    let book = WorkBook::from([
        (
            FinalDemandPrincipalId::from_bytes([1; 32]),
            vec![looking(1, 0), looking(4, 3), looking(0, 1), looking(1, 0)],
        ),
        (
            FinalDemandPrincipalId::from_bytes([2; 32]),
            vec![Default::default(); 4],
        ),
    ]);
    assert_eq!(rows(Some(&book)), [(100, 10, 8, 30), (100, 100, 15, 80)]);
    assert_eq!(
        nations::claims(&bodies, &nations::relief(&bodies, None), 0),
        Ok(vec![]),
        "nothing while it takes nothing"
    );
}
