//! Actual productive equipment; money alone supplies no productive capacity.
mod choice;

pub(crate) mod fund;

pub(crate) mod advance;

mod ahead;
pub(crate) mod delivery;

pub(crate) mod growth;

mod installation;

mod investment;

mod makers;

pub(crate) mod mechanize;

mod opening;

mod model;

pub(crate) mod need;

mod receipts;

pub(crate) mod site;

mod surplus;

mod validation;

pub(crate) mod year;

pub use growth::{GrowthTerms, MachineSize, MoneyUse, MoneyUseReceipt};
pub use installation::equipment_installation_id;

pub(crate) use installation::{install, work_requests};

pub use advance::{
    equipment_advance_order_id, equipment_advance_return_order_id, EQUIPMENT_ADVANCE_PARTS,
};
pub use investment::equipment_purchase_order_id;

pub use opening::order_equipment_at_opening;

pub(crate) use investment::invest;

pub use model::*;

pub use receipts::*;

pub use year::{YearOfPlans, TURNS_OF_A_YEAR};

pub use site::{equipment_site_installation_id, Room, SiteTurns, MAX_SITE_TURNS};

pub(crate) use validation::{
    canonicalize, canonicalize_position, row_limits_content, validate, validate_content,
};

#[path = "equipment/lookup.rs"]
mod lookup;

use lookup::Result;
pub(crate) use lookup::{cohorts_for, position, position_mut};

use crate::{MaterialCircuitError, MaterialCircuitState, ProcessId};
