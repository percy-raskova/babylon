//! What the country gets from each region abroad (ADR392), on the organizer's snapshot: what each region sent in
//! the last closed period and, for a region that a rule limits, how life at home stood in its last open period.
//!
//! Every figure is public: customs count what crosses the border, and the counties' employment and prices are
//! published. Where households stand is not, so the page does not carry it.

use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_tick::labour_access;
use serde::{Deserialize, Serialize};

use crate::runtime_session::RuntimeSessionErrorCode;

type Result<T> = std::result::Result<T, RuntimeSessionErrorCode>;

/// Life at home in one closed period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HomeMeasures {
    /// The counties' people at work.
    pub at_work: u64,
    /// What a person's needed goods cost, in millionths of the currency unit; 0 where nobody asked a shop for any.
    pub needs_price_micros: u64,
    /// The imperial rent of every class of the country, in millionths of an hour.
    pub rent_micro_hours: u64,
}

/// A region's limit: when it began, and how things stood in the region's last open period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionLoss {
    /// The first period of the limit.
    pub since: u64,
    /// The grams the region sent in the period before it.
    pub open_grams: u64,
    /// Life at home in that period.
    pub home: HomeMeasures,
}

/// One region abroad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionAbroad {
    /// The region, a foreign location.
    pub region: EconomicLocation,
    /// The grams of goods it sent the country in the last closed period.
    pub shipped_grams: u64,
    /// The limit on it, while one stands.
    pub loss: Option<RegionLoss>,
}

/// What the country gets from abroad as a period closed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbroadPage {
    pub period: u64,
    /// Life at home as the period closed.
    pub home: HomeMeasures,
    /// The regions in wire order.
    pub regions: Vec<RegionAbroad>,
}

/// The stored whole number of a node's field.
fn whole(graph: &impl GraphSubstrate, node: NodeId, field: &str) -> Result<u64> {
    let value = graph
        .node_attribute(node, field)
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    if value.fract() != 0.0 || !(0.0..=9.0e15).contains(&value) {
        return Err(RuntimeSessionErrorCode::StorageRefused);
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked above to be a whole number in the exact range of a real"
    )]
    let whole = value as u64;
    Ok(whole)
}

fn region(graph: &impl GraphSubstrate, node: NodeId) -> Result<RegionAbroad> {
    let read = |field| whole(graph, node, field);
    let code = read(labour_access::CODE)?;
    let region = ForeignCounterpart::ALL
        .into_iter()
        .find(|region| *region as u64 == code)
        .ok_or(RuntimeSessionErrorCode::StorageRefused)?;
    let since = read(labour_access::LIMITED_SINCE)?;
    let loss = if since == 0 {
        None
    } else {
        Some(RegionLoss {
            since,
            open_grams: read(labour_access::OPEN_GRAMS)?,
            home: HomeMeasures {
                at_work: read(labour_access::OPEN_AT_WORK)?,
                needs_price_micros: read(labour_access::OPEN_NEEDS_PRICE)?,
                rent_micro_hours: read(labour_access::OPEN_RENT)?,
            },
        })
    };
    Ok(RegionAbroad {
        region: EconomicLocation::Foreign(region),
        shipped_grams: read(labour_access::SHIPPED_GRAMS)?,
        loss,
    })
}

/// Read the page from the graph as `period` closed. None where the world has no region abroad on its graph.
///
/// # Errors
/// `StorageRefused` for a node whose fields do not read as the engine writes them.
pub(crate) fn read(graph: &impl GraphSubstrate, period: u64) -> Result<Option<AbroadPage>> {
    let mut regions = graph
        .nodes(labour_access::REGION)
        .into_iter()
        .map(|node| region(graph, node))
        .collect::<Result<Vec<_>>>()?;
    let countries = graph.nodes(labour_access::COUNTRY);
    let [country] = countries[..] else {
        return if regions.is_empty() && countries.is_empty() {
            Ok(None)
        } else {
            Err(RuntimeSessionErrorCode::StorageRefused)
        };
    };
    regions.sort_by_key(|row| row.region);
    let rent = graph
        .nodes("CLASS_BODY")
        .into_iter()
        .map(|body| whole(graph, body, "class-body/imperial-rent"))
        .try_fold(0_u64, |total, rent| {
            total
                .checked_add(rent?)
                .ok_or(RuntimeSessionErrorCode::StorageRefused)
        })?;
    Ok(Some(AbroadPage {
        period,
        home: HomeMeasures {
            at_work: whole(graph, country, labour_access::AT_WORK)?,
            needs_price_micros: whole(graph, country, labour_access::NEEDS_PRICE)?,
            rent_micro_hours: rent,
        },
        regions,
    }))
}
