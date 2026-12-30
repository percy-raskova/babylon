//! What the class layer remembers, in the register (PER-412, ADR425): the frame read back the same, its refusals, and
//! a world that carries it through a close on the hand-built paid world `agency_control`.

use super::class_hours::{self, CLASS_HOURS_FRAME_DOMAIN};
use super::tests::agency_control;
use super::{
    ClassHoursError, ClassHoursReference, ClassHoursRegister, GroupMemory, MaterialWorldError,
    MaterialWorldRegister, WorkplaceMemory, CLASS_HOURS_REFERENCE_DOMAIN, REMEMBERED_PERIODS,
    YEAR_PERIODS,
};
use crate::nation_work::{WorkBook, Workers};
use babylon_kernel::content_digest;
use babylon_material_circuit::{
    FinalDemandPrincipalId, MaterialCatalog, MaterialCircuitState, SiteId,
};
use std::collections::BTreeMap;

const REGISTER_V7: &[u8] = b"babylon.material-world-register.v7\0";
const REGISTER_CLASS_HOURS: &[u8] = b"babylon.material-world-register.ch\0";

fn home(id: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([id; 32])
}

/// Two groups, one of which lost ground, and a workplace where some were met and came over.
fn remembered() -> ClassHoursRegister {
    ClassHoursRegister {
        groups: BTreeMap::from([
            (
                home(1),
                GroupMemory {
                    paid: vec![7, 0, 9],
                    looking_down: 3,
                    turned: 4,
                    kept: vec![5, 0, 2],
                },
            ),
            (
                home(2),
                GroupMemory {
                    paid: vec![0; REMEMBERED_PERIODS],
                    ..GroupMemory::default()
                },
            ),
        ]),
        workplaces: BTreeMap::from([(
            SiteId::from_bytes([5; 32]),
            WorkplaceMemory {
                met: vec![12, 0, 1],
                won: BTreeMap::from([(home(1), 15_000)]),
            },
        )]),
        work: WorkBook::new(),
        nations: BTreeMap::new(),
    }
}

/// The same where nations are counted: one group's people of two nations, some with a prison record.
fn with_nations() -> ClassHoursRegister {
    let part = |at_work, looking: &[u64]| Workers {
        at_work,
        looking: looking.to_vec(),
    };
    let year = vec![1; YEAR_PERIODS];
    ClassHoursRegister {
        work: BTreeMap::from([(
            home(1),
            vec![
                [part(40, &[3, 0, 2]), part(5, &[])],
                [part(0, &year), part(0, &[])],
            ],
        )]),
        nations: BTreeMap::from([(
            home(1),
            vec![
                GroupMemory {
                    paid: vec![100, 90],
                    looking_down: 4,
                    turned: 9,
                    kept: vec![6],
                },
                GroupMemory {
                    paid: vec![70],
                    ..GroupMemory::default()
                },
            ],
        )]),
        ..remembered()
    }
}

fn opening() -> (MaterialCatalog, MaterialCircuitState, ClassHoursRegister) {
    let (catalog, state) = agency_control::opening_with_cash(0, 10_000_000_000);
    (catalog, state, remembered())
}

#[test]
fn the_frame_reads_back_the_same() {
    for memory in [ClassHoursRegister::default(), remembered(), with_nations()] {
        let bytes = class_hours::encode(&memory).expect("the memory encodes");
        assert!(bytes.starts_with(CLASS_HOURS_FRAME_DOMAIN));
        assert_eq!(class_hours::decode(&bytes), Ok(memory));
    }
}

#[test]
fn a_memory_that_no_period_leaves_is_refused() {
    let refused = Err(MaterialWorldError::ClassHours(ClassHoursError::Memory));
    let spoil = |change: fn(&mut ClassHoursRegister)| {
        let mut memory = remembered();
        change(&mut memory);
        class_hours::encode(&memory)
    };
    let group = |memory: &mut ClassHoursRegister, paid: Vec<u64>| {
        memory.groups.entry(home(1)).or_default().paid = paid;
    };
    assert_eq!(
        spoil(|memory| memory.groups.entry(home(3)).or_default().turned = 1),
        refused
    );
    let mut long = remembered();
    group(&mut long, vec![1; REMEMBERED_PERIODS + 1]);
    assert_eq!(class_hours::encode(&long), refused);
    let place = |change: fn(&mut WorkplaceMemory)| {
        let mut memory = remembered();
        memory.workplaces.values_mut().for_each(change);
        class_hours::encode(&memory)
    };
    assert_eq!(
        place(|place| place.met = vec![1; YEAR_PERIODS + 1]),
        refused
    );
    assert_eq!(place(|place| place.met = vec![0, 1]), refused);
    assert_eq!(
        place(|place| place.won = BTreeMap::from([(home(1), 0)])),
        refused
    );
    assert_eq!(place(|place| *place = WorkplaceMemory::default()), refused);
}

#[test]
fn the_frame_refuses_truncated_trailing_and_miscounted_bytes() {
    let bytes = class_hours::encode(&remembered()).expect("the memory encodes");
    let wire = Err(MaterialWorldError::Wire);
    assert_eq!(class_hours::decode(&bytes[..bytes.len() - 1]), wire);
    assert_eq!(class_hours::decode(&[&bytes[..], &[0]].concat()), wire);
    let count = CLASS_HOURS_FRAME_DOMAIN.len();
    let mut miscounted = bytes.clone();
    miscounted[count..count + 8].copy_from_slice(&u64::MAX.to_be_bytes());
    assert_eq!(class_hours::decode(&miscounted), wire);
    let mut domain = bytes;
    domain[0] ^= 1;
    assert_eq!(class_hours::decode(&domain), wire);
}

