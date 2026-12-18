//! Database blob admission must follow each independently bounded native component.
use babylon_tick::material_world::MaterialReceiptFormat;
use babylon_tick::material_world::{
    MAX_MATERIAL_TICK_RECEIPT_BYTES, MAX_MATERIAL_WORLD_REGISTER_BYTES,
};

const SCHEMA: &str = include_str!("../migrations/current_schema.sql");

fn maximum(table: &str, column: &str) -> usize {
    let table_start = format!("CREATE TABLE babylon_state.{table} (");
    let body = SCHEMA
        .split_once(&table_start)
        .expect("the fixture call `split_once` succeeds for the authored inputs")
        .1
        .split_once("\n);")
        .expect("the fixture call `split_once` succeeds for the authored inputs")
        .0;
    let prefix = format!("{column} bytea ");
    let declaration = body
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with(&prefix))
        .expect("the fixture holds the searched element");
    declaration
        .split_once(" <= ")
        .expect("the fixture call `split_once` succeeds for the authored inputs")
        .1
        .split(')')
        .next()
        .expect("the fixture iterator yields its authored rows")
        .parse()
        .expect("the authored literal parses as the declared type")
}

#[test]
fn database_blob_limits_match_their_independently_bounded_native_components() {
    assert_eq!(
        maximum("material_campaign_foundation_v3", "initial_register_bytes"),
        MAX_MATERIAL_WORLD_REGISTER_BYTES,
    );
    assert_eq!(
        maximum("material_tick_v3", "register_storage_bytes"),
        babylon_persistence::MAX_STORED_MATERIAL_REGISTER_BYTES
    );
    assert_eq!(
        maximum("material_tick_v3", "receipt_storage_bytes"),
        babylon_persistence::MAX_STORED_MATERIAL_RECEIPT_BYTES
    );
    assert_eq!(
        maximum("material_tick_v3", "lookup_delta_bytes"),
        babylon_persistence::MAX_STORED_MATERIAL_LOOKUP_DELTA_BYTES
    );
    assert!(maximum("material_tick_v3", "receipt_storage_bytes") > MAX_MATERIAL_TICK_RECEIPT_BYTES);
    assert!(
        babylon_persistence::MAX_STORED_MATERIAL_REGISTER_BYTES
            >= zstd::zstd_safe::compress_bound(MAX_MATERIAL_WORLD_REGISTER_BYTES) + 70 * 128
    );
}

#[test]
fn collection_adds_only_one_bounded_receipt_row_and_its_storage_frame() {
    use babylon_tick::material_world::{
        receipt_row_limit, RECEIPT_FAMILY_COUNT, RECEIPT_ROW_BYTES,
    };
    assert_eq!(RECEIPT_FAMILY_COUNT, 37);
    assert_eq!(RECEIPT_ROW_BYTES[34], 387);
    assert_eq!(receipt_row_limit(34), 7 * 65_536);
    assert_eq!(RECEIPT_ROW_BYTES[35], 317);
    assert_eq!(receipt_row_limit(35), 1);
    assert_eq!(RECEIPT_ROW_BYTES.last(), Some(&192));
    assert_eq!(receipt_row_limit(RECEIPT_FAMILY_COUNT - 1), 1);
    // Previous complete storage bound + collection envelope/row/frame, attendance
    // widening and family, then two more independent-leg aid rows per material row.
    let before_wear = 872_614_379 + 9 + 317 + 59 + 16 * 131_072 + 9 + 192 + 59 + 2 * 65_536 * 387;
    assert_eq!(before_wear, 925_437_040);
    // A wear receipt for every cohort that ran: the wear family's bound goes from 65,536 rows to the period's
    // wear bound, 524,288, 458,752 more rows of 176 bytes. It stays there when the installed cohorts' bound is
    // raised to 1,048,576 (see `stored_receipt_bound_stays_under_the_postgresql_bytea_limit`).
    assert_eq!(RECEIPT_ROW_BYTES[30], 176);
    assert_eq!(receipt_row_limit(30), 524_288);
    assert_eq!(
        receipt_row_limit(30),
        babylon_material_circuit::MAX_EQUIPMENT_WEAR_RECEIPTS_PER_PERIOD
    );
    assert_eq!((524_288 - 65_536) * 176, 80_740_352);
    let site_storage = before_wear + 80_740_352;
    assert_eq!(site_storage, 1_006_177_392);
    // Company payouts added 131,072 possible rows and one stored frame.
    assert_eq!(
        babylon_persistence::MAX_STORED_MATERIAL_RECEIPT_BYTES,
        site_storage + 9 + 169 * 131_072 + 59
    );
    let company = MaterialReceiptFormat::Company;
    let families = company.widths().len();
    // All 39 tags fit even with incompressible raw bodies. Canonical family headers
    // are replaced by storage headers, not copied into the stored payload.
    let largest_body = company.maximum_bytes() - (company.domain().len() + 12 + families * 9);
    let raw_package = b"BabylonReceiptStorageV4\0".len() + 88 + families * 59 + largest_body;
    assert!(raw_package <= babylon_persistence::MAX_STORED_MATERIAL_RECEIPT_BYTES);
}

