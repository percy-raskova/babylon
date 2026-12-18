//! The class layer's ledger in the register (PER-412): the windows' aging, the frame read back the same,
//! its refusals, and a world that carries the ledger through a close on the hand-built paid world
//! `agency_control`.

use super::class_hours::{self, CLASS_HOURS_FRAME_DOMAIN};
use super::tests::agency_control;
use super::{
    ClassHoursError, ClassHoursReference, ClassHoursRegister, MaterialWorldError,
    MaterialWorldRegister, WageSlice, WageWindow, WageWindows, CLASS_HOURS_REFERENCE_DOMAIN,
    WINDOW_PERIODS,
};
use crate::material_world;
use crate::profit_rate::RecipeHours;
use babylon_kernel::content_digest;
use babylon_material_circuit::{
    FinalDemandPrincipalId, MaterialCatalog, MaterialCircuitState, OrderId, OutboundOrderId,
};
use babylon_recorded_labor::{Claim, Mix, Purses};
use std::collections::BTreeMap;

const REGISTER_V7: &[u8] = b"babylon.material-world-register.v7\0";
const REGISTER_CLASS_HOURS: &[u8] = b"babylon.material-world-register.ch\0";

fn home(id: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([id; 32])
}

fn slice(back_work: u128, wages: u128) -> WageSlice {
    WageSlice { back_work, wages }
}

/// The windows after `periods`, each a map of the households' slices of that period.
fn aged(periods: &[&[(u8, WageSlice)]]) -> WageWindows {
    let mut windows = WageWindows::new();
    for period in periods {
        let slices = period.iter().map(|(id, s)| (home(*id), *s)).collect();
        windows = material_world::age_windows(&windows, &slices).expect("windows age");
    }
    windows
}

#[test]
fn a_window_keeps_the_last_thirteen_periods() {
    let mut periods: Vec<Vec<(u8, WageSlice)>> = Vec::new();
    for period in 1..=15_u128 {
        periods.push(vec![(1, slice(period, 10 * period))]);
    }
    let borrowed: Vec<&[(u8, WageSlice)]> = periods.iter().map(Vec::as_slice).collect();
    let windows = aged(&borrowed);
    let window = &windows[&home(1)];
    assert_eq!(window.slices().len(), WINDOW_PERIODS);
    assert_eq!(
        window.slices().first(),
        Some(&slice(3, 30)),
        "periods 1 and 2 have left the window"
    );
    assert_eq!(
        window.totals(),
        Ok(slice((3..=15).sum(), 10 * (3..=15).sum::<u128>()))
    );
}

#[test]
fn an_absent_household_ages_with_slices_of_nothing_and_is_dropped_when_nothing_is_left() {
    let first = [(1, slice(5, 7)), (2, slice(1, 0))];
    let mut periods: Vec<&[(u8, WageSlice)]> = vec![&first];
    let windows = aged(&periods);
    assert_eq!(windows.len(), 2);
    // Twelve periods of nothing: the first period still counts.
    periods.extend(std::iter::repeat_n(&[][..], WINDOW_PERIODS - 1));
    let windows = aged(&periods);
    assert_eq!(windows[&home(1)].slices().len(), WINDOW_PERIODS);
    assert_eq!(windows[&home(1)].totals(), Ok(slice(5, 7)));
    // The thirteenth: the window holds nothing, so it is dropped.
    periods.push(&[]);
    assert_eq!(aged(&periods), WageWindows::new());
}

#[test]
fn a_household_with_nothing_opens_no_window_and_a_window_starts_at_its_first_slice() {
    let windows = aged(&[&[(1, slice(0, 0))], &[(1, slice(0, 4)), (2, slice(0, 0))]]);
    assert_eq!(windows.len(), 1, "a slice of nothing opens no window");
    assert_eq!(windows[&home(1)].slices(), &[slice(0, 4)]);
    assert_eq!(
        WageWindow::try_new(vec![slice(0, 0), slice(1, 1)]),
        Err(ClassHoursError::Window),
        "a window does not open with nothing"
    );
    assert_eq!(WageWindow::try_new(vec![]), Err(ClassHoursError::Window));
    assert_eq!(
        WageWindow::try_new(vec![slice(1, 1); WINDOW_PERIODS + 1]),
        Err(ClassHoursError::Window)
    );
}

