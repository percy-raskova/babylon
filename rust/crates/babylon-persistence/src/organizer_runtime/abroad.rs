//! What the country gets from each region abroad (ADR392), on the organizer's snapshot: what each region sent in
//! the last closed period and, for a region that a rule limits, how life at home stood in its last open period.
//!
//! Customs count what crosses the border, the counties' employment and prices are published, and so are hours, wages
//! and shortages abroad: those figures are public. What a movement abroad fields against the police is not, and a client
//! shows it in the full view alone. Where households at home stand is not on the page.

use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::opposition::Sides;
use babylon_tick::labour_access::{self, Cause, Holder};
use serde::{Deserialize, Serialize};
use std::result::Result as StdResult;

use crate::observer_reader::ClassRelation;
use crate::runtime_session::RuntimeSessionErrorCode;

type Result<T> = StdResult<T, RuntimeSessionErrorCode>;

/// The two relations whose people work for a wage, by the ordinal a class body stores.
const WAGE_SELLING: [u64; 2] = [
    ClassRelation::Proletariat.ordinal(),
    ClassRelation::LabourAristocracy.ordinal(),
];

/// Life at home in one closed period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HomeMeasures {
    /// The counties' people at work.
    pub at_work: u64,
    /// What a person paid for the needed goods that came, in millionths of the currency unit.
    pub needs_paid_micros: u64,
    /// The counties' people who went without a needed good.
    pub went_without: u64,
    /// The imperial rent of every class of the country, in hours.
    pub rent_hours: u64,
}

/// The country's work for a wage in one closed period, as the class rules read it (ADR425).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WageWork {
    /// The hours that people who work for a wage gave, on the clock and at home with it.
    pub given: u64,
    /// The hours their pay commands at the world's average pay of an hour given.
    pub commanded: u64,
}

/// Who holds a region's government (ADR333 W4, ADR334 V1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegionHolder {
    /// Its own owners, a core or a rival state.
    OwnOwners,
    /// Rulers on a cut of what leaves the country.
    RulersOnACut,
    /// Its working people, through their movement.
    WorkingPeople,
}

/// What tipped a region that broke away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BreakCause {
    /// Its own movement.
    Movement,
    /// The hours that revolutions abroad sent its movement.
    RevolutionsAbroad,
    /// Its government could no longer pay the police it had.
    Instability,
}

/// How a region's people stand with the order in the last closed period, in hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionStanding {
    pub holder: RegionHolder,
    /// The hours its people gave on the clock.
    pub hours_given: u64,
    /// The hours their wages brought back, nobody counted for more than they gave.
    pub hours_back: u64,
    /// The hours that those of them who are paid past what they gave got beyond it, at the world's average pay.
    pub hours_beyond: u64,
    /// Of the goods they needed, at the prices shops posted, the part they went without, in basis points.
    pub needs_unmet_bps: u64,
    /// The hours its movement's own members gave. Not public.
    pub movement_hours: u64,
    /// Those given by the members whom hours sent from abroad ever brought. Not public.
    pub helped_hours: u64,
    /// The hours that movements holding other regions sent it, to win people over. Not public.
    pub aid_hours: u64,
    /// The hours of police that its government's taxes paid for. Not public.
    pub police_hours: u64,
}

impl RegionStanding {
    /// The region's rulers against its movement (ADR420 R3): police hours times the hours back against the
    /// movement's hours times the hours given. Where B leads, a region whose rulers live on a cut breaks away
    /// (`imperial-rent/labour-access`). Hours back never count for more than the hours given, as in that rule.
    #[must_use]
    pub const fn sides(&self) -> Sides {
        let back = if self.hours_back < self.hours_given {
            self.hours_back
        } else {
            self.hours_given
        };
        Sides {
            a: self.police_hours as u128 * back as u128,
            b: self.movement_hours as u128 * self.hours_given as u128,
        }
    }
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
    /// What tipped it. Absent where a card or a mod shut the region without a break.
    pub cause: Option<BreakCause>,
}

/// One region abroad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionAbroad {
    /// The region, a foreign location.
    pub region: EconomicLocation,
    /// The grams of goods it sent the country in the last closed period.
    pub shipped_grams: u64,
    pub standing: RegionStanding,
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
    /// The country's work for a wage as the period closed.
    pub wage_work: WageWork,
    /// The regions in wire order.
    pub regions: Vec<RegionAbroad>,
}

