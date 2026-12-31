//! Leaf implementation for the parent module; public paths stay on the parent.

use super::accounting;
use super::capacity;
use super::services;
use crate::CircuitAccounting;
use crate::MaterialCatalogDefinition;

#[cfg(test)]
use crate::InputStop;
use crate::{
    FinalDemandOrder, FinalDemandPrincipal, FinalDemandPrincipalId, MerchantHandling,
    MerchantHandlingCoefficient,
};

use babylon_kernel::economic_location::EconomicLocation;

use crate::transition;
use crate::MaintenanceService;
use crate::MaterialCatalog;
use crate::{
    CapacityRow, CorridorCapacity, CorridorId, EquipmentDefinitionId, EquipmentPosition,
    FreightLotId, GoodId, IndustryFrontier, InputOutputCoefficient, InventoryRow, LaborCapacityRow,
    LaborCoefficient, MachineSize, MaterialCircuitError, MaterialCircuitState, OrderAccessMode,
    OrderId, OrderRow, ProcessGround, ProcessId, ProcessOutput, ProcessTechnique,
    ProductionCommitment, RouteId, RouteStage, RouteStageCapacity, RoutedFreightLot, SiteId,
    SiteLogisticsNode, SupplierRoute, UnitId, YearOfPlans, MAX_MATERIAL_CIRCUIT_ROWS,
    TURNS_OF_A_YEAR,
};
use babylon_kernel::content_digest;

/// Canonical domain for one complete routed material-circuit opening state.
pub const MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES: &[u8] = b"babylon.material-circuit-state.v4";

/// SHA-256 of the current language-neutral material circuit contract source.
pub const MATERIAL_CIRCUIT_SOURCE_SHA256: [u8; 32] = [
    167, 169, 170, 48, 52, 79, 251, 87, 245, 160, 32, 44, 62, 203, 38, 238, 50, 216, 191, 14, 213,
    88, 51, 226, 182, 186, 144, 89, 203, 76, 249, 0,
];

/// Published schema version of one canonical material-circuit state frame.
pub const MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION: u16 = 22;
/// The enabled lifecycle adds an authenticated resident-time extension.
pub const MATERIAL_CIRCUIT_LIFECYCLE_STATE_SCHEMA_VERSION: u16 = 24;
/// Without a lifecycle book; with the tail of the financial rows (a budget in proportion).
pub const MATERIAL_CIRCUIT_PUBLIC_PROGRAMS_STATE_SCHEMA_VERSION: u16 = 25;
/// With a lifecycle book and with the tail of the financial rows.
pub const MATERIAL_CIRCUIT_LIFECYCLE_PUBLIC_PROGRAMS_STATE_SCHEMA_VERSION: u16 = 26;
/// Without a lifecycle book; with the tail of the financial rows and the bills between businesses after it.
pub const MATERIAL_CIRCUIT_BILLS_STATE_SCHEMA_VERSION: u16 = 27;
/// With a lifecycle book, the tail of the financial rows and the bills between businesses after it.
pub const MATERIAL_CIRCUIT_LIFECYCLE_BILLS_STATE_SCHEMA_VERSION: u16 = 28;
/// Each version from 22 to 26 with the rows of the processes' techniques and the industries' frontiers (PER-388)
/// as the frame's last tail: 22 becomes 29.
pub const MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION: u16 = 29;
/// 24 with the techniques' rows.
pub const MATERIAL_CIRCUIT_LIFECYCLE_TECHNIQUES_STATE_SCHEMA_VERSION: u16 = 30;
/// 25 with the techniques' rows.
pub const MATERIAL_CIRCUIT_PUBLIC_PROGRAMS_TECHNIQUES_STATE_SCHEMA_VERSION: u16 = 31;
/// 26 with the techniques' rows.
pub const MATERIAL_CIRCUIT_LIFECYCLE_PUBLIC_PROGRAMS_TECHNIQUES_STATE_SCHEMA_VERSION: u16 = 32;
/// 27 with the techniques' rows after the bills.
pub const MATERIAL_CIRCUIT_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION: u16 = 33;
/// 28 with the techniques' rows after the bills.
pub const MATERIAL_CIRCUIT_LIFECYCLE_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION: u16 = 34;
/// Each version from 22 to 34 with the public debt books (ADR362) as the frame's last tail, after the
/// techniques' rows: the versions without the books in rising order become 35 to 46.
pub const MATERIAL_CIRCUIT_FIRST_DEBT_STATE_SCHEMA_VERSION: u16 = 35;
/// Each version from 22 to 46 with the sizes the businesses mean to have (ADR463) as the frame's last tail, after the
/// debt books: 25 more, so 22 becomes 47 and 46 becomes 71.
pub const MATERIAL_CIRCUIT_SIZES_STATE_SCHEMA_VERSIONS: u16 = 25;
/// Each version from 22 to 46 with those sizes, none where there are none, and after them the rooms of the processes
/// that have begun a site (D261230-a-new-site-takes-time): 50 more, so 22 becomes 72 and 46 becomes 96.
pub const MATERIAL_CIRCUIT_ROOMS_STATE_SCHEMA_VERSIONS: u16 = 50;
/// Each version from 22 to 46 with those sizes and rooms, none where there are none, and after them the last year's
/// plans of the processes a machine is reckoned over a year for (D261230-a-machine-is-reckoned-over-a-year): 75 more,
/// so 22 becomes 97 and 46 becomes 121.
pub const MATERIAL_CIRCUIT_YEARS_STATE_SCHEMA_VERSIONS: u16 = 75;
/// Added to a version that carries the share market as the frame's last tail, after every other: 22 becomes 322. It
/// stands far past the other versions, so that a later tail may take the next ones.
pub const MATERIAL_CIRCUIT_SHARE_MARKET_STATE_SCHEMA_VERSIONS: u16 = 300;
/// The versions without debt books, in the order their versions with the books follow 34.
const VERSIONS_WITHOUT_DEBT: [u16; 12] = [22, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34];
fn state_version(state: &MaterialCircuitState) -> u16 {
    let bills = state.has_bills();
    let debt = state.has_debt();
    let version = version_of(Extensions {
        lifecycle: state.household_lifecycle().is_some(),
        programs: bills || state.has_public_program_extension(),
        bills,
        techniques: {
            let position = &state.capacity_reservations.equipment;
            !position.techniques.is_empty()
                || !position.frontiers.is_empty()
                || !position.grounds.is_empty()
        },
    });
    let version = if debt { with_debt(version) } else { version };
    let position = &state.capacity_reservations.equipment;
    let version = if !position.years.is_empty() {
        version + MATERIAL_CIRCUIT_YEARS_STATE_SCHEMA_VERSIONS
    } else if !position.rooms.is_empty() {
        version + MATERIAL_CIRCUIT_ROOMS_STATE_SCHEMA_VERSIONS
    } else if !position.sizes.is_empty() {
        version + MATERIAL_CIRCUIT_SIZES_STATE_SCHEMA_VERSIONS
    } else {
        version
    };
    if state.share_market().is_some() {
        with_market(version)
    } else {
        version
    }
}

