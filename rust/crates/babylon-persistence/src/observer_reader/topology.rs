//! Who gave hours to what in one county, and what that made of the ties between them (ADR573).
//!
//! The kept graph holds the ties and the acts, and the period's receipts hold the hours. Both are of one committed
//! period, so this is one reading of it. The full view reads all of it. The own view reads the same thing cut down to the
//! workplaces that the organization knows from the inside, and the reader does the cutting, so nothing else reaches the
//! window (UI-09).

use super::social_graph::{self, KnownTies, SocialGraph, SocialNames};
use super::{CountyClassGraph, PublicClassGraph};
use crate::economic_content::EconomicContentHandle;
use crate::identity::CampaignId;
use crate::michigan_economy;
use crate::national_household_allocation::HouseholdBudgetKey;
use crate::observer_reader::hours::{Day, Everybody, PlaceDay, Shift};
use crate::observer_reader::saved_readings::wire;
use crate::observer_reader::{
    CameOver, FrameEvidence, ObserverEconomyError, ObserverEconomyReader,
};
use babylon_graph::stable_state::StableGraphState;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use babylon_tick::labour_access;
use std::collections::{BTreeMap, BTreeSet};

/// Where the hours of a county went, and every tie among its people.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountyTopology {
    pub social: SocialGraph,
    pub day: PlaceDay,
    /// What brought the people of its groups to the movement, for each group that anything brought somebody of. `None`
    /// where the game no longer remembers it of this period.
    pub came_over: Option<BTreeMap<FinalDemandPrincipalId, CameOver>>,
}

/// A household group that the organization meets at a workplace it knows, or that gives it hours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownGroup {
    pub home: FinalDemandPrincipalId,
    /// The local name of the group's graph node.
    pub name: String,
    /// What the campaign calls a group like it.
    pub budget: Option<HouseholdBudgetKey>,
    /// The hours that its people gave the organization.
    pub given: u64,
}

/// What an organization knows of a county's topology.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnownTopology {
    pub groups: Vec<KnownGroup>,
    pub ties: KnownTies,
    /// The hours given at the workplaces it knows.
    pub shifts: Vec<Shift>,
    /// The hours held back from them by striking.
    pub struck: Vec<Shift>,
    /// Everybody in the county, as a survey tells it.
    pub here: Day,
    /// Everybody else on Earth, place by place, as the surveys tell it.
    pub everybody: Everybody,
}

/// The committed frame that a reading is of: the campaign, the period, and the hexadecimal digests of its founding and of
/// the period.
type Frame<'a> = (CampaignId, u64, &'a str, &'a str);

/// The groups that stand at a workplace of `inside`, or that gave the organization hours.
fn known_groups(ties: &KnownTies, day: &PlaceDay) -> Vec<KnownGroup> {
    let at_work: BTreeSet<_> = ties.crews.iter().map(|crew| crew.home).collect();
    day.groups
        .iter()
        .filter(|group| group.day.given > 0 || at_work.contains(&group.principal))
        .map(|group| KnownGroup {
            home: group.principal,
            name: group.name.clone(),
            budget: group.budget,
            given: group.day.given,
        })
        .collect()
}

/// The shifts at the workplaces of `inside`.
fn at(shifts: &[Shift], inside: &BTreeSet<SiteId>) -> Vec<Shift> {
    let known = shifts.iter().filter(|shift| inside.contains(&shift.site));
    known.copied().collect()
}

/// Everybody's day as the papers have it: what whole places and companies gave and got, and what a single workplace did
/// only at those of `inside`.
fn known_prices(mut everybody: Everybody, inside: &BTreeSet<SiteId>) -> Everybody {
    if let Some(prices) = &mut everybody.prices {
        prices.sites.retain(|site, _| inside.contains(site));
    }
    everybody
}

/// The regions that no goods came from in the period that the kept graph closed: a rule holds what each may send at
/// nothing. The rule runs before the period does, so the graph of its close says it of that period.
fn broken_away(
    graph: &StableGraphState,
) -> Result<BTreeSet<EconomicLocation>, ObserverEconomyError> {
    let mut regions = BTreeMap::<&str, [Option<u64>; 3]>::new();
    for (node, field, bits) in graph.rows().node_f64() {
        let of = [
            labour_access::CODE,
            labour_access::LIMITED,
            labour_access::LIMIT_GRAMS,
        ];
        if let Some(at) = of.iter().position(|name| name == field) {
            regions.entry(node).or_default()[at] = Some(super::exact_integer(*bits)?);
        }
    }
    let mut apart = BTreeSet::new();
    for region in regions.into_values() {
        let [Some(code), Some(limited), Some(grams)] = region else {
            return Err(super::REFUSED);
        };
        let mut all = ForeignCounterpart::ALL.into_iter();
        let region = all
            .find(|region| *region as u64 == code)
            .ok_or(super::REFUSED)?;
        if limited == 1 && grams == 0 {
            apart.insert(EconomicLocation::Foreign(region));
        }
    }
    Ok(apart)
}

