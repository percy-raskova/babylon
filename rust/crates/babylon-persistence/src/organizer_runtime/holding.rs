//! Who holds the organization's county (ADR521): three counts, each of the order's side against the
//! movement's in one unit. They are shown and change nothing.
//!
//! Every figure is the period's own. The hours of police are those its office paid for, which can be
//! fewer than the county granted ([`babylon_tick::material_world::CityPdRegister::paid_time`]), and the organization's hours are the ones
//! the class orientation weighs ([`Movement::read`]). The page keeps no holder of its own: until the
//! counts take effect the county is the order's, and a tie leaves it there.

use crate::runtime_session::RuntimeSessionErrorCode;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, AidOutcome, FinalDemandPrincipalId, GoodId, HouseholdConsumptionReceipt, UnitId,
    WithheldReceipt,
};
use babylon_practice_contract::{
    OrganizationCareFacts, OrganizerConfig, OrganizerState, StateForces,
};
use babylon_tick::class_orientation::{self, Movement};
use babylon_tick::homes;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, RuntimeSessionErrorCode>;

/// A side of a count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HoldingSide {
    /// The State, the owners and the shops they run.
    Order,
    /// The organization and what it runs.
    Movement,
}

/// One count: what each side has of the same thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HoldingCount {
    #[serde(with = "super::decimal_i128")]
    pub order: i128,
    #[serde(with = "super::decimal_i128")]
    pub movement: i128,
}

/// Who went without care in the period, and what follows where our members don't come.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShortOfCare {
    /// The person-days of care that the paid providers left unmet, and those of them that the members' program gave.
    pub unmet: u64,
    pub given: u64,
    /// The homes that joined where they live, and how many of them leave where as much is short in a period and nobody of
    /// ours comes.
    pub homes: u64,
    pub homes_let_down: u64,
}

impl HoldingCount {
    /// The side with more. A tie stays with the order, which holds the county as a campaign opens.
    #[must_use]
    pub const fn leader(self) -> HoldingSide {
        if self.movement > self.order {
            HoldingSide::Movement
        } else {
            HoldingSide::Order
        }
    }
}

/// How the first two counts settle a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// One side leads both.
    Held(HoldingSide),
    /// Each side leads one.
    Split,
}

/// The three counts of the organization's county as a period closed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HoldingPage {
    pub period: u64,
    /// The county, by its five-digit code.
    pub county: String,
    /// Who can walk in: the hours of police the county paid for, against the hours the organization's members
    /// who are with the movement gave.
    pub hours: HoldingCount,
    /// The hours all its members gave, with the movement or not. Absent where all of them count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_hours: Option<u64>,
    /// Who keeps people alive: the person-days of food people of the county ate that the order's shops and
    /// programs brought, against those the organization brought or grew on common land. Absent before a period has
    /// closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub food: Option<HoldingCount>,
    /// The person-days of care people of the county got from the order's providers, against those the members' program
    /// gave. It belongs to who keeps people alive, and is shown beside the food without settling anything yet. Absent
    /// where the members have no program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub care: Option<HoldingCount>,
    /// Who went without care. Absent where the members have no program, or before a period has closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_of_care: Option<ShortOfCare>,
    /// Who gets paid, in micros: the taxes taken from people of the county and the rent they paid, against the
    /// dues members paid and the rent strikers kept back. Absent before a period has closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub money: Option<HoldingCount>,
}

impl HoldingPage {
    /// Who holds the county by the first two counts: the third follows them. Absent before a period has closed.
    #[must_use]
    pub fn hold(&self) -> Option<Hold> {
        let (hours, food) = (self.hours.leader(), self.food?.leader());
        Some(if hours == food {
            Hold::Held(hours)
        } else {
            Hold::Split
        })
    }
}

