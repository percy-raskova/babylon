//! The farmland of the country and of the regions abroad (ADR440), on the organizer's snapshot: how much soil each
//! place has left, what its last harvest took, and what of that went into food for the other side of the border.
//!
//! A soil survey, farm output and customs are all published, so every figure here is public.

use babylon_graph::substrate::GraphSubstrate;
use babylon_tick::farmland;
use serde::{Deserialize, Serialize};
use std::result::Result as StdResult;

use super::abroad;
use crate::runtime_session::RuntimeSessionErrorCode;

type Result<T> = StdResult<T, RuntimeSessionErrorCode>;

/// One place's farmland as a period closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandPlace {
    /// The state's FIPS code, 72 for Puerto Rico and the Virgin Islands, or 100 and the region's code.
    pub code: u64,
    pub acres: u64,
    /// The soil, and the most it can come back to, against the day the game opened, in parts per billion.
    pub soil_ppb: u64,
    pub ceiling_ppb: u64,
    /// The hours a batch of food takes there against the opening's, in parts per billion.
    pub hours_factor_ppb: u64,
    /// The soil that comes back in a year, in tons.
    pub bearable_tons: u64,
    /// The tons of soil its fields lost in the period, and those of them lost for food sent across the country's border.
    pub tons_lost: u64,
    pub tons_lost_for_others: u64,
    /// The food its farms made in the period, in units.
    pub made: u64,
    /// The units of food that the organization's members grew by hand on common land there, and what their work
    /// put back: the tons of soil, and the acres whose wear it undid (ADR441).
    pub common_food: u64,
    pub tons_kept: u64,
    pub acres_kept: u64,
}

/// The farmland as a period closed, by code: the country's places first, then the regions abroad.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandPage {
    pub period: u64,
    pub places: Vec<LandPlace>,
}

impl LandPlace {
    /// Whether the land is abroad.
    #[must_use]
    pub const fn abroad(&self) -> bool {
        self.code > farmland::ABROAD
    }
}

/// Read the page from the graph as `period` closed. None where the world has no farmland on its graph.
///
/// # Errors
/// `StorageRefused` for a node whose fields do not read as the engine and the rules write them.
pub(crate) fn read(graph: &impl GraphSubstrate, period: u64) -> Result<Option<LandPage>> {
    let mut places = graph
        .nodes(farmland::LAND)
        .into_iter()
        .map(|node| {
            let read = |field| abroad::whole(graph, node, field);
            let acres = read(farmland::ACRES)?;
            Ok(LandPlace {
                code: read(farmland::CODE)?,
                acres,
                soil_ppb: read(farmland::SOIL)?,
                ceiling_ppb: read(farmland::CEILING)?,
                hours_factor_ppb: read(farmland::HOURS_FACTOR)?,
                bearable_tons: acres
                    .checked_mul(read(farmland::BEARABLE_POUNDS)?)
                    .ok_or(RuntimeSessionErrorCode::StorageRefused)?
                    / 2_000,
                tons_lost: read(farmland::TONS_LOST)?,
                tons_lost_for_others: read(farmland::TONS_LOST_FOR_OTHERS)?,
                made: read(farmland::MADE)?,
                common_food: read(farmland::COMMON_FOOD)?,
                tons_kept: read(farmland::TONS_KEPT)?,
                acres_kept: read(farmland::ACRES_KEPT)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    places.sort_unstable_by_key(|place| place.code);
    Ok((!places.is_empty()).then_some(LandPage { period, places }))
}