/// The stored whole number of a node's field.
pub(super) fn whole(graph: &impl GraphSubstrate, node: NodeId, field: &str) -> Result<u64> {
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
                needs_paid_micros: read(labour_access::OPEN_NEEDS_PAID)?,
                went_without: read(labour_access::OPEN_WENT_WITHOUT)?,
                rent_hours: read(labour_access::OPEN_RENT)?,
            },
            cause: match read(labour_access::CAUSE)? {
                0 => None,
                code => Some(
                    match Cause::from_code(code).ok_or(RuntimeSessionErrorCode::StorageRefused)? {
                        Cause::Movement => BreakCause::Movement,
                        Cause::RevolutionsAbroad => BreakCause::RevolutionsAbroad,
                        Cause::Instability => BreakCause::Instability,
                    },
                ),
            },
        })
    };
    let holder = match Holder::from_code(read(labour_access::HOLDER)?)
        .ok_or(RuntimeSessionErrorCode::StorageRefused)?
    {
        Holder::OwnOwners => RegionHolder::OwnOwners,
        Holder::RulersOnACut => RegionHolder::RulersOnACut,
        Holder::WorkingPeople => RegionHolder::WorkingPeople,
    };
    Ok(RegionAbroad {
        region: EconomicLocation::Foreign(region),
        standing: RegionStanding {
            holder,
            hours_given: read(labour_access::HOURS_GIVEN)?,
            hours_back: read(labour_access::HOURS_BACK)?,
            hours_beyond: read(labour_access::HOURS_BEYOND)?,
            needs_unmet_bps: read(labour_access::NEEDS_UNMET_BPS)?,
            movement_hours: read(labour_access::MOVEMENT_HOURS)?,
            helped_hours: read(labour_access::MEMBERS_BY_HELP)?
                .checked_mul(read(labour_access::MEMBER_HOURS)?)
                .ok_or(RuntimeSessionErrorCode::StorageRefused)?,
            aid_hours: read(labour_access::AID_HOURS)?,
            police_hours: read(labour_access::POLICE_HOURS)?,
        },
        shipped_grams: read(labour_access::SHIPPED_GRAMS)?,
        loss,
    })
}

/// The imperial rent of every class of the country, and its work for a wage, summed over the class bodies.
fn labour_at_home(graph: &impl GraphSubstrate) -> Result<(u64, WageWork)> {
    let add = |total: &mut u64, body, field| {
        *total = total
            .checked_add(whole(graph, body, field)?)
            .ok_or(RuntimeSessionErrorCode::StorageRefused)?;
        Ok(())
    };
    let (mut rent, mut work) = (0, WageWork::default());
    for body in graph.nodes("CLASS_BODY") {
        add(&mut rent, body, "class-body/imperial-rent")?;
        // The other relations hold nobody who is paid a wage: people who work for themselves have no pay to read.
        if WAGE_SELLING.contains(&whole(graph, body, "class-body/relation")?) {
            add(&mut work.given, body, "class-body/hours-given")?;
            add(&mut work.commanded, body, "class-body/hours-commanded")?;
        }
    }
    Ok((rent, work))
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
    let (rent, wage_work) = labour_at_home(graph)?;
    Ok(Some(AbroadPage {
        period,
        home: HomeMeasures {
            at_work: whole(graph, country, labour_access::AT_WORK)?,
            needs_paid_micros: whole(graph, country, labour_access::NEEDS_PAID)?,
            went_without: whole(graph, country, labour_access::WENT_WITHOUT)?,
            rent_hours: rent,
        },
        wage_work,
        regions,
    }))
}

#[cfg(test)]
mod tests {
    use babylon_graph::memory::MemoryGraph;

    use super::*;

    /// A class body with its given and commanded hours and its rent; a body without a field it needs is refused.
    fn body(graph: &mut MemoryGraph, relation: ClassRelation, hours: [f64; 3]) {
        let node = graph.add_node("CLASS_BODY").expect("a node");
        for (field, value) in [
            "class-body/hours-given",
            "class-body/hours-commanded",
            "class-body/imperial-rent",
        ]
        .into_iter()
        .zip(hours)
        {
            graph.update_node(node, field, value).expect("a field");
        }
        let ordinal = f64::from(u32::try_from(relation.ordinal()).expect("six relations"));
        graph
            .update_node(node, "class-body/relation", ordinal)
            .expect("a field");
    }

    #[test]
    fn the_countrys_wage_work_leaves_out_those_who_are_paid_no_wage_and_its_rent_leaves_out_nobody()
    {
        let mut graph = MemoryGraph::new();
        for _ in 0..2 {
            body(&mut graph, ClassRelation::Proletariat, [10.0, 7.0, 0.0]);
            body(
                &mut graph,
                ClassRelation::LabourAristocracy,
                [180.0, 400.0, 220.0],
            );
            body(&mut graph, ClassRelation::Ownership, [30.0, 0.0, 0.0]);
            body(&mut graph, ClassRelation::LabourReserve, [0.0; 3]);
        }
        let work = WageWork {
            given: 380,
            commanded: 814,
        };
        assert_eq!(labour_at_home(&graph), Ok((440, work)));
        graph.add_node("CLASS_BODY").expect("a node");
        assert_eq!(
            labour_at_home(&graph),
            Err(RuntimeSessionErrorCode::StorageRefused),
            "a body that isn't written yet is not read as nothing"
        );
    }
}
