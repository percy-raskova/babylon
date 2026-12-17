//! Original accepted offers joined to authenticated material and practice evidence.
//! This observer cannot admit actions or infer political agreement from a gift.
#[cfg(test)]
mod controls;

mod postings;

mod practice;
mod reports;
pub use reports::{opening_reports, PartnerReport};

pub use babylon_tick::material_world::MaterialWorldRegister;

#[path = "aid/audit.rs"]
mod audit;

use audit::{add, cash, one, Result, Terms};
pub use audit::{
    carry_closed_fund, disclose_closed_fund, material_disclosure, Accepted, Audit, Boundary,
    Refusal, Summary,
};