fn opening() -> (MaterialCatalog, MaterialCircuitState, ClassHoursRegister) {
    let (catalog, state) = agency_control::opening_with_cash(0, 10_000_000_000);
    let ledger = ClassHoursRegister::open(&catalog, &state).expect("the paid world's ledger opens");
    (catalog, state, ledger)
}

/// The opening ledger with money set aside for an order the state does not hold.
fn with_a_foreign_reserve() -> (MaterialCatalog, MaterialCircuitState, ClassHoursRegister) {
    let (catalog, state, ledger) = opening();
    let principal = *ledger
        .purses()
        .cash()
        .keys()
        .next()
        .expect("a household of the paid world holds a purse");
    let order = OutboundOrderId::LocalFinalDemand(OrderId::from_bytes([77; 32]));
    let reserves = BTreeMap::from([(order, (principal, Mix::of(Claim::Work, 1)))]);
    let ledger = ClassHoursRegister::from_parts(
        ledger.book().clone(),
        Purses::from_parts(ledger.purses().cash().clone(), reserves),
        WageWindows::new(),
    );
    (catalog, state, ledger)
}

#[test]
fn the_opening_ledger_values_the_stock_and_reads_back_the_same() {
    let (catalog, state, ledger) = opening();
    let recipes = RecipeHours::of_catalog(&catalog, &state).expect("λ solves");
    assert_eq!(
        Some(ledger.book()),
        recipes
            .opening_book(&catalog, &state)
            .ok()
            .map(|(book, _)| book)
            .as_ref(),
        "the opening stock is valued at its recipe hours"
    );
    assert!(
        !ledger.book().is_empty() && ledger.book().values().all(|row| row.basis.unknown_opening),
        "every opening position rests on the opening's estimate"
    );
    assert_eq!(ledger.purses(), &Purses::open(&state).expect("purses open"));
    assert!(ledger.windows().is_empty());
    let bytes = class_hours::encode(&ledger, &catalog, &state).expect("the ledger encodes");
    assert!(bytes.starts_with(CLASS_HOURS_FRAME_DOMAIN));
    let read = class_hours::decode(&bytes, &catalog, &state).expect("the frame reads back");
    assert_eq!(read, ledger);
    assert_eq!(
        class_hours::encode(&read, &catalog, &state).expect("encodes again"),
        bytes
    );
}

