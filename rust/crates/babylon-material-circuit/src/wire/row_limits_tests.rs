use crate::wire;
use crate::wire::append_rows;
use crate::wire::decode_input_coefficients;
use crate::wire::decode_inventory;
use crate::wire::decode_stage_capacities;
use crate::wire::decode_supplier_routes;
use crate::wire::services;
use crate::wire::Cursor;
use crate::EquipmentCohortId;
use crate::EquipmentPosition;
use crate::FreightLotId;
use crate::GoodId;
use crate::InstallationId;
use crate::InstalledEquipmentCohort;
use crate::InventoryRow;
use crate::MaterialCircuitError;
use crate::OrderId;
use crate::PendingInstallation;
use crate::ProcessId;
use crate::RouteId;
use crate::SiteId;
use crate::UnitId;
use crate::MAX_MATERIAL_CIRCUIT_ROWS;

#[test]
fn inventory_tail_above_the_old_shared_ceiling_roundtrips_completely() {
    let rows: Vec<_> = (0..MAX_MATERIAL_CIRCUIT_ROWS + 2)
        .map(|index| {
            let mut id = [0; 32];
            id[..8].copy_from_slice(
                &u64::try_from(index)
                    .expect("the fixture value fits the target range")
                    .to_be_bytes(),
            );
            InventoryRow {
                site_id: SiteId::from_bytes(id),
                good_id: GoodId::from_bytes([1; 32]),
                unit_id: UnitId::from_bytes([2; 32]),
                quantity: u64::try_from(index).expect("the fixture value fits the target range"),
            }
        })
        .collect();
    let mut bytes = Vec::new();
    wire::append_inventory(&mut bytes, &rows)
        .expect("the fixture call `append_inventory` succeeds for the authored inputs");
    let mut cursor = Cursor::new(&bytes);
    assert_eq!(
        decode_inventory(&mut cursor).expect("the canonical bytes decode into the declared type"),
        rows
    );
    cursor
        .finish()
        .expect("the fixture finishes the authored period");
    assert_eq!(
        decode_inventory(&mut Cursor::new(&bytes[..bytes.len() - 1])),
        Err(MaterialCircuitError::WireTruncated)
    );
}

#[test]
fn family_excess_refuses_before_allocating_or_decoding_row_payloads() {
    fn header(limit: usize) -> [u8; 4] {
        u32::try_from(limit + 1)
            .expect("the fixture value fits the target range")
            .to_be_bytes()
    }
    assert_eq!(
        decode_inventory(&mut Cursor::new(&header(crate::MAX_INVENTORY_ROWS))),
        Err(MaterialCircuitError::WireLimit)
    );
    assert_eq!(
        decode_input_coefficients(&mut Cursor::new(&header(crate::MAX_INPUT_COEFFICIENTS))),
        Err(MaterialCircuitError::WireLimit)
    );
    assert_eq!(
        decode_supplier_routes(&mut Cursor::new(&header(crate::MAX_SUPPLIER_ROUTES))),
        Err(MaterialCircuitError::WireLimit)
    );
    assert_eq!(
        decode_stage_capacities(&mut Cursor::new(&header(
            crate::MAX_ROUTE_CAPACITY_MEMBERSHIPS
        ))),
        Err(MaterialCircuitError::WireLimit)
    );
    assert_eq!(
        services::decode_connections(&mut Cursor::new(&header(crate::MAX_SERVICE_CONNECTIONS))),
        Err(MaterialCircuitError::WireLimit)
    );
}

#[test]
fn overbound_encoding_leaves_existing_bytes_untouched() {
    let row = InventoryRow {
        site_id: SiteId::from_bytes([0; 32]),
        good_id: GoodId::from_bytes([1; 32]),
        unit_id: UnitId::from_bytes([2; 32]),
        quantity: 0,
    };
    let mut bytes = vec![7, 8, 9];
    assert_eq!(
        wire::append_inventory(&mut bytes, &vec![row; crate::MAX_INVENTORY_ROWS + 1]),
        Err(MaterialCircuitError::WireLimit)
    );
    assert_eq!(bytes, vec![7, 8, 9]);
    assert_eq!(
        append_rows(
            &mut bytes,
            &vec![0_u8; MAX_MATERIAL_CIRCUIT_ROWS + 1],
            |b, r| b.push(*r)
        ),
        Err(MaterialCircuitError::WireLimit)
    );
    assert_eq!(bytes, vec![7, 8, 9]);
}

