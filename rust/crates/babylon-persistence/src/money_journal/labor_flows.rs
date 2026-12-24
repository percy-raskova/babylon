//! Scoped SQL aggregation of recorded labor and unresolved earlier work.
mod carry;
mod model;
mod query;

pub use model::{
    CountyLaborCarry, LaborAmount, LaborCarryAmount, LaborDirections, LaborFlowPage, LaborFlowRow,
};

#[cfg(test)]
mod loss_tests;