fn wire(
    ledger: &ClassHoursRegister,
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Vec<u8> {
    class_hours::encode(ledger, catalog, state).expect("the ledger encodes")
}

#[test]
fn the_frame_refuses_a_reserve_or_a_purse_the_state_does_not_hold() {
    let (catalog, state, ledger) = with_a_foreign_reserve();
    assert_eq!(
        class_hours::encode(&ledger, &catalog, &state),
        Err(MaterialWorldError::ClassHours(ClassHoursError::Purses)),
        "the purses are the households' money in the state"
    );
}

/// The opening ledger with windows, which the paid world's state admits.
fn windowed() -> (
    MaterialCatalog,
    MaterialCircuitState,
    ClassHoursRegister,
    Vec<u8>,
) {
    let (catalog, state, ledger) = opening();
    let windows = aged(&[&[(1, slice(3, 4))], &[(1, slice(0, 2)), (2, slice(9, 0))]]);
    let ledger =
        ClassHoursRegister::from_parts(ledger.book().clone(), ledger.purses().clone(), windows);
    let bytes = wire(&ledger, &catalog, &state);
    (catalog, state, ledger, bytes)
}

#[test]
fn a_ledger_with_windows_reads_back_the_same() {
    let (catalog, state, ledger, bytes) = windowed();
    let read = class_hours::decode(&bytes, &catalog, &state).expect("the frame reads back");
    assert_eq!(read, ledger);
    assert_eq!(
        read.windows()[&home(1)].slices(),
        &[slice(3, 4), slice(0, 2)]
    );
    assert_eq!(wire(&read, &catalog, &state), bytes);
}

/// Where the purses' count stands in the frame.
fn purses_at(ledger: &ClassHoursRegister) -> usize {
    CLASS_HOURS_FRAME_DOMAIN.len() + 8 + 17 * ledger.book().len()
}

#[test]
fn the_frame_refuses_truncated_trailing_and_miscounted_bytes() {
    let (catalog, state, ledger, bytes) = windowed();
    let refused = |bytes: &[u8]| class_hours::decode(bytes, &catalog, &state);
    assert_eq!(
        refused(&bytes[..bytes.len() - 1]),
        Err(MaterialWorldError::Wire)
    );
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(refused(&trailing), Err(MaterialWorldError::Wire));
    let mut miscounted = bytes.clone();
    let count = CLASS_HOURS_FRAME_DOMAIN.len();
    let positions = u64::try_from(ledger.book().len()).expect("a count");
    miscounted[count..count + 8].copy_from_slice(&(positions - 1).to_be_bytes());
    assert_eq!(
        refused(&miscounted),
        Err(MaterialWorldError::Wire),
        "a book of another count than the state's positions"
    );
    let mut flag = bytes.clone();
    flag[count + 8 + 16] = 2;
    assert_eq!(
        refused(&flag),
        Err(MaterialWorldError::Wire),
        "a flag is 0 or 1"
    );
    let mut domain = bytes.clone();
    domain[0] ^= 1;
    assert_eq!(refused(&domain), Err(MaterialWorldError::Wire));
}

#[test]
fn the_frame_refuses_a_kind_of_money_below_zero() {
    let (catalog, state, ledger, bytes) = windowed();
    assert!(
        !ledger.purses().cash().is_empty(),
        "the paid world's households hold purses"
    );
    // The first purse's first kind: after the purses' count and the household's principal.
    let at = purses_at(&ledger) + 8 + 32;
    let mut negative = bytes.clone();
    negative[at..at + 16].copy_from_slice(&(-1_i128).to_be_bytes());
    assert_eq!(
        class_hours::decode(&negative, &catalog, &state),
        Err(MaterialWorldError::Wire)
    );
}

#[test]
fn the_frame_refuses_a_window_out_of_form() {
    let (catalog, state, ledger, bytes) = windowed();
    // The last window (home 2's, one slice) is the frame's last 33 + 32 bytes.
    let at = bytes.len() - 32 - 1;
    let mut empty = bytes[..at].to_vec();
    empty.push(0);
    assert_eq!(
        class_hours::decode(&empty, &catalog, &state),
        Err(MaterialWorldError::Wire),
        "a window of no slice"
    );
    let mut nothing = bytes.clone();
    nothing[at + 1..].copy_from_slice(&[0; 32]);
    assert_eq!(
        class_hours::decode(&nothing, &catalog, &state),
        Err(MaterialWorldError::Wire),
        "a window opening with nothing"
    );
    let mut long = bytes[..at].to_vec();
    long.push(u8::try_from(WINDOW_PERIODS + 1).expect("a count"));
    for _ in 0..=WINDOW_PERIODS {
        long.extend_from_slice(&1_u128.to_be_bytes());
        long.extend_from_slice(&1_u128.to_be_bytes());
    }
    assert_eq!(
        class_hours::decode(&long, &catalog, &state),
        Err(MaterialWorldError::Wire),
        "a window longer than the periods it keeps"
    );
    let _ = ledger;
}

#[test]
fn a_book_that_is_not_the_states_positions_is_refused() {
    let (catalog, state, ledger) = opening();
    let mut book = ledger.book().clone();
    let (first, _) = book.pop_first().expect("the paid world holds stock");
    let short = ClassHoursRegister::from_parts(book, ledger.purses().clone(), WageWindows::new());
    assert_eq!(
        class_hours::encode(&short, &catalog, &state),
        Err(MaterialWorldError::ClassHours(ClassHoursError::Ledger(
            babylon_recorded_labor::RecordedLaborError::OpeningPositionMismatch
        ))),
        "the position of {first:?} is missing"
    );
}

#[test]
fn a_world_with_the_ledger_is_version_eleven_and_carries_it_through_a_close() {
    let (catalog, state, ledger) = opening();
    let plain = MaterialWorldRegister::try_new(&catalog, 0, state).expect("the paid world opens");
    assert!(plain.canonical_bytes().starts_with(REGISTER_V7));
    let world = plain
        .clone()
        .with_class_hours(&catalog, ledger.clone(), None)
        .expect("the opening ledger fits");
    assert!(world.canonical_bytes().starts_with(REGISTER_CLASS_HOURS));
    assert_eq!(world.class_hours(), Some(&ledger));
    let read = MaterialWorldRegister::decode_external(&catalog, world.canonical_bytes().to_vec())
        .expect("the opening reads back");
    assert_eq!(read, world);

    let plain_next = plain.prepare_next(&catalog).expect("the plain close");
    assert!(plain_next.register().class_hours().is_none());
    assert!(
        plain_next
            .register()
            .canonical_bytes()
            .starts_with(REGISTER_V7),
        "a world without the ledger keeps its bytes"
    );
    let next = world.prepare_next(&catalog).expect("the close");
    let carried = next
        .register()
        .class_hours()
        .expect("the close carries the ledger");
    assert_eq!(
        carried.book().keys().collect::<Vec<_>>(),
        babylon_recorded_labor::positions_of(&catalog, next.register().state())
            .expect("positions")
            .keys()
            .collect::<Vec<_>>(),
        "the carried book holds the closing state's positions"
    );
    assert_eq!(
        next.register().state(),
        plain_next.register().state(),
        "the ledger changes nothing of the world it reads"
    );
    let read = MaterialWorldRegister::decode_external(
        &catalog,
        next.register().canonical_bytes().to_vec(),
    )
    .expect("the close reads back");
    assert_eq!(read.class_hours(), Some(carried));
}

/// The stored form of a world with the ledger (PER-412) is its canonical bytes with the ledger's frame
/// replaced by the frame's length and SHA-256; it reads back as the same world without the ledger, under the
/// canonical register's digest, and can be read but not followed or bound again.
#[test]
fn the_stored_form_names_the_ledger_by_its_length_and_digest() {
    let (catalog, state, ledger) = opening();
    let world = MaterialWorldRegister::try_new(&catalog, 0, state)
        .expect("the paid world opens")
        .with_class_hours(&catalog, ledger, None)
        .expect("the opening ledger fits")
        .prepare_next(&catalog)
        .expect("the close")
        .register()
        .clone();
    let canonical = world.canonical_bytes();
    let frame = class_hours::encode(
        world.class_hours().expect("the close carries the ledger"),
        &catalog,
        world.state(),
    )
    .expect("the ledger encodes");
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
    // The organizer's and the City PD's evidence read the stored form as they read the canonical bytes.
    assert_eq!(
        material_world::decode_material_organizer_evidence(&catalog, &stored)
            .expect("the evidence reads the stored form")
            .material,
        *world.state()
    );
    assert_eq!(
        material_world::decode_city_pd_attempt_evidence(&stored).expect("no City PD"),
        material_world::decode_city_pd_attempt_evidence(canonical).expect("no City PD")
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

/// A world without the ledger is its own stored form: it reads back from it under its own digest only.
#[test]
fn a_world_without_the_ledger_is_its_own_stored_form() {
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