/// The tails a version has after the debt books: each has those before it, with no rows where there are none.
#[derive(Clone, Copy)]
struct Tails {
    sizes: bool,
    rooms: bool,
    years: bool,
}

impl Tails {
    /// The version without the tails of a version, and its tails.
    fn of(version: u16) -> (u16, Self) {
        let last = MATERIAL_CIRCUIT_FIRST_DEBT_STATE_SCHEMA_VERSION + 11;
        let added = [
            MATERIAL_CIRCUIT_YEARS_STATE_SCHEMA_VERSIONS,
            MATERIAL_CIRCUIT_ROOMS_STATE_SCHEMA_VERSIONS,
            MATERIAL_CIRCUIT_SIZES_STATE_SCHEMA_VERSIONS,
        ]
        .into_iter()
        .find(|added| version > last + added - MATERIAL_CIRCUIT_SIZES_STATE_SCHEMA_VERSIONS)
        .unwrap_or(0);
        (
            version - added,
            Self {
                sizes: added >= MATERIAL_CIRCUIT_SIZES_STATE_SCHEMA_VERSIONS,
                rooms: added >= MATERIAL_CIRCUIT_ROOMS_STATE_SCHEMA_VERSIONS,
                years: added >= MATERIAL_CIRCUIT_YEARS_STATE_SCHEMA_VERSIONS,
            },
        )
    }
}

fn append_machine_sizes(
    output: &mut Vec<u8>,
    rows: &[MachineSize],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |b, row| {
        b.extend_from_slice(&row.process_id.as_bytes());
        b.extend_from_slice(&row.units.to_be_bytes());
    })
}

fn decode_machine_sizes(cursor: &mut Cursor<'_>) -> Result<Vec<MachineSize>, MaterialCircuitError> {
    decode_rows(cursor, |bytes| {
        Ok(MachineSize {
            process_id: ProcessId::from_bytes(bytes.array()?),
            units: bytes.u64()?,
        })
    })
}

/// The version of a frame with the share market whose other extensions write `version`.
const fn with_market(version: u16) -> u16 {
    version + MATERIAL_CIRCUIT_SHARE_MARKET_STATE_SCHEMA_VERSIONS
}

/// The version without the share market of a version, and whether it has it.
const fn split_market(version: u16) -> (u16, bool) {
    match version.checked_sub(MATERIAL_CIRCUIT_SHARE_MARKET_STATE_SCHEMA_VERSIONS) {
        Some(without) => (without, true),
        None => (version, false),
    }
}

/// The version of a frame with debt books whose other extensions write `version`.
fn with_debt(version: u16) -> u16 {
    let at = VERSIONS_WITHOUT_DEBT
        .iter()
        .position(|&v| v == version)
        .and_then(|at| u16::try_from(at).ok())
        .unwrap_or(0);
    MATERIAL_CIRCUIT_FIRST_DEBT_STATE_SCHEMA_VERSION + at
}

/// The version without debt books of a version, and whether it has them.
fn split_debt(version: u16) -> (u16, bool) {
    version
        .checked_sub(MATERIAL_CIRCUIT_FIRST_DEBT_STATE_SCHEMA_VERSION)
        .and_then(|at| VERSIONS_WITHOUT_DEBT.get(usize::from(at)))
        .map_or((version, false), |&base| (base, true))
}

/// The extensions a frame carries past its base fields. Bills always carry the programs' tail, so a frame with
/// bills names its programs as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one optional section of the frame, and together they name its version"
)]
struct Extensions {
    /// The lifecycle book.
    lifecycle: bool,
    /// The public programs' tail of the financial rows.
    programs: bool,
    /// The bills between businesses after the programs' tail.
    bills: bool,
    /// The rows of the processes' techniques, the frame's last tail.
    techniques: bool,
}

/// The version a frame writes for its extensions.
const fn version_of(extensions: Extensions) -> u16 {
    let Extensions {
        lifecycle,
        programs,
        bills,
        techniques,
    } = extensions;
    match (lifecycle, programs || bills, bills, techniques) {
        (false, false, _, false) => SCHEMA_VERSION,
        (true, false, _, false) => MATERIAL_CIRCUIT_LIFECYCLE_STATE_SCHEMA_VERSION,
        (false, true, false, false) => MATERIAL_CIRCUIT_PUBLIC_PROGRAMS_STATE_SCHEMA_VERSION,
        (true, true, false, false) => {
            MATERIAL_CIRCUIT_LIFECYCLE_PUBLIC_PROGRAMS_STATE_SCHEMA_VERSION
        }
        (false, true, true, false) => MATERIAL_CIRCUIT_BILLS_STATE_SCHEMA_VERSION,
        (true, true, true, false) => MATERIAL_CIRCUIT_LIFECYCLE_BILLS_STATE_SCHEMA_VERSION,
        (false, false, _, true) => MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION,
        (true, false, _, true) => MATERIAL_CIRCUIT_LIFECYCLE_TECHNIQUES_STATE_SCHEMA_VERSION,
        (false, true, false, true) => {
            MATERIAL_CIRCUIT_PUBLIC_PROGRAMS_TECHNIQUES_STATE_SCHEMA_VERSION
        }
        (true, true, false, true) => {
            MATERIAL_CIRCUIT_LIFECYCLE_PUBLIC_PROGRAMS_TECHNIQUES_STATE_SCHEMA_VERSION
        }
        (false, true, true, true) => MATERIAL_CIRCUIT_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION,
        (true, true, true, true) => {
            MATERIAL_CIRCUIT_LIFECYCLE_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION
        }
    }
}