/// What the counts take from the receipts of the period that closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HoldingReceipts {
    /// The food people of the county ate, and the part of it the organization brought them or grew on common land, in
    /// person-days.
    eaten: u64,
    brought: u64,
    /// The care they got from paid providers and from the members' program, in person-days. None where there is none.
    care: Option<Care>,
    /// The taxes collected from people of the county, in micros.
    taxes: i128,
    withheld: Vec<WithheldReceipt>,
}

/// The care of the people of the county in a period, in person-days.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Care {
    paid: u64,
    given: u64,
    /// What each household group needed, and what the paid providers left unmet of it.
    groups: Vec<OrganizationCareFacts>,
}

/// The five-digit code of the county the organization works in.
fn county_of(config: &OrganizerConfig) -> Option<String> {
    let county = config.election.as_ref()?.county()?;
    String::from_utf8(county.to_vec()).ok()
}

/// The county the organization works in, as a place.
pub(super) fn county(config: &OrganizerConfig) -> Option<EconomicLocation> {
    format!("county:{}", county_of(config)?).parse().ok()
}

impl HoldingReceipts {
    /// The figures of `receipts` for the people who live in the organization's county. None where the campaign
    /// names no county or no food of its aid partners, or a sum does not fit.
    pub(super) fn of(
        register: &MaterialWorldRegister,
        receipts: &MaterialTickReceipts,
    ) -> Option<Self> {
        let config = register.organizer_config()?;
        let home = county(config)?;
        let people: BTreeSet<FinalDemandPrincipalId> = register
            .state()
            .final_demand_principals
            .iter()
            .filter(|row| row.location == home)
            .map(|row| row.id)
            .collect();
        let food: BTreeSet<([u8; 32], [u8; 32])> = config
            .aid_bindings
            .iter()
            .flat_map(|binding| &binding.report_sharing.food)
            .map(|row| (row.good_id, row.unit_id))
            .collect();
        if food.is_empty() {
            return None;
        }
        let is_food = |row: &HouseholdConsumptionReceipt| {
            food.contains(&(row.good_id.as_bytes(), row.unit_id.as_bytes()))
        };
        let eaten = receipts
            .household_consumption
            .iter()
            .filter(|row| people.contains(&row.principal_id) && is_food(row))
            .try_fold(0_u64, |sum, row| sum.checked_add(row.consumed_quantity))?;
        let brought = receipts
            .aid
            .iter()
            .filter(|row| {
                row.outcome == AidOutcome::Granted
                    && people.contains(&row.recipient)
                    && food.contains(&(row.good_id.as_bytes(), row.unit_id.as_bytes()))
            })
            .try_fold(0_u64, |sum, row| sum.checked_add(row.quantity))?;
        // The food its members grew on common land (ADR441) reaches the neighbors as they eat.
        let brought = receipts
            .common_harvests
            .iter()
            .filter(|row| {
                people.contains(&row.household)
                    && food.contains(&(row.good_id.as_bytes(), row.unit_id.as_bytes()))
            })
            .try_fold(brought, |sum, row| sum.checked_add(row.quantity))?;
        let taxes = receipts
            .taxes
            .iter()
            .filter(
                |row| matches!(row.payer, AccountId::Household(payer) if people.contains(&payer)),
            )
            .try_fold(0_i128, |sum, row| {
                sum.checked_add(row.collected.micro_units())
            })?;
        Some(Self {
            eaten,
            brought,
            care: care(config, receipts, &people),
            taxes,
            withheld: receipts.withheld.clone(),
        })
    }
}