#[test]
fn freight_lots_have_a_bound_of_their_own_on_the_wire() {
    let lot = |index: usize| {
        let mut id = [0; 32];
        id[..8].copy_from_slice(
            &u64::try_from(index)
                .expect("the fixture value fits the target range")
                .to_be_bytes(),
        );
        crate::RoutedFreightLot {
            lot_id: FreightLotId::from_bytes(id),
            order_id: OrderId::from_bytes(id),
            route_id: RouteId::from_bytes([3; 32]),
            dispatch_period: 0,
            current_stage_index: 0,
            stage_arrival_period: 1,
            source_site_id: SiteId::from_bytes([4; 32]),
            destination_site_id: SiteId::from_bytes([5; 32]),
            good_id: GoodId::from_bytes([1; 32]),
            unit_id: UnitId::from_bytes([2; 32]),
            quantity: 1,
        }
    };
    let rows: Vec<_> = (0..MAX_MATERIAL_CIRCUIT_ROWS + 2).map(lot).collect();
    let mut bytes = Vec::new();
    wire::state::append_freight(&mut bytes, &rows).expect("lots past the general bound encode");
    let mut cursor = Cursor::new(&bytes);
    assert_eq!(
        wire::state::decode_freight(&mut cursor).expect("the canonical bytes decode"),
        rows
    );
    let over: Vec<_> = (0..=crate::MAX_FREIGHT_LOTS).map(lot).collect();
    assert_eq!(
        wire::state::append_freight(&mut Vec::new(), &over),
        Err(MaterialCircuitError::WireLimit)
    );
    let header = u32::try_from(crate::MAX_FREIGHT_LOTS + 1)
        .expect("the fixture value fits the target range")
        .to_be_bytes();
    assert_eq!(
        wire::state::decode_freight(&mut Cursor::new(&header)),
        Err(MaterialCircuitError::WireLimit)
    );
}

fn installed_cohort(index: usize) -> InstalledEquipmentCohort {
    let mut id = [0; 32];
    id[..8].copy_from_slice(
        &u64::try_from(index)
            .expect("the fixture value fits the target range")
            .to_be_bytes(),
    );
    InstalledEquipmentCohort {
        id: EquipmentCohortId::from_bytes(id),
        process_id: ProcessId::from_bytes([6; 32]),
        units: 1,
        remaining_service_batches: 1,
        usable_from_period: 1,
    }
}

#[test]
fn installed_equipment_cohorts_have_a_bound_of_their_own_on_the_wire() {
    let position = EquipmentPosition {
        cohorts: (0..MAX_MATERIAL_CIRCUIT_ROWS + 2)
            .map(installed_cohort)
            .collect(),
        pending: vec![],
        techniques: vec![],
        frontiers: Vec::new(),
        grounds: Vec::new(),
        sizes: Vec::new(),
        rooms: Vec::new(),
        years: Vec::new(),
    };
    let mut bytes = Vec::new();
    wire::equipment::append_position(&mut bytes, &position)
        .expect("cohorts past the general bound encode");
    let mut cursor = Cursor::new(&bytes);
    assert_eq!(
        wire::equipment::decode_position(&mut cursor).expect("the canonical bytes decode"),
        position
    );
    cursor.finish().expect("the position is the whole frame");

    let header = u32::try_from(crate::MAX_INSTALLED_EQUIPMENT_COHORTS + 1)
        .expect("the fixture value fits the target range")
        .to_be_bytes();
    assert_eq!(
        wire::equipment::decode_position(&mut Cursor::new(&header)),
        Err(MaterialCircuitError::WireLimit)
    );
    let over = EquipmentPosition {
        cohorts: vec![installed_cohort(0); crate::MAX_INSTALLED_EQUIPMENT_COHORTS + 1],
        pending: vec![],
        techniques: vec![],
        frontiers: Vec::new(),
        grounds: Vec::new(),
        sizes: Vec::new(),
        rooms: Vec::new(),
        years: Vec::new(),
    };
    let mut kept = vec![7, 8, 9];
    assert_eq!(
        wire::equipment::append_position(&mut kept, &over),
        Err(MaterialCircuitError::WireLimit)
    );
    assert_eq!(kept, vec![7, 8, 9]);
}

#[test]
fn installations_in_work_keep_the_general_bound_on_the_wire() {
    let pending = PendingInstallation {
        id: InstallationId::from_bytes([1; 32]),
        process_id: ProcessId::from_bytes([6; 32]),
        units: 1,
        started_period: 1,
        remaining_hours: 1,
    };
    let over = EquipmentPosition {
        cohorts: vec![],
        pending: vec![pending; MAX_MATERIAL_CIRCUIT_ROWS + 1],
        techniques: vec![],
        frontiers: Vec::new(),
        grounds: Vec::new(),
        sizes: Vec::new(),
        rooms: Vec::new(),
        years: Vec::new(),
    };
    assert_eq!(
        wire::equipment::append_position(&mut Vec::new(), &over),
        Err(MaterialCircuitError::WireLimit)
    );
    let mut header = 0_u32.to_be_bytes().to_vec();
    header.extend_from_slice(
        &u32::try_from(MAX_MATERIAL_CIRCUIT_ROWS + 1)
            .expect("the fixture value fits the target range")
            .to_be_bytes(),
    );
    assert_eq!(
        wire::equipment::decode_position(&mut Cursor::new(&header)),
        Err(MaterialCircuitError::WireLimit)
    );
}
