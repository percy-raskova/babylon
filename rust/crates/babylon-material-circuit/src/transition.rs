//! Pure per-period transition for the exact routed material circuit.

pub(crate) mod merchant_admission;

pub(crate) mod outbound;

#[path = "transition/state.rs"]
mod state;

#[cfg(test)]
#[path = "transition/freight_lots_tests.rs"]
mod freight_lots_tests;

pub(crate) use state::SupplierKey;
pub(crate) use state::{
    admit_rows, canonical_owned, canonical_state, canonicalize_rows, check_order_principal_limits,
    has_duplicate, validate_route_stages, MaterialContext,
};
pub use state::{
    advance_material_circuit, advance_material_circuit_with_aid, close_material_period,
    close_material_period_with_aid, close_material_period_with_inputs,
    close_material_period_with_ordered_inputs, close_material_period_with_orders,
    close_material_period_with_portfolios, close_material_period_with_standing,
    close_material_period_with_support, ClosedMaterialPeriod, PeriodCloseInputs,
};
use state::{
    freight_lot_id, grams_per_unit, route_stages, site_node, stage_capacities, supplier_routes,
    CapacityKey, SupplyPath,
};

use crate::inventory::{credit_inventory, debit_inventory, InventoryKey, InventoryLedger};
use crate::{
    MaterialCircuitError, MaterialCircuitState, RouteId, RoutedDispatchReceipt, RoutedFreightLot,
    SiteId, UnitId,
};
use std::collections::{BTreeMap, BTreeSet};