/// The extensions a version names, as `version_of` writes them, with the programs named wherever the bills are.
fn extensions_of(version: u16) -> Option<Extensions> {
    (0_u8..16)
        .map(|bits| Extensions {
            lifecycle: bits & 1 != 0,
            programs: bits & 2 != 0,
            bills: bits & 4 != 0,
            techniques: bits & 8 != 0,
        })
        .filter(|extensions| extensions.programs || !extensions.bills)
        .find(|&extensions| version_of(extensions) == version)
}

pub(crate) const SCHEMA_VERSION: u16 = MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION;

impl From<CursorError> for MaterialCircuitError {
    fn from(value: CursorError) -> Self {
        match value {
            CursorError::Truncated => Self::WireTruncated,
            CursorError::Trailing => Self::WireTrailing,
        }
    }
}

pub(crate) fn row_count(
    cursor: &mut Cursor<'_>,
    limit: usize,
) -> Result<usize, MaterialCircuitError> {
    let count = usize::try_from(cursor.u32()?).map_err(|_| MaterialCircuitError::WireLimit)?;
    if count > limit {
        return Err(MaterialCircuitError::WireLimit);
    }
    Ok(count)
}

pub(crate) fn append_rows<T>(
    output: &mut Vec<u8>,
    rows: &[T],
    append: impl FnMut(&mut Vec<u8>, &T),
) -> Result<(), MaterialCircuitError> {
    append_bounded_rows(output, rows, MAX_MATERIAL_CIRCUIT_ROWS, append)
}

pub(crate) fn append_bounded_rows<T>(
    output: &mut Vec<u8>,
    rows: &[T],
    limit: usize,
    mut append: impl FnMut(&mut Vec<u8>, &T),
) -> Result<(), MaterialCircuitError> {
    try_append_bounded_rows(output, rows, limit, |b, r| {
        append(b, r);
        Ok(())
    })
}

/// `append_bounded_rows` for a row whose own fields can exceed their wire width: the row's error
/// stops the encoding.
pub(crate) fn try_append_bounded_rows<T>(
    output: &mut Vec<u8>,
    rows: &[T],
    limit: usize,
    mut append: impl FnMut(&mut Vec<u8>, &T) -> Result<(), MaterialCircuitError>,
) -> Result<(), MaterialCircuitError> {
    if rows.len() > limit {
        return Err(MaterialCircuitError::WireLimit);
    }
    let count = u32::try_from(rows.len()).map_err(|_| MaterialCircuitError::WireLimit)?;
    output.extend_from_slice(&count.to_be_bytes());
    for row in rows {
        append(output, row)?;
    }
    Ok(())
}

pub(crate) fn decode_rows<T>(
    cursor: &mut Cursor<'_>,
    decode: impl FnMut(&mut Cursor<'_>) -> Result<T, MaterialCircuitError>,
) -> Result<Vec<T>, MaterialCircuitError> {
    decode_bounded_rows(cursor, MAX_MATERIAL_CIRCUIT_ROWS, decode)
}

pub(crate) fn decode_bounded_rows<T>(
    cursor: &mut Cursor<'_>,
    limit: usize,
    mut decode: impl FnMut(&mut Cursor<'_>) -> Result<T, MaterialCircuitError>,
) -> Result<Vec<T>, MaterialCircuitError> {
    let count = row_count(cursor, limit)?;
    let mut rows = Vec::with_capacity(count);
    for _ in 0..count {
        rows.push(decode(cursor)?);
    }
    Ok(rows)
}

pub(crate) fn append_site_nodes(
    output: &mut Vec<u8>,
    rows: &[SiteLogisticsNode],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |bytes, row| {
        bytes.extend_from_slice(&row.site_id.as_bytes());
        bytes.extend_from_slice(&row.node_id.as_bytes());
    })
}

pub(crate) fn append_process_outputs(
    output: &mut Vec<u8>,
    rows: &[ProcessOutput],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |bytes, row| {
        bytes.extend_from_slice(&row.process_id.as_bytes());
        bytes.extend_from_slice(&row.site_id.as_bytes());
        bytes.extend_from_slice(&row.good_id.as_bytes());
        bytes.extend_from_slice(&row.unit_id.as_bytes());
        bytes.extend_from_slice(&row.quantity_per_batch.to_be_bytes());
    })
}

pub(crate) fn append_input_coefficients(
    output: &mut Vec<u8>,
    rows: &[InputOutputCoefficient],
) -> Result<(), MaterialCircuitError> {
    append_bounded_rows(output, rows, crate::MAX_INPUT_COEFFICIENTS, |bytes, row| {
        bytes.extend_from_slice(&row.process_id.as_bytes());
        bytes.extend_from_slice(&row.good_id.as_bytes());
        bytes.extend_from_slice(&row.unit_id.as_bytes());
        bytes.extend_from_slice(&row.quantity_per_batch.to_be_bytes());
    })
}

pub(crate) fn append_labor_coefficients(
    output: &mut Vec<u8>,
    rows: &[LaborCoefficient],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |bytes, row| {
        bytes.extend_from_slice(&row.process_id.as_bytes());
        bytes.extend_from_slice(&row.unit_id.as_bytes());
        bytes.extend_from_slice(&row.quantity_per_batch.to_be_bytes());
    })
}

pub(crate) fn append_supplier_routes(
    output: &mut Vec<u8>,
    rows: &[SupplierRoute],
) -> Result<(), MaterialCircuitError> {
    append_bounded_rows(output, rows, crate::MAX_SUPPLIER_ROUTES, |bytes, row| {
        bytes.extend_from_slice(&row.buyer_site_id.as_bytes());
        bytes.extend_from_slice(&row.supplier_site_id.as_bytes());
        bytes.extend_from_slice(&row.good_id.as_bytes());
        bytes.extend_from_slice(&row.unit_id.as_bytes());
        bytes.extend_from_slice(&row.route_id.as_bytes());
        bytes.push(row.transport_kind as u8);
    })
}

pub(crate) fn append_route_stages(
    output: &mut Vec<u8>,
    rows: &[RouteStage],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |bytes, row| {
        bytes.extend_from_slice(&row.route_id.as_bytes());
        bytes.extend_from_slice(&row.stage_index.to_be_bytes());
        bytes.extend_from_slice(&row.from_node_id.as_bytes());
        bytes.extend_from_slice(&row.to_node_id.as_bytes());
        bytes.extend_from_slice(&row.travel_periods.to_be_bytes());
        bytes.extend_from_slice(&row.loss_ppm.to_be_bytes());
    })
}