#[test]
fn a_world_that_remembers_is_version_eleven_and_carries_it_through_a_close() {
    let (catalog, state, memory) = opening();
    let plain = MaterialWorldRegister::try_new(&catalog, 0, state).expect("the paid world opens");
    assert!(plain.canonical_bytes().starts_with(REGISTER_V7));
    let world = plain
        .clone()
        .with_class_hours(&catalog, memory.clone(), None)
        .expect("the memory fits");
    assert!(world.canonical_bytes().starts_with(REGISTER_CLASS_HOURS));
    let read = MaterialWorldRegister::decode_external(&catalog, world.canonical_bytes().to_vec())
        .expect("the opening reads back");
    assert_eq!(read, world);
    let plain_next = plain.prepare_next(&catalog).expect("the plain close");
    assert!(plain_next.register().class_hours().is_none());
    let next = world.prepare_next(&catalog).expect("the close");
    assert_eq!(next.register().class_hours(), Some(&memory));
    assert_eq!(
        next.register().state(),
        plain_next.register().state(),
        "what the classes remember changes nothing of the world"
    );
}

/// The stored form of a world with the memory (PER-412) is its canonical bytes with the memory's frame
/// replaced by the frame's length and SHA-256; it reads back as the same world without the memory, under the
/// canonical register's digest, and can be read but not followed or bound again.
#[test]
fn the_stored_form_names_the_memory_by_its_length_and_digest() {
    let (catalog, state, memory) = opening();
    let world = MaterialWorldRegister::try_new(&catalog, 0, state)
        .expect("the paid world opens")
        .with_class_hours(&catalog, memory, None)
        .expect("the opening memory fits")
        .prepare_next(&catalog)
        .expect("the close")
        .register()
        .clone();
    let canonical = world.canonical_bytes();
    let frame = class_hours::encode(world.class_hours().expect("the close carries the memory"))
        .expect("the memory encodes");
    let framed = frame.len() + 8;
    let start = canonical.len() - framed;
    assert_eq!(&canonical[start + 8..], frame.as_slice());
    let reference = ClassHoursReference {
        framed_length: u64::try_from(framed).expect("a small frame"),
        sha256: content_digest::sha256_of(&canonical[start..]),
    };
    assert_eq!(world.class_hours_framed(), Ok(Some(reference)));
    assert!(world.class_hours_kept());

    let stored = world
        .stored_form()
        .expect("the world has a stored form")
        .into_owned();
    let body = reference.body();
    assert_eq!(&stored[..start], &canonical[..start]);
    assert_eq!(
        &stored[start..],
        [&(body.len() as u64).to_be_bytes()[..], &body]
            .concat()
            .as_slice()
    );
    assert!(body.starts_with(CLASS_HOURS_REFERENCE_DOMAIN));

    let read =
        MaterialWorldRegister::decode_stored_form(&catalog, stored.clone(), world.digest(), None)
            .expect("the stored form reads back");
    assert_eq!(read.state(), world.state());
    assert_eq!(read.completed_tick(), world.completed_tick());
    assert_eq!(
        read.digest(),
        world.digest(),
        "the canonical digest is carried"
    );
    assert_eq!(read.class_hours(), None);
    assert!(!read.class_hours_kept());
    assert_eq!(read.class_hours_framed(), Ok(Some(reference)));
    assert_eq!(read.canonical_bytes(), stored.as_slice());
    assert_eq!(
        read.stored_form().expect("its own stored form").as_ref(),
        stored.as_slice()
    );
    let not_kept = Err(MaterialWorldError::ClassHours(ClassHoursError::NotKept));
    assert_eq!(read.prepare_next(&catalog).map(|_| ()), not_kept);
    assert_eq!(
        read.clone()
            .with_pay_fight(&catalog, super::PayFightRegister::opening(), None)
            .map(|_| ()),
        not_kept
    );
    // Each reader admits only its own form.
    assert_eq!(
        MaterialWorldRegister::decode_external(&catalog, stored).map(|_| ()),
        Err(MaterialWorldError::Wire)
    );
    assert_eq!(
        MaterialWorldRegister::decode_stored_form(
            &catalog,
            canonical.to_vec(),
            world.digest(),
            None
        )
        .map(|_| ()),
        Err(MaterialWorldError::Wire)
    );
}

/// A world without the memory is its own stored form: it reads back from it under its own digest only.
#[test]
fn a_world_without_the_memory_is_its_own_stored_form() {
    let (catalog, state, _) = opening();
    let world = MaterialWorldRegister::try_new(&catalog, 0, state).expect("the paid world opens");
    assert_eq!(world.class_hours_framed(), Ok(None));
    assert!(matches!(
        world.stored_form(),
        Ok(std::borrow::Cow::Borrowed(bytes)) if bytes == world.canonical_bytes()
    ));
    let read = MaterialWorldRegister::decode_stored_form(
        &catalog,
        world.canonical_bytes().to_vec(),
        world.digest(),
        None,
    )
    .expect("the world reads back from its stored form");
    assert_eq!(read, world);
    assert!(MaterialWorldRegister::decode_stored_form(
        &catalog,
        world.canonical_bytes().to_vec(),
        [7; 32],
        None
    )
    .is_err());
}
