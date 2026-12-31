//! The view says of each group what the class layer's memory holds of it, and a save's stored form says nothing.

use super::{CameOver, Remembered};
use crate::observer_reader::came_over;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use babylon_tick::material_world::{
    ClassHoursRegister, GroupMemory, MaterialWorldRegister, WorkplaceMemory, PERSON,
};
use std::collections::BTreeMap;

fn home(id: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([id; 32])
}

fn remembers(kept: &[u64], looking_down: u64) -> GroupMemory {
    GroupMemory {
        paid: vec![1],
        looking_down,
        turned: 9,
        kept: kept.to_vec(),
    }
}

fn talked(won: &[(u8, u64)]) -> WorkplaceMemory {
    WorkplaceMemory {
        met: vec![1],
        won: won.iter().map(|(id, parts)| (home(*id), *parts)).collect(),
    }
}

#[test]
fn each_group_has_what_reached_its_people() {
    let memory = ClassHoursRegister {
        // A program that carries 40 people and then 25 may carry the same ones, so it reached 40.
        groups: BTreeMap::from([
            (home(1), remembers(&[40, 0, 25], 3)),
            (home(2), remembers(&[], 0)),
        ]),
        // Where nations are counted, the group's people are all of theirs.
        nations: BTreeMap::from([(home(3), vec![remembers(&[5], 1), remembers(&[7], 0)])]),
        // Somebody who came over at two workplaces in halves is one person.
        workplaces: BTreeMap::from([
            (SiteId::from_bytes([1; 32]), talked(&[(1, PERSON * 3 / 2)])),
            (
                SiteId::from_bytes([2; 32]),
                talked(&[(1, PERSON / 2), (4, PERSON)]),
            ),
        ]),
        ..ClassHoursRegister::default()
    };
    let row = |kept, met, looking_down| CameOver {
        kept,
        met,
        looking_down,
    };
    let groups = came_over::of(&memory);
    let expected = BTreeMap::from([
        (home(1), row(40, 2, 3)),
        (home(3), row(12, 0, 1)),
        (home(4), row(0, 1, 0)),
    ]);
    assert_eq!(groups, expected);
    let kept = serde_json::to_vec(&Remembered::from(&groups)).expect("written");
    let saved: Remembered = serde_json::from_slice(&kept).expect("read");
    assert_eq!(saved.groups(), Some(expected));
}

#[test]
fn only_a_turn_that_still_remembers_can_say_it() {
    let (catalog, opening, close) = crate::test_support::ledger_world();
    assert_eq!(came_over::read(&opening), Some(BTreeMap::new()));
    let said = came_over::read(&close).expect("the close remembers");
    let expected = CameOver {
        kept: 4,
        met: 0,
        looking_down: 3,
    };
    assert_eq!(said, BTreeMap::from([(home(7), expected)]));
    let stored = close.stored_form().expect("the form a save keeps");
    let stored = stored.into_owned();
    let stored = MaterialWorldRegister::decode_stored_form(&catalog, stored, close.digest(), None)
        .expect("it opens");
    assert_eq!(came_over::read(&stored), None);
}