pub(crate) fn append_stage_capacities(
    output: &mut Vec<u8>,
    rows: &[RouteStageCapacity],
) -> Result<(), MaterialCircuitError> {
    append_bounded_rows(
        output,
        rows,
        crate::MAX_ROUTE_CAPACITY_MEMBERSHIPS,
        |bytes, row| {
            bytes.extend_from_slice(&row.route_id.as_bytes());
            bytes.extend_from_slice(&row.stage_index.to_be_bytes());
            bytes.extend_from_slice(&row.corridor_id.as_bytes());
        },
    )
}

pub(crate) fn append_inventory(
    output: &mut Vec<u8>,
    rows: &[InventoryRow],
) -> Result<(), MaterialCircuitError> {
    append_bounded_rows(output, rows, crate::MAX_INVENTORY_ROWS, |bytes, row| {
        bytes.extend_from_slice(&row.site_id.as_bytes());
        bytes.extend_from_slice(&row.good_id.as_bytes());
        bytes.extend_from_slice(&row.unit_id.as_bytes());
        bytes.extend_from_slice(&row.quantity.to_be_bytes());
    })
}

pub(crate) fn append_orders(
    output: &mut Vec<u8>,
    rows: &[OrderRow],
) -> Result<(), MaterialCircuitError> {
    append_bounded_rows(output, rows, crate::MAX_DELIVERY_ORDERS, |bytes, row| {
        bytes.extend_from_slice(&row.order_id.as_bytes());
        bytes.push(row.access_mode as u8);
        bytes.extend_from_slice(&row.buyer_site_id.as_bytes());
        bytes.extend_from_slice(&row.supplier_site_id.as_bytes());
        bytes.extend_from_slice(&row.good_id.as_bytes());
        bytes.extend_from_slice(&row.unit_id.as_bytes());
        bytes.extend_from_slice(&row.ordered.to_be_bytes());
        bytes.extend_from_slice(&row.shipped.to_be_bytes());
        bytes.extend_from_slice(&row.lost.to_be_bytes());
        bytes.extend_from_slice(&row.delivered.to_be_bytes());
        bytes.extend_from_slice(&row.realized.to_be_bytes());
    })
}

pub(crate) fn append_freight(
    output: &mut Vec<u8>,
    rows: &[RoutedFreightLot],
) -> Result<(), MaterialCircuitError> {
    append_bounded_rows(output, rows, crate::MAX_FREIGHT_LOTS, |bytes, row| {
        bytes.extend_from_slice(&row.lot_id.as_bytes());
        bytes.extend_from_slice(&row.order_id.as_bytes());
        bytes.extend_from_slice(&row.route_id.as_bytes());
        bytes.extend_from_slice(&row.dispatch_period.to_be_bytes());
        bytes.extend_from_slice(&row.current_stage_index.to_be_bytes());
        bytes.extend_from_slice(&row.stage_arrival_period.to_be_bytes());
        bytes.extend_from_slice(&row.source_site_id.as_bytes());
        bytes.extend_from_slice(&row.destination_site_id.as_bytes());
        bytes.extend_from_slice(&row.good_id.as_bytes());
        bytes.extend_from_slice(&row.unit_id.as_bytes());
        bytes.extend_from_slice(&row.quantity.to_be_bytes());
    })
}

pub(crate) fn append_corridor_capacities(
    output: &mut Vec<u8>,
    rows: &[CorridorCapacity],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |bytes, row| {
        bytes.extend_from_slice(&row.corridor_id.as_bytes());
        bytes.extend_from_slice(&row.period.to_be_bytes());
        bytes.extend_from_slice(&row.available_grams.to_be_bytes());
    })
}

pub(crate) fn append_capacities(
    output: &mut Vec<u8>,
    rows: &[CapacityRow],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |bytes, row| {
        bytes.extend_from_slice(&row.process_id.as_bytes());
        bytes.extend_from_slice(&row.site_id.as_bytes());
        bytes.extend_from_slice(&row.period.to_be_bytes());
        bytes.extend_from_slice(&row.available_batches.to_be_bytes());
    })
}

pub(crate) fn append_labor(
    output: &mut Vec<u8>,
    rows: &[LaborCapacityRow],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |bytes, row| {
        bytes.extend_from_slice(&row.site_id.as_bytes());
        bytes.extend_from_slice(&row.unit_id.as_bytes());
        bytes.extend_from_slice(&row.period.to_be_bytes());
        bytes.extend_from_slice(&row.available.to_be_bytes());
    })
}

pub(crate) fn append_commitments(
    output: &mut Vec<u8>,
    rows: &[ProductionCommitment],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |bytes, row| {
        bytes.extend_from_slice(&row.process_id.as_bytes());
        bytes.extend_from_slice(&row.site_id.as_bytes());
        bytes.extend_from_slice(&row.period.to_be_bytes());
        bytes.extend_from_slice(&row.planned_batches.to_be_bytes());
    })
}