/// The care that `people` got in the period from the paid providers and from the members' program. None where the campaign
/// has no care program, or a sum does not fit.
fn care(
    config: &OrganizerConfig,
    receipts: &MaterialTickReceipts,
    people: &BTreeSet<FinalDemandPrincipalId>,
) -> Option<Care> {
    let care = config.organization?.care?;
    let is_care = |good: GoodId, unit: UnitId| {
        (good.as_bytes(), unit.as_bytes()) == (care.good_id, care.unit_id)
    };
    let served: Vec<_> = receipts
        .household_services
        .iter()
        .filter(|row| people.contains(&row.principal_id) && is_care(row.good_id, row.unit_id))
        .collect();
    let paid = served
        .iter()
        .try_fold(0_u64, |sum, row| sum.checked_add(row.satisfied_quantity))?;
    let given = receipts
        .common_harvests
        .iter()
        .filter(|row| people.contains(&row.household) && is_care(row.good_id, row.unit_id))
        .try_fold(0_u64, |sum, row| sum.checked_add(row.quantity))?;
    let groups = served
        .iter()
        .map(|row| OrganizationCareFacts {
            household: row.principal_id.as_bytes(),
            homes: 0,
            unpaid_homes: 0,
            needed: row.required_quantity,
            // What the members gave is still in it: this is what is short where they don't come.
            short: row.unmet_quantity,
            given: 0,
            price_micros: 0,
        })
        .collect();
    Some(Care {
        paid,
        given,
        groups,
    })
}

/// Who went without care in the period, for the organization whose `state` it closed on.
fn short_of_care(state: &OrganizerState, care: &Care) -> Result<ShortOfCare> {
    let refused = RuntimeSessionErrorCode::StorageRefused;
    let short = care
        .groups
        .iter()
        .try_fold(0_u64, |sum, row| sum.checked_add(row.short))
        .ok_or(refused)?;
    let (homes, homes_let_down) = match &state.organization {
        Some(book) => babylon_practice_contract::homes_let_down(&book.roster, &care.groups)
            .map_err(|_| refused)?,
        None => (0, 0),
    };
    Ok(ShortOfCare {
        unmet: short,
        given: care.given.min(short),
        homes,
        homes_let_down,
    })
}

/// The rent landlords of `county` collected in the period and the rent strikers kept back, in micros.
fn rents(graph: &impl GraphSubstrate, county: &str) -> Result<(i128, i128)> {
    let refused = |_| RuntimeSessionErrorCode::StorageRefused;
    let code: f64 = county
        .parse()
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    let [mut paid, mut kept] = [0_i128; 2];
    for landlord in graph.nodes(homes::LANDLORD) {
        let count = |field| graph.node_attribute(landlord, field).map_err(refused);
        if count(homes::LANDLORD_COUNTY)?.to_bits() != code.to_bits() {
            continue;
        }
        let money = |field| {
            graph
                .node_attribute_currency(landlord, field)
                .map(Currency::micro_units)
                .map_err(refused)
        };
        let striking = super::abroad::whole(graph, landlord, homes::LANDLORD_STRIKING)?;
        let kept_here = money(homes::LANDLORD_SITTING_RENT)?
            .checked_mul(i128::from(striking))
            .ok_or(RuntimeSessionErrorCode::StorageRefused)?;
        paid = paid
            .checked_add(money(homes::LANDLORD_COLLECTED)?)
            .ok_or(RuntimeSessionErrorCode::StorageRefused)?;
        kept = kept
            .checked_add(kept_here)
            .ok_or(RuntimeSessionErrorCode::StorageRefused)?;
    }
    Ok((paid, kept))
}

/// How many people of each household group with a member the class rules count with the movement. None are before a
/// period has closed.
fn with_the_movement(
    session: &MaterialReplaySession<HypergraphStore>,
    movement: &Movement,
) -> Result<BTreeMap<FinalDemandPrincipalId, u64>> {
    let refused = RuntimeSessionErrorCode::StorageRefused;
    let graph = session.graph_session().graph();
    let resolver = session.graph_session().stable_resolver();
    session
        .labor()
        .households()
        .iter()
        .filter(|row| movement.gave.crews.contains_key(&row.principal()))
        .map(|row| {
            let StableElementKey::Node { local_name, .. } = row.subject() else {
                return Err(refused);
            };
            let node = resolver
                .node_handle_by_local_name(local_name)
                .map_err(|_| refused)?;
            let with = class_orientation::with_the_movement(graph, node).map_err(|_| refused)?;
            Ok((row.principal(), with))
        })
        .collect()
}