#[test]
fn active_household_families_fit_the_physical_receipt_budget_without_compression() {
    let frame = MaterialReceiptFormat::HouseholdLifecycle;
    assert_eq!(frame.version(), 22);
    assert_eq!(&frame.widths()[39..], &[176, 128]);
    let n = frame.widths().len();
    let payload = frame.maximum_bytes() - (frame.domain().len() + 12 + n * 9);
    let stored = b"BabylonReceiptStorageV5\0".len() + 88 + n * 59 + payload;
    assert!(stored <= babylon_persistence::MAX_STORED_MATERIAL_RECEIPT_BYTES);
}

#[test]
fn opening_receipts_fit_the_physical_budget_without_compression() {
    let frame = MaterialReceiptFormat::OpeningRecords;
    assert_eq!(frame.version(), 23);
    assert_eq!(&frame.widths()[41..], &[169, 217, 73, 165, 179]);
    let n = frame.widths().len();
    let payload = frame.maximum_bytes() - (frame.domain().len() + 12 + n * 9);
    let stored = b"BabylonReceiptStorageV6\0".len() + 88 + n * 59 + payload;
    assert!(stored <= babylon_persistence::MAX_STORED_MATERIAL_RECEIPT_BYTES);
    // No larger than the largest stored register of format 22.
    let before = MaterialReceiptFormat::HouseholdLifecycle;
    let m = before.widths().len();
    let largest_before = b"BabylonReceiptStorageV5\0".len() + 88 + m * 59 + before.maximum_bytes()
        - (before.domain().len() + 12 + m * 9);
    assert_eq!(stored, largest_before);
}

/// PostgreSQL holds at most 1 GB less one byte in a `bytea` value. The stored receipt package is one such
/// value, so its bound stays under that limit: 1,073,741,823 - 1,028,328,628 = 45,413,195 bytes of room.
#[test]
fn stored_receipt_bound_stays_under_the_postgresql_bytea_limit() {
    const POSTGRESQL_BYTEA_LIMIT: usize = 1_073_741_823;
    assert_eq!(
        babylon_persistence::MAX_STORED_MATERIAL_RECEIPT_BYTES,
        1_028_328_628
    );
    assert_eq!(
        maximum("material_tick_v3", "receipt_storage_bytes"),
        1_028_328_628
    );
    assert_eq!(
        POSTGRESQL_BYTEA_LIMIT - babylon_persistence::MAX_STORED_MATERIAL_RECEIPT_BYTES,
        45_413_195
    );
    // The wear family cannot follow the installed cohorts to 1,048,576: their 524,288 more rows of 176 bytes,
    // 92,274,688, are more than that room, and the package would need 1,120,603,316 bytes.
    let more = (babylon_material_circuit::MAX_INSTALLED_EQUIPMENT_COHORTS
        - babylon_material_circuit::MAX_EQUIPMENT_WEAR_RECEIPTS_PER_PERIOD)
        * babylon_tick::material_world::RECEIPT_ROW_BYTES[30];
    assert_eq!((1_048_576 - 524_288) * 176, 92_274_688);
    assert_eq!(more, 92_274_688);
    assert_eq!(1_028_328_628 + 92_274_688, 1_120_603_316);
    assert!(more > POSTGRESQL_BYTEA_LIMIT - babylon_persistence::MAX_STORED_MATERIAL_RECEIPT_BYTES);
}
