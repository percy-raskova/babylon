//! Compiled current state-frame rows: fixed widths, bounds and typed identity fields.
//! The authored definition rows this table once carried now live in the
//! immutable `MaterialCatalog`, so no current state frame emits their ids.
//!
//! Each section's row bound is the material circuit's own bound for that wire family, named by its
//! constant, so every state the circuit encodes is a state storage admits. A copied number falls
//! behind when the circuit raises a bound.
use super::{IdentityKind as K, StorageError};
use babylon_material_circuit::{
    MAX_CARRYING_STOCKS, MAX_DELIVERY_ORDERS, MAX_EQUIPMENT_CARRYING_ROWS, MAX_FREIGHT_LOTS,
    MAX_HOUSEHOLD_NEEDS, MAX_INSTALLED_EQUIPMENT_COHORTS, MAX_INVENTORY_ROWS,
    MAX_MATERIAL_CIRCUIT_ROWS, MAX_MATERIAL_ORDER_PRINCIPALS, MAX_MONETARY_ACCOUNTS,
    MAX_OWNERSHIP_CLAIMS, MAX_REPLENISHMENT_POLICIES, MAX_ROUTE_CAPACITY_MEMBERSHIPS,
    MAX_SERVICE_CONNECTIONS, MAX_SERVICE_ORDERS, MAX_STAFFING_MEMBERS, MAX_TAX_POLICIES,
};
#[derive(Clone, Copy, Debug)]
pub(super) enum FieldKind {
    Identity(K),
    Account,
    EquipmentAsset,
}
use FieldKind::{Account, EquipmentAsset, Identity};
#[derive(Clone, Copy, Debug)]
pub(super) struct Field {
    pub offset: usize,
    pub kind: FieldKind,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Layout {
    pub width: usize,
    pub maximum: usize,
    pub fields: &'static [Field],
}
macro_rules! fixed {($id:expr,$width:expr,$maximum:expr,[$(($offset:expr,$kind:expr)),*]) => {($id,Layout{width:$width,maximum:$maximum,fields:&[$(Field{offset:$offset,kind:$kind}),*]})};}
const LAYOUTS: &[(u16, Layout)] = &[
    fixed!(
        9,
        66,
        MAX_ROUTE_CAPACITY_MEMBERSHIPS,
        [(0, Identity(K::Route)), (34, Identity(K::Corridor))]
    ), // route_stage_capacities
    fixed!(
        10,
        104,
        MAX_INVENTORY_ROWS,
        [
            (0, Identity(K::Site)),
            (32, Identity(K::Good)),
            (64, Identity(K::Unit))
        ]
    ), // inventory
    fixed!(
        11,
        201,
        MAX_DELIVERY_ORDERS,
        [
            (0, Identity(K::Order)),
            (33, Identity(K::Site)),
            (65, Identity(K::Site)),
            (97, Identity(K::Good)),
            (129, Identity(K::Unit))
        ]
    ), // orders
    fixed!(
        13,
        250,
        MAX_FREIGHT_LOTS,
        [
            (0, Identity(K::FreightLot)),
            (32, Identity(K::Order)),
            (64, Identity(K::Route)),
            (114, Identity(K::Site)),
            (146, Identity(K::Site)),
            (178, Identity(K::Good)),
            (210, Identity(K::Unit))
        ]
    ), // freight
    fixed!(
        14,
        48,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Corridor))]
    ), // corridor_capacities
    fixed!(
        15,
        80,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Process)), (32, Identity(K::Site))]
    ), // capacities
    fixed!(
        16,
        80,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Site)), (32, Identity(K::Unit))]
    ), // labor
    fixed!(
        17,
        80,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Process)), (32, Identity(K::Site))]
    ), // production_commitments
    fixed!(
        20,
        38,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::FinalDemandPrincipal))]
    ), // final_demand_principals
    fixed!(
        21,
        176,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [
            (0, Identity(K::Order)),
            (32, Identity(K::Site)),
            (64, Identity(K::FinalDemandPrincipal)),
            (96, Identity(K::Good)),
            (128, Identity(K::Unit))
        ]
    ), // final_demand_orders
    fixed!(24, 49, MAX_MONETARY_ACCOUNTS, [(1, Account)]), // cash.accounts
    fixed!(
        25,
        139,
        MAX_MATERIAL_ORDER_PRINCIPALS,
        [(1, Identity(K::Order)), (34, Account), (67, Account)]
    ), // cash.purchases
    fixed!(
        26,
        131,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Shift)), (33, Account), (66, Account)]
    ), // cash.shifts
    fixed!(
        27,
        145,
        MAX_STAFFING_MEMBERS,
        [
            (0, Identity(K::StaffingMember)),
            (32, Identity(K::Site)),
            (64, Identity(K::Unit)),
            (96, Identity(K::FinalDemandPrincipal))
        ]
    ), // employment
    fixed!(
        28,
        48,
        MAX_STAFFING_MEMBERS,
        [(0, Identity(K::StaffingMember))]
    ), // member_labor
    fixed!(
        30,
        49,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(1, Identity(K::FinalDemandPrincipal))]
    ), // recurring.households
    fixed!(
        31,
        104,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [
            (0, Identity(K::FinalDemandPrincipal)),
            (32, Identity(K::Good)),
            (64, Identity(K::Unit))
        ]
    ), // recurring.household_stocks
    fixed!(
        33,
        145,
        MAX_HOUSEHOLD_NEEDS,
        [
            (0, Identity(K::FinalDemandPrincipal)),
            (32, Identity(K::Site)),
            (64, Identity(K::Good)),
            (96, Identity(K::Unit))
        ]
    ), // recurring.household_purchases
    fixed!(
        35,
        160,
        MAX_REPLENISHMENT_POLICIES,
        [
            (0, Identity(K::Site)),
            (32, Identity(K::Site)),
            (64, Identity(K::Good)),
            (96, Identity(K::Unit))
        ]
    ), // recurring.replenishment
    fixed!(
        36,
        80,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Process)), (32, Identity(K::Site))]
    ), // recurring.production
    fixed!(
        37,
        80,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Site)), (32, Identity(K::Unit))]
    ), // recurring.attendance
    fixed!(39, 81, MAX_MONETARY_ACCOUNTS, [(1, Account)]), // cost.accounts
    fixed!(
        40,
        113,
        MAX_CARRYING_STOCKS,
        [
            (1, Account),
            (33, Identity(K::Good)),
            (65, Identity(K::Unit))
        ]
    ), // cost.stocks
    fixed!(
        41,
        81,
        MAX_FREIGHT_LOTS,
        [(0, Identity(K::FreightLot)), (33, Account)]
    ), // cost.freight
    fixed!(
        42,
        81,
        MAX_OWNERSHIP_CLAIMS,
        [(1, Account), (33, Identity(K::Site))]
    ), // cost.equity
    fixed!(
        43,
        81,
        MAX_EQUIPMENT_CARRYING_ROWS,
        [(1, EquipmentAsset), (33, Identity(K::Site))]
    ), // cost.equipment
    fixed!(44, 39, MAX_MATERIAL_CIRCUIT_ROWS, [(1, Account)]), // financial.locations
    fixed!(
        45,
        73,
        MAX_OWNERSHIP_CLAIMS,
        [(0, Identity(K::Site)), (33, Account)]
    ), // financial.ownership
    fixed!(46, 66, MAX_MATERIAL_CIRCUIT_ROWS, [(0, Identity(K::Site))]), // financial.distributions
    fixed!(
        47,
        84,
        MAX_TAX_POLICIES,
        [(1, Account), (33, Identity(K::PublicAccount))]
    ), // financial.taxes
    fixed!(
        48,
        64,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::PublicAccount))]
    ), // financial.public_budgets
    fixed!(
        49,
        86,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::PublicAccount)), (33, Account)]
    ), // financial.public_allocations
    fixed!(
        50,
        121,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [
            (0, Identity(K::Contribution)),
            (41, Account),
            (73, Identity(K::Site))
        ]
    ), // financial.contributions
    fixed!(
        53,
        136,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [
            (0, Identity(K::FinalDemandPrincipal)),
            (40, Identity(K::Unit))
        ]
    ), // household_time.receipts
    fixed!(
        54,
        96,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(40, Identity(K::FinalDemandPrincipal))]
    ), // household_time.contributions
    fixed!(
        60,
        88,
        MAX_INSTALLED_EQUIPMENT_COHORTS,
        [
            (0, Identity(K::EquipmentCohort)),
            (32, Identity(K::Process))
        ]
    ), // equipment.cohorts
    fixed!(
        61,
        88,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Installation)), (32, Identity(K::Process))]
    ), // equipment.pending
    fixed!(
        65,
        48,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(8, Identity(K::Corridor))]
    ), // capacity.future_reservations
    fixed!(
        66,
        129,
        MAX_SERVICE_CONNECTIONS,
        [
            (0, Identity(K::Site)),
            (33, Account),
            (65, Identity(K::Good)),
            (97, Identity(K::Unit))
        ]
    ), // service_connections
    fixed!(
        67,
        177,
        MAX_SERVICE_ORDERS,
        [
            (0, Identity(K::Order)),
            (40, Identity(K::Site)),
            (73, Account),
            (105, Identity(K::Good)),
            (137, Identity(K::Unit))
        ]
    ), // service_orders
    fixed!(
        71,
        282,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [
            (0, Identity(K::FreightLot)),
            (32, Identity(K::Order)),
            (64, Identity(K::AidMandate)),
            (96, Identity(K::Route)),
            (146, Identity(K::FinalDemandPrincipal)),
            (178, Identity(K::FinalDemandPrincipal)),
            (210, Identity(K::Good)),
            (242, Identity(K::Unit))
        ]
    ), // aid.freight
    fixed!(
        BILLS_SECTION,
        96,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Site)), (32, Identity(K::Site))]
    ), // financial.bills (state versions 27, 28, 33 and 34)
    fixed!(
        TECHNIQUES,
        51,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Process))]
    ), // equipment.techniques: process, step u16, pending u8, machine factor u64, pending machine factor u64
    fixed!(
        FRONTIERS,
        42,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::EquipmentDefinition))]
    ), // equipment.frontiers: definition, open steps u16, built since open u64
    fixed!(
        GROUNDS,
        40,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Process))]
    ), // equipment.grounds: process, hours factor u64
    fixed!(
        SIZES,
        40,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Process))]
    ), // equipment.sizes: process, machines u64
    fixed!(
        ROOMS,
        40,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Process))]
    ), // equipment.rooms: process, machines u64
    fixed!(
        YEARS,
        32 + 8 * babylon_material_circuit::TURNS_OF_A_YEAR,
        MAX_MATERIAL_CIRCUIT_ROWS,
        [(0, Identity(K::Process))]
    ), // equipment.years: process, batches planned in each of its last thirteen turns u64
];
/// The bills between businesses (PER-393), after the public programs' tail in a state of version 27, 28, 33 or 34.
pub(super) const BILLS_SECTION: u16 = 76;
/// The rows of the processes' techniques (PER-388), after the state's other rows where its version names them:
/// after the bills where the version names those too.
pub(super) const TECHNIQUES: u16 = 77;
/// The rows of the industries' frontiers (PER-388), right after the techniques' rows wherever those are.
pub(super) const FRONTIERS: u16 = 78;
/// The rows of the processes' grounds (ADR440), right after the frontiers' rows wherever those are. It takes the
/// number after the class layer's ledger frame.
pub(super) const GROUNDS: u16 = 81;
/// The class layer's ledger frame, which ends a register of version 11 after section 73's frames. A period
/// stores it by reference: its length and SHA-256 only, the frame itself kept beside the tail (PER-412). It takes
/// the number after the public debt books (ADR362, section 79).
pub(super) const CLASS_HOURS_SECTION: u16 = 80;
/// The machines the businesses mean to have (ADR463), the state's last rows where its version names them: after the
/// public debt books where the version names those too.
pub(super) const SIZES: u16 = 82;
/// The rooms of the processes that have begun a site (D261230-a-new-site-takes-time), after the sizes.
pub(super) const ROOMS: u16 = 83;
/// The last year's plans of the processes a machine is reckoned over a year for
/// (D261230-a-machine-is-reckoned-over-a-year), after the rooms.
pub(super) const YEARS: u16 = 84;
/// The highest section a stored state names: the share market.
pub(super) const LAST_SECTION: u16 = super::market::SECTION;
pub(super) fn layout(id: u16) -> Option<Layout> {
    LAYOUTS
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, shape)| *shape)
}
pub(super) fn kind(field: Field, row: &[u8]) -> Result<K, StorageError> {
    match field.kind {
        Identity(kind) => Ok(kind),
        Account => match row.get(field.offset.checked_sub(1).ok_or(StorageError::Layout)?) {
            Some(1) => Ok(K::Site),
            Some(2) => Ok(K::FinalDemandPrincipal),
            Some(3) => Ok(K::OrganizationAccount),
            Some(4) => Ok(K::PublicAccount),
            Some(5) => Ok(K::CompanyAccount),
            _ => Err(StorageError::IdentityKind),
        },
        EquipmentAsset => match row.get(field.offset.checked_sub(1).ok_or(StorageError::Layout)?) {
            Some(0) => Ok(K::Installation),
            Some(1) => Ok(K::EquipmentCohort),
            _ => Err(StorageError::IdentityKind),
        },
    }
}