/// What brought the people of the groups of `day` to the movement, where what the client holds of the period says it.
fn came_over(
    (campaign, tick, foundation, tick_hash): Frame<'_>,
    day: &PlaceDay,
    evidence: Option<FrameEvidence<'_>>,
) -> Result<Option<BTreeMap<FinalDemandPrincipalId, CameOver>>, ObserverEconomyError> {
    let digests = wire::digest(foundation).zip(wire::digest(tick_hash));
    let Some((evidence, (founding, hash))) = evidence.zip(digests) else {
        return Ok(None);
    };
    let every_group = match evidence.came_over_for_frame(campaign, tick, founding, hash) {
        // What the client holds is of another period.
        Err(ObserverEconomyError::SourceChanged) => None,
        read => read?,
    };
    Ok(every_group.map(|mut groups| {
        let here: BTreeSet<_> = day.groups.iter().map(|group| group.principal).collect();
        groups.retain(|home, _| here.contains(home));
        groups
    }))
}

impl ObserverEconomyReader {
    /// Read one county's class hypergraph with its topology, at an exact committed period of an observed frame.
    ///
    /// # Errors
    /// The refusals of [`Self::county_class_graph_for_frame`], and a day that doesn't add up.
    pub fn county_topology_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        county: CountyGeoid,
        (foundation, tick_hash): (&str, &str),
        evidence: Option<FrameEvidence<'_>>,
    ) -> Result<(CountyClassGraph, CountyTopology), ObserverEconomyError> {
        let frame = (campaign, tick, foundation, tick_hash);
        let mut day = self.day_of(frame, county, evidence)?;
        let came_over = came_over(frame, &day, evidence)?;
        self.county_graph_for_frame(frame, |graph, expected| {
            let everybody = std::mem::take(&mut day.everybody);
            day.everybody = everybody.where_these_left(broken_away(graph)?);
            let (stored, strikes) = social_graph::rows(graph, county)?;
            let classes = super::full_reading(county, &stored, expected)?;
            let names = names_of(expected);
            let social = social_graph::read(county, &stored, &strikes, tick, &names)?;
            let topology = CountyTopology {
                social,
                day,
                came_over,
            };
            Ok((classes, topology))
        })
    }

    /// Read one county's public statistics, with the part of its topology that runs through the workplaces of `inside`.
    ///
    /// # Errors
    /// The refusals of [`Self::county_topology_for_frame`].
    pub fn county_known_topology_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        county: CountyGeoid,
        (foundation, tick_hash): (&str, &str),
        (inside, evidence): (&BTreeSet<SiteId>, Option<FrameEvidence<'_>>),
    ) -> Result<(PublicClassGraph, KnownTopology), ObserverEconomyError> {
        let frame = (campaign, tick, foundation, tick_hash);
        let mut day = self.day_of(frame, county, evidence)?;
        self.county_graph_for_frame(frame, |graph, expected| {
            let everybody = std::mem::take(&mut day.everybody);
            day.everybody = everybody.where_these_left(broken_away(graph)?);
            let (stored, strikes) = social_graph::rows(graph, county)?;
            let classes = super::public_reading(county, &stored, expected)?;
            let names = names_of(expected);
            let ties = social_graph::known(county, &stored, &strikes, tick, (&names, inside))?;
            let known = KnownTopology {
                groups: known_groups(&ties, &day),
                ties,
                shifts: at(&day.shifts, inside),
                struck: at(&day.struck, inside),
                here: day.here,
                everybody: known_prices(day.everybody, inside),
            };
            Ok((classes, known))
        })
    }

    /// The county's day, from what the client already holds of the period. Without that it takes the books of the whole
    /// world, which is slow.
    fn day_of(
        &self,
        (campaign, tick, foundation, tick_hash): Frame<'_>,
        county: CountyGeoid,
        evidence: Option<FrameEvidence<'_>>,
    ) -> Result<PlaceDay, ObserverEconomyError> {
        let digests = wire::digest(foundation).zip(wire::digest(tick_hash));
        if let Some((evidence, (founding, hash))) = evidence.zip(digests) {
            match evidence.county_day_for_frame(campaign, tick, county, founding, hash) {
                Ok(Some(day)) => return Ok(day),
                // It holds no hours, or it is of another period.
                Ok(None) | Err(ObserverEconomyError::SourceChanged) => {}
                Err(refusal) => return Err(refusal),
            }
        }
        self.with_committed_receipts(campaign, tick, &mut None, |cursor, _, source| {
            let founding = source.identity.foundation_digest();
            let hash = *source.identity.tick_content_hash().as_bytes();
            if michigan_economy::digest_hex(&founding) != foundation
                || michigan_economy::digest_hex(&hash) != tick_hash
            {
                return Err(ObserverEconomyError::SourceChanged);
            }
            cursor.county_day_for_frame(campaign, tick, county, founding, hash)
        })
    }
}

fn names_of(expected: &EconomicContentHandle) -> SocialNames {
    let scope = expected.foundation_graph().scenario_scope();
    SocialNames::of(scope, expected.economic_catalog())
}
