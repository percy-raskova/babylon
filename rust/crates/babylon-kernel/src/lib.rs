//! The Program 27 kernel: scalars, `Currency`, `ContentDigest`, the sim clock,
//! and the RNG service (spec §6, §9). No `unsafe`; every
//! public item is doc-commented (`RUSTDOCFLAGS='-D warnings' cargo doc` gate).

pub mod clock;
pub mod content_digest;
pub mod currency;
pub mod economic_identity;
pub mod economic_location;
pub mod geography;
pub mod grid;
mod h3_cell_id;
pub mod level;
pub mod opposition;
pub mod replay;
pub mod rng;
pub mod scalars;
pub mod shares;
pub mod tick_content_hash;
pub mod transcendental;

pub use h3_cell_id::{
    H3BoundaryDegrees, H3CellId, H3CellIdError, H3ImmediateChildren, H3ImmediateNeighbours,
};