pub(crate) fn decode_stage_capacities(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<RouteStageCapacity>, MaterialCircuitError> {
    decode_bounded_rows(cursor, crate::MAX_ROUTE_CAPACITY_MEMBERSHIPS, |bytes| {
        Ok(RouteStageCapacity {
            route_id: RouteId::from_bytes(bytes.array()?),
            stage_index: bytes.u16()?,
            corridor_id: CorridorId::from_bytes(bytes.array()?),
        })
    })
}

pub(crate) fn decode_inventory(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<InventoryRow>, MaterialCircuitError> {
    decode_bounded_rows(cursor, crate::MAX_INVENTORY_ROWS, |bytes| {
        Ok(InventoryRow {
            site_id: SiteId::from_bytes(bytes.array()?),
            good_id: GoodId::from_bytes(bytes.array()?),
            unit_id: UnitId::from_bytes(bytes.array()?),
            quantity: bytes.u64()?,
        })
    })
}

pub(crate) fn decode_orders(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<OrderRow>, MaterialCircuitError> {
    decode_bounded_rows(cursor, crate::MAX_DELIVERY_ORDERS, |bytes| {
        let order_id = OrderId::from_bytes(bytes.array()?);
        let access_mode = match bytes.u8()? {
            1 => OrderAccessMode::CommoditySale,
            _ => return Err(MaterialCircuitError::WireEnum),
        };
        Ok(OrderRow {
            order_id,
            access_mode,
            buyer_site_id: SiteId::from_bytes(bytes.array()?),
            supplier_site_id: SiteId::from_bytes(bytes.array()?),
            good_id: GoodId::from_bytes(bytes.array()?),
            unit_id: UnitId::from_bytes(bytes.array()?),
            ordered: bytes.u64()?,
            shipped: bytes.u64()?,
            lost: bytes.u64()?,
            delivered: bytes.u64()?,
            realized: bytes.u64()?,
        })
    })
}

pub(crate) fn decode_freight(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<RoutedFreightLot>, MaterialCircuitError> {
    decode_bounded_rows(cursor, crate::MAX_FREIGHT_LOTS, |bytes| {
        Ok(RoutedFreightLot {
            lot_id: FreightLotId::from_bytes(bytes.array()?),
            order_id: OrderId::from_bytes(bytes.array()?),
            route_id: RouteId::from_bytes(bytes.array()?),
            dispatch_period: bytes.u64()?,
            current_stage_index: bytes.u16()?,
            stage_arrival_period: bytes.u64()?,
            source_site_id: SiteId::from_bytes(bytes.array()?),
            destination_site_id: SiteId::from_bytes(bytes.array()?),
            good_id: GoodId::from_bytes(bytes.array()?),
            unit_id: UnitId::from_bytes(bytes.array()?),
            quantity: bytes.u64()?,
        })
    })
}

pub(crate) fn decode_corridor_capacities(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<CorridorCapacity>, MaterialCircuitError> {
    decode_rows(cursor, |bytes| {
        Ok(CorridorCapacity {
            corridor_id: CorridorId::from_bytes(bytes.array()?),
            period: bytes.u64()?,
            available_grams: bytes.u64()?,
        })
    })
}

pub(crate) fn decode_capacities(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<CapacityRow>, MaterialCircuitError> {
    decode_rows(cursor, |bytes| {
        Ok(CapacityRow {
            process_id: ProcessId::from_bytes(bytes.array()?),
            site_id: SiteId::from_bytes(bytes.array()?),
            period: bytes.u64()?,
            available_batches: bytes.u64()?,
        })
    })
}

pub(crate) fn decode_labor(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<LaborCapacityRow>, MaterialCircuitError> {
    decode_rows(cursor, |bytes| {
        Ok(LaborCapacityRow {
            site_id: SiteId::from_bytes(bytes.array()?),
            unit_id: UnitId::from_bytes(bytes.array()?),
            period: bytes.u64()?,
            available: bytes.u64()?,
        })
    })
}

pub(crate) fn decode_commitments(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<ProductionCommitment>, MaterialCircuitError> {
    decode_rows(cursor, |bytes| {
        Ok(ProductionCommitment {
            process_id: ProcessId::from_bytes(bytes.array()?),
            site_id: SiteId::from_bytes(bytes.array()?),
            period: bytes.u64()?,
            planned_batches: bytes.u64()?,
        })
    })
}

pub(crate) fn append_merchants(
    output: &mut Vec<u8>,
    rows: &[MerchantHandling],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |bytes, row| {
        bytes.extend_from_slice(&row.site_id.as_bytes());
        bytes.extend_from_slice(&row.location.canonical_bytes());
        bytes.push(row.role as u8);
        bytes.extend_from_slice(&row.capacity_id.as_bytes());
        bytes.extend_from_slice(&row.labor_unit_id.as_bytes());
    })
}

pub(crate) fn append_handling_coefficients(
    output: &mut Vec<u8>,
    rows: &[MerchantHandlingCoefficient],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |bytes, row| {
        bytes.extend_from_slice(&row.site_id.as_bytes());
        bytes.extend_from_slice(&row.good_id.as_bytes());
        bytes.extend_from_slice(&row.unit_id.as_bytes());
        bytes.extend_from_slice(&row.hours_per_unit.to_be_bytes());
    })
}

pub(crate) fn append_final_demand_principals(
    output: &mut Vec<u8>,
    rows: &[FinalDemandPrincipal],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |bytes, row| {
        bytes.extend_from_slice(&row.id.as_bytes());
        bytes.extend_from_slice(&row.location.canonical_bytes());
    })
}

pub(crate) fn decode_final_demand_principals(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<FinalDemandPrincipal>, MaterialCircuitError> {
    decode_rows(cursor, |bytes| {
        Ok(FinalDemandPrincipal {
            id: FinalDemandPrincipalId::from_bytes(bytes.array()?),
            location: EconomicLocation::from_canonical_bytes(bytes.array()?)
                .map_err(|_| MaterialCircuitError::WireEnum)?,
        })
    })
}

pub(crate) fn append_final_demand_orders(
    output: &mut Vec<u8>,
    rows: &[FinalDemandOrder],
) -> Result<(), MaterialCircuitError> {
    append_rows(output, rows, |bytes, row| {
        bytes.extend_from_slice(&row.order_id.as_bytes());
        bytes.extend_from_slice(&row.retailer_site_id.as_bytes());
        bytes.extend_from_slice(&row.demand_principal_id.as_bytes());
        bytes.extend_from_slice(&row.good_id.as_bytes());
        bytes.extend_from_slice(&row.unit_id.as_bytes());
        bytes.extend_from_slice(&row.ordered.to_be_bytes());
        bytes.extend_from_slice(&row.fulfilled.to_be_bytes());
    })
}

pub(crate) fn decode_final_demand_orders(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<FinalDemandOrder>, MaterialCircuitError> {
    decode_rows(cursor, |bytes| {
        Ok(FinalDemandOrder {
            order_id: OrderId::from_bytes(bytes.array()?),
            retailer_site_id: SiteId::from_bytes(bytes.array()?),
            demand_principal_id: FinalDemandPrincipalId::from_bytes(bytes.array()?),
            good_id: GoodId::from_bytes(bytes.array()?),
            unit_id: UnitId::from_bytes(bytes.array()?),
            ordered: bytes.u64()?,
            fulfilled: bytes.u64()?,
        })
    })
}

pub(crate) fn decode_maintenance_service(
    cursor: &mut Cursor<'_>,
) -> Result<Option<MaintenanceService>, MaterialCircuitError> {
    match cursor.u8()? {
        0 => Ok(None),
        1 => Ok(Some(MaintenanceService {
            period: cursor.u64()?,
            available_batches: cursor.u64()?,
        })),
        _ => Err(MaterialCircuitError::WireEnum),
    }
}

/// Encode one compact validated state in canonical big-endian order.
///
/// The immutable catalog is not repeated; its digest authenticates the frame.
///
/// # Errors
/// Returns the first exact state, route, row-bound, or wire-bound refusal.
pub fn encode_material_circuit_state(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<Vec<u8>, MaterialCircuitError> {
    let canonical = transition::canonical_state(catalog, state)?;
    encode_canonical_state(catalog.catalog_digest(), &canonical)
}

/// Admit one state: its canonical form, validated once, and that form's bytes. The state is what
/// [`decode_material_circuit_state`] reads from the bytes, without reading them back.
///
/// # Errors
/// As [`encode_material_circuit_state`].
pub fn admit_material_circuit_state(
    catalog: &MaterialCatalog,
    state: MaterialCircuitState,
) -> Result<(MaterialCircuitState, Vec<u8>), MaterialCircuitError> {
    let canonical = transition::canonical_owned(catalog, state)?;
    let bytes = encode_canonical_state(catalog.catalog_digest(), &canonical)?;
    debug_assert_eq!(
        decode_material_circuit_state(catalog, &bytes).as_ref(),
        Ok(&canonical),
        "an admitted state reads back from its bytes"
    );
    Ok((canonical, bytes))
}

/// As [`admit_material_circuit_state`], for a state that stays where it is.
///
/// # Errors
/// As [`encode_material_circuit_state`].
pub fn admit_in_place(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
) -> Result<Vec<u8>, MaterialCircuitError> {
    transition::admit_rows(catalog, state)?;
    let bytes = encode_canonical_state(catalog.catalog_digest(), state)?;
    debug_assert_eq!(
        decode_material_circuit_state(catalog, &bytes).as_ref(),
        Ok(&*state),
        "an admitted state reads back from its bytes"
    );
    Ok(bytes)
}

/// Put the rows of `state` in their canonical order, for whoever looks them up before the state is admitted again.
pub fn sort_circuit_state(state: &mut MaterialCircuitState) {
    transition::canonicalize_rows(state);
}

/// Write again the bytes of a state that [`admit_material_circuit_state`] answered under the catalog of
/// `catalog_digest`. The admission isn't repeated.
///
/// # Errors
/// Returns the first wire-bound refusal.
pub fn encode_admitted_circuit_state(
    catalog_digest: [u8; 32],
    admitted: &MaterialCircuitState,
) -> Result<Vec<u8>, MaterialCircuitError> {
    encode_canonical_state(catalog_digest, admitted)
}

fn encode_canonical_state(
    catalog_digest: [u8; 32],
    canonical: &MaterialCircuitState,
) -> Result<Vec<u8>, MaterialCircuitError> {
    let mut output = Vec::new();
    output.extend_from_slice(MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES);
    output.push(0);
    output.extend_from_slice(&state_version(canonical).to_be_bytes());
    output.extend_from_slice(&catalog_digest);
    output.extend_from_slice(&canonical.period.to_be_bytes());
    services::append_connections(&mut output, &canonical.service_connections)?;
    services::append_orders(&mut output, &canonical.service_orders)?;
    append_stage_capacities(&mut output, &canonical.route_stage_capacities)?;
    append_inventory(&mut output, &canonical.inventory)?;
    append_orders(&mut output, &canonical.orders)?;
    append_freight(&mut output, &canonical.freight)?;
    append_corridor_capacities(&mut output, &canonical.corridor_capacities)?;
    append_capacities(&mut output, &canonical.capacities)?;
    append_labor(&mut output, &canonical.labor)?;
    append_commitments(&mut output, &canonical.production_commitments)?;
    append_final_demand_principals(&mut output, &canonical.final_demand_principals)?;
    append_final_demand_orders(&mut output, &canonical.final_demand_orders)?;
    append_maintenance_service(&mut output, canonical.maintenance_service);
    capacity::append(&mut output, &canonical.capacity_reservations)?;
    accounting::append(&mut output, &canonical.accounting)?;
    append_techniques(&mut output, &canonical.capacity_reservations.equipment)?;
    if let crate::CircuitAccounting::Monetary(economy) = &canonical.accounting {
        if economy.financial.has_debt() {
            super::debt::append(&mut output, &economy.financial.debt_books)?;
        }
    }
    let position = &canonical.capacity_reservations.equipment;
    let tails = Tails::of(split_market(state_version(canonical)).0).1;
    if tails.sizes {
        append_machine_sizes(&mut output, &position.sizes)?;
    }
    if tails.rooms {
        append_machine_sizes(&mut output, &position.rooms)?;
    }
    if tails.years {
        append_rows(&mut output, &position.years, |b, row| {
            b.extend_from_slice(&row.process_id.as_bytes());
            for batches in row.batches {
                b.extend_from_slice(&batches.to_be_bytes());
            }
        })?;
    }
    // The share market is the frame's last tail, after every other.
    if let Some(market) = canonical.share_market() {
        super::share_market::append(&mut output, market)?;
    }
    Ok(output)
}

/// The rows of the processes' techniques and the industries' frontiers as the frame's last tail, only where there
/// are any (PER-388): the count of techniques as u32, then each row's process, step as u16, pending as u8, machine
/// factor as u64 and pending machine factor as u64; then the count of frontiers as u32 and each row's definition,
/// open steps as u16 and machines built since the last opening as u64; then the count of grounds as u32 (ADR440)
/// and each row's process and hours factor as u64.
fn append_techniques(
    output: &mut Vec<u8>,
    position: &EquipmentPosition,
) -> Result<(), MaterialCircuitError> {
    if position.techniques.is_empty()
        && position.frontiers.is_empty()
        && position.grounds.is_empty()
    {
        return Ok(());
    }
    append_rows(output, &position.techniques, |b, row| {
        b.extend_from_slice(&row.process_id.as_bytes());
        b.extend_from_slice(&row.step.to_be_bytes());
        b.push(u8::from(row.pending));
        b.extend_from_slice(&row.machine_factor_ppb.to_be_bytes());
        b.extend_from_slice(&row.pending_machine_factor_ppb.to_be_bytes());
    })?;
    append_rows(output, &position.frontiers, |b, row| {
        b.extend_from_slice(&row.definition_id.as_bytes());
        b.extend_from_slice(&row.open_steps.to_be_bytes());
        b.extend_from_slice(&row.built_since_open.to_be_bytes());
    })?;
    append_rows(output, &position.grounds, |b, row| {
        b.extend_from_slice(&row.process_id.as_bytes());
        b.extend_from_slice(&row.hours_factor_ppb.to_be_bytes());
    })
}

fn decode_techniques(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<ProcessTechnique>, MaterialCircuitError> {
    decode_rows(cursor, |bytes| {
        Ok(ProcessTechnique {
            process_id: ProcessId::from_bytes(bytes.array()?),
            step: bytes.u16()?,
            pending: match bytes.u8()? {
                0 => false,
                1 => true,
                _ => return Err(MaterialCircuitError::WireEnum),
            },
            machine_factor_ppb: bytes.u64()?,
            pending_machine_factor_ppb: bytes.u64()?,
        })
    })
}

fn decode_frontiers(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<IndustryFrontier>, MaterialCircuitError> {
    decode_rows(cursor, |bytes| {
        Ok(IndustryFrontier {
            definition_id: EquipmentDefinitionId::from_bytes(bytes.array()?),
            open_steps: bytes.u16()?,
            built_since_open: bytes.u64()?,
        })
    })
}

fn decode_grounds(cursor: &mut Cursor<'_>) -> Result<Vec<ProcessGround>, MaterialCircuitError> {
    decode_rows(cursor, |bytes| {
        Ok(ProcessGround {
            process_id: ProcessId::from_bytes(bytes.array()?),
            hours_factor_ppb: bytes.u64()?,
        })
    })
}

fn append_maintenance_service(output: &mut Vec<u8>, service: Option<MaintenanceService>) {
    output.push(u8::from(service.is_some()));
    if let Some(service) = service {
        output.extend_from_slice(&service.period.to_be_bytes());
        output.extend_from_slice(&service.available_batches.to_be_bytes());
    }
}

/// A decoded canonical state sealed to the catalog that admitted its bytes.
///
/// Only full wire admission constructs this owner. Shared access preserves its
/// admission until it is consumed to serialize the same state and catalog digest.
#[derive(Debug)]
pub struct DecodedMaterialCircuitState {
    state: MaterialCircuitState,
    catalog_digest: [u8; 32],
}

impl DecodedMaterialCircuitState {
    /// Borrow the complete admitted state without allowing its mutation.
    #[must_use]
    pub fn state(&self) -> &MaterialCircuitState {
        &self.state
    }

    /// Consume the admitted state together with its exact canonical encoding.
    ///
    /// # Errors
    /// Returns the first row-bound or wire-bound serialization refusal.
    pub fn into_state_and_canonical_bytes(
        self,
    ) -> Result<(MaterialCircuitState, Vec<u8>), MaterialCircuitError> {
        let bytes = encode_canonical_state(self.catalog_digest, &self.state)?;
        Ok((self.state, bytes))
    }
}

/// Decode one compact canonical state against its catalog.
///
/// # Errors
/// Returns the first domain, version, digest, enum, wire, order, or state refusal.
pub fn decode_material_circuit_state(
    catalog: &MaterialCatalog,
    payload: &[u8],
) -> Result<MaterialCircuitState, MaterialCircuitError> {
    Ok(decode_material_circuit_state_for_encoding(catalog, payload)?.state)
}

/// Admit canonical bytes for later encoding without repeating state validation.
///
/// The returned owner captures the catalog digest and exposes no mutable state.
/// Its consuming encoder retains the complete canonical byte comparison at the
/// caller's original boundary without admitting or cloning the state again.
///
/// # Errors
/// Returns the same domain, version, digest, enum, wire, order, or state refusal
/// as the ordinary state decoder.
pub fn decode_material_circuit_state_for_encoding(
    catalog: &MaterialCatalog,
    payload: &[u8],
) -> Result<DecodedMaterialCircuitState, MaterialCircuitError> {
    let mut cursor = Cursor::new(payload);
    if cursor.take(MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len())?
        != MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES
        || cursor.u8()? != 0
    {
        return Err(MaterialCircuitError::WireDomain);
    }
    let version = cursor.u16()?;
    let (without_market, market) = split_market(version);
    let (without_sizes, tails) = Tails::of(without_market);
    let (without_debt, debt) = split_debt(without_sizes);
    let Extensions {
        programs,
        bills,
        techniques,
        ..
    } = extensions_of(without_debt).ok_or(MaterialCircuitError::WireVersion)?;
    if cursor.array::<32>()? != catalog.catalog_digest() {
        return Err(MaterialCircuitError::WireDomain);
    }
    let mut state = MaterialCircuitState {
        period: cursor.u64()?,
        service_connections: services::decode_connections(&mut cursor)?,
        service_orders: services::decode_orders(&mut cursor)?,
        route_stage_capacities: decode_stage_capacities(&mut cursor)?,
        inventory: decode_inventory(&mut cursor)?,
        orders: decode_orders(&mut cursor)?,
        freight: decode_freight(&mut cursor)?,
        corridor_capacities: decode_corridor_capacities(&mut cursor)?,
        capacities: decode_capacities(&mut cursor)?,
        labor: decode_labor(&mut cursor)?,
        production_commitments: decode_commitments(&mut cursor)?,
        final_demand_principals: decode_final_demand_principals(&mut cursor)?,
        final_demand_orders: decode_final_demand_orders(&mut cursor)?,
        maintenance_service: decode_maintenance_service(&mut cursor)?,
        capacity_reservations: capacity::decode(&mut cursor)?,
        accounting: accounting::decode(&mut cursor, programs, bills)?,
    };
    if techniques {
        state.capacity_reservations.equipment.techniques = decode_techniques(&mut cursor)?;
        state.capacity_reservations.equipment.frontiers = decode_frontiers(&mut cursor)?;
        state.capacity_reservations.equipment.grounds = decode_grounds(&mut cursor)?;
    }
    if debt {
        let books = super::debt::decode(&mut cursor)?;
        match &mut state.accounting {
            CircuitAccounting::Monetary(economy) => economy.financial.debt_books = books,
            CircuitAccounting::PhysicalControl => {
                return Err(MaterialCircuitError::WireNoncanonical)
            }
        }
    }
    if tails.sizes {
        state.capacity_reservations.equipment.sizes = decode_machine_sizes(&mut cursor)?;
    }
    if tails.rooms {
        state.capacity_reservations.equipment.rooms = decode_machine_sizes(&mut cursor)?;
    }
    if tails.years {
        state.capacity_reservations.equipment.years = decode_rows(&mut cursor, |bytes| {
            let process_id = ProcessId::from_bytes(bytes.array()?);
            let mut batches = [0; TURNS_OF_A_YEAR];
            for turn in &mut batches {
                *turn = bytes.u64()?;
            }
            Ok(YearOfPlans {
                process_id,
                batches,
            })
        })?;
    }
    if market {
        let market = super::share_market::decode(&mut cursor)?;
        match &mut state.accounting {
            CircuitAccounting::Monetary(economy) => economy.financial.share_market = Some(market),
            CircuitAccounting::PhysicalControl => {
                return Err(MaterialCircuitError::WireNoncanonical)
            }
        }
    }
    cursor.finish()?;
    if state_version(&state) != version {
        return Err(MaterialCircuitError::WireVersion);
    }
    let canonical = transition::canonical_state(catalog, &state)?;
    if canonical != state {
        return Err(MaterialCircuitError::WireNoncanonical);
    }
    Ok(DecodedMaterialCircuitState {
        state,
        catalog_digest: catalog.catalog_digest(),
    })
}

/// Hash one compact validated canonical state.
///
/// # Errors
/// Returns the exact encoding refusal without publishing a digest.
pub fn material_circuit_state_digest(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<[u8; 32], MaterialCircuitError> {
    Ok(content_digest::sha256_of(&encode_material_circuit_state(
        catalog, state,
    )?))
}

/// Canonical bytes for one validated immutable catalog.
///
/// # Errors
/// Returns the first row-bound refusal.
pub(crate) fn catalog_bytes(
    catalog: &MaterialCatalogDefinition,
) -> Result<Vec<u8>, MaterialCircuitError> {
    super::catalog::bytes(catalog)
}

#[cfg(test)]
pub(crate) fn decode_input_coefficients(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<InputOutputCoefficient>, MaterialCircuitError> {
    decode_bounded_rows(cursor, crate::MAX_INPUT_COEFFICIENTS, |bytes| {
        Ok(InputOutputCoefficient {
            process_id: ProcessId::from_bytes(bytes.array()?),
            good_id: GoodId::from_bytes(bytes.array()?),
            unit_id: UnitId::from_bytes(bytes.array()?),
            quantity_per_batch: bytes.u64()?,
            stops: InputStop::All,
        })
    })
}

#[cfg(test)]
pub(crate) fn decode_supplier_routes(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<SupplierRoute>, MaterialCircuitError> {
    use crate::SupplierTransport;
    decode_bounded_rows(cursor, crate::MAX_SUPPLIER_ROUTES, |bytes| {
        Ok(SupplierRoute {
            buyer_site_id: SiteId::from_bytes(bytes.array()?),
            supplier_site_id: SiteId::from_bytes(bytes.array()?),
            good_id: GoodId::from_bytes(bytes.array()?),
            unit_id: UnitId::from_bytes(bytes.array()?),
            route_id: RouteId::from_bytes(bytes.array()?),
            transport_kind: match bytes.u8()? {
                1 => SupplierTransport::Local,
                2 => SupplierTransport::Staged,
                _ => return Err(MaterialCircuitError::WireEnum),
            },
        })
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CursorError {
    Truncated,
    Trailing,
}

pub(crate) struct Cursor<'a> {
    bytes: &'a [u8],
    index: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, index: 0 }
    }

    pub(crate) fn take(&mut self, length: usize) -> Result<&'a [u8], CursorError> {
        let end = self
            .index
            .checked_add(length)
            .ok_or(CursorError::Truncated)?;
        let output = self
            .bytes
            .get(self.index..end)
            .ok_or(CursorError::Truncated)?;
        self.index = end;
        Ok(output)
    }

    pub(crate) fn array<const N: usize>(&mut self) -> Result<[u8; N], CursorError> {
        self.take(N)?.try_into().map_err(|_| CursorError::Truncated)
    }

    pub(crate) fn u8(&mut self) -> Result<u8, CursorError> {
        Ok(self.array::<1>()?[0])
    }

    pub(crate) fn u16(&mut self) -> Result<u16, CursorError> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    pub(crate) fn u32(&mut self) -> Result<u32, CursorError> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    pub(crate) fn u64(&mut self) -> Result<u64, CursorError> {
        Ok(u64::from_be_bytes(self.array()?))
    }

    pub(crate) fn finish(self) -> Result<(), CursorError> {
        if self.index == self.bytes.len() {
            Ok(())
        } else {
            Err(CursorError::Trailing)
        }
    }
}

#[cfg(test)]
mod version_tests {
    use super::{
        extensions_of, split_debt, split_market, version_of, with_debt, with_market, Extensions,
        VERSIONS_WITHOUT_DEBT,
    };

    /// The extensions of `[lifecycle, programs, bills, techniques]`.
    const fn extensions([lifecycle, programs, bills, techniques]: [bool; 4]) -> Extensions {
        Extensions {
            lifecycle,
            programs,
            bills,
            techniques,
        }
    }

    #[test]
    fn each_extension_names_its_own_version_and_back() {
        let mut seen = Vec::new();
        for (lifecycle, programs, bills, versions) in [
            (false, false, false, [22, 29]),
            (true, false, false, [24, 30]),
            (false, true, false, [25, 31]),
            (true, true, false, [26, 32]),
            (false, true, true, [27, 33]),
            (true, true, true, [28, 34]),
        ] {
            for (techniques, version) in [false, true].into_iter().zip(versions) {
                let named = extensions([lifecycle, programs, bills, techniques]);
                assert_eq!(version_of(named), version);
                assert_eq!(extensions_of(version), Some(named));
                seen.push(version);
            }
        }
        // Bills carry the programs' tail, so bills without programs name the same version as with them.
        assert_eq!(version_of(extensions([false, false, true, true])), 33);
        assert_eq!(version_of(extensions([true, false, true, false])), 28);
        for unnamed in [0, 21, 23, 35, u16::MAX] {
            assert_eq!(extensions_of(unnamed), None);
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 12);
    }

    #[test]
    fn the_debt_books_and_the_share_market_each_give_every_version_one_of_its_own() {
        let mut seen = Vec::new();
        for base in VERSIONS_WITHOUT_DEBT {
            for version in [base, with_debt(base)] {
                let listed = with_market(version);
                assert_eq!(split_market(version), (version, false));
                assert_eq!(split_market(listed), (version, true));
                assert_eq!(split_debt(version), (base, version != base));
                seen.extend([version, listed]);
            }
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 48);
        assert_eq!(split_market(299), (299, false));
    }
}