/// The page of the organization's county as `register` closed `period`. `closed` holds the figures of that
/// period's receipts and `dues` what its members paid in it. None where the campaign has no county, no City PD or
/// no organization book.
///
/// # Errors
/// `StorageRefused` for a payment or a landlord that does not read as the engine writes it.
pub(super) fn read(
    session: &MaterialReplaySession<HypergraphStore>,
    period: u64,
    closed: Option<&HoldingReceipts>,
    dues: i128,
) -> Result<Option<HoldingPage>> {
    let refused = RuntimeSessionErrorCode::StorageRefused;
    let (register, graph) = (session.material(), session.graph_session().graph());
    let (Some(config), Some(state), Some(pd)) = (
        register.organizer_config(),
        register.organizer_state(),
        register.city_pd(),
    ) else {
        return Ok(None);
    };
    let Some(county) = county_of(config) else {
        return Ok(None);
    };
    let withheld = closed.map_or(&[][..], |closed| &closed.withheld);
    // The forces' own detentions are no part of the hours the members gave.
    let Some(movement) = Movement::read(
        state,
        register.organizer_journal(),
        None,
        &StateForces::default(),
        withheld,
    ) else {
        return Ok(None);
    };
    let police = pd.paid_time(register.state()).map_err(|_| refused)?;
    let (food, money) = match closed.filter(|_| period > 0) {
        None => (None, None),
        Some(closed) => {
            let (rent, kept) = rents(graph, &county)?;
            (
                Some(HoldingCount {
                    order: i128::from(closed.eaten.saturating_sub(closed.brought)),
                    movement: i128::from(closed.brought),
                }),
                Some(HoldingCount {
                    order: closed.taxes.checked_add(rent).ok_or(refused)?,
                    movement: dues.checked_add(kept).ok_or(refused)?,
                }),
            )
        }
    };
    let most = config
        .organization
        .map_or(0, |terms| terms.member_hours_most);
    let counted = if most > 0 {
        let with = with_the_movement(session, &movement)?;
        movement
            .gave
            .hold(most, |group| with.get(&group).copied().unwrap_or(0))
    } else {
        movement.organization_hours
    };
    let care = closed
        .filter(|_| period > 0)
        .and_then(|closed| closed.care.as_ref());
    Ok(Some(HoldingPage {
        period,
        county,
        hours: HoldingCount {
            order: i128::from(police.hours),
            movement: i128::from(counted),
        },
        all_hours: (most > 0).then_some(movement.organization_hours),
        food,
        care: care.map(|care| HoldingCount {
            order: care.paid.into(),
            movement: care.given.into(),
        }),
        short_of_care: care.map(|care| short_of_care(state, care)).transpose()?,
        money,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn count(order: i128, movement: i128) -> HoldingCount {
        HoldingCount { order, movement }
    }

    #[test]
    fn a_side_holds_the_county_with_the_first_two_counts_and_a_tie_stays_with_the_order() {
        let page = |hours, food| HoldingPage {
            period: 1,
            county: "26163".into(),
            hours,
            all_hours: None,
            food,
            care: None,
            short_of_care: None,
            // The third count never settles the place.
            money: Some(count(0, 1)),
        };
        let held = |side| Some(Hold::Held(side));
        for (hours, food, hold) in [
            (count(2, 1), Some(count(2, 1)), held(HoldingSide::Order)),
            (count(1, 1), Some(count(0, 0)), held(HoldingSide::Order)),
            (count(1, 2), Some(count(1, 2)), held(HoldingSide::Movement)),
            (count(1, 2), Some(count(2, 1)), Some(Hold::Split)),
            (count(2, 1), Some(count(1, 2)), Some(Hold::Split)),
            (count(1, 2), None, None),
        ] {
            assert_eq!(page(hours, food).hold(), hold, "{hours:?} {food:?}");
        }
    }
}
