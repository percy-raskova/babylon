//! The contradictions the game measures and the organization is part of (ADR361, ADR420 R3, ADR422), on the
//! organizer's snapshot: City PD's watch against its detain, each owner against its strikers, and the police
//! against the organization. A region's rulers against its movement are measured on the page of the world abroad
//! ([`RegionStanding::sides`](super::RegionStanding::sides)).
//!
//! Each pair of amounts is one the game's own rules compare, read as the last period closed. The page stores
//! nothing and no rule reads it. City PD's file and its hours are not public, so a client shows the page in the
//! full view alone.

use std::collections::BTreeMap;
use std::result::Result as StdResult;

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::currency::Currency;
use babylon_kernel::opposition::Sides;
use babylon_material_circuit::{CircuitAccounting, Employer, Employers};
use babylon_practice_contract::{
    ForceKind, OrganizerStrikeCall, OrganizerStrikeTerms, RankedParticipant,
};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::MaterialWorldRegister;
use babylon_tick::police_reading;
use serde::{Deserialize, Serialize};

use super::levels::StrikeLevels;
use super::locals::{self, LocalAgainstPolice};
use super::sheets::{self, AgentSheet};
use super::strike_fund::ClosedFundReceipts;
use crate::runtime_session::RuntimeSessionErrorCode;

type Result<T> = StdResult<T, RuntimeSessionErrorCode>;

/// One workplace of an owner where a call stands: a part of the owner's fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StruckWorkplace {
    pub workplace: OrganizerStrikeTerms,
    /// Pole A: a year of what is asked there, in micro-units.
    pub year_of_ask_micros: u64,
    /// Pole B: what stoppages there cost the owner within the year, in micro-units.
    pub stoppages_micros: u64,
}

impl StruckWorkplace {
    /// What is asked against what stoppages cost: where B leads, the owner gives way (ADR323 PF7).
    #[must_use]
    pub const fn sides(&self) -> Sides {
        Sides {
            a: self.year_of_ask_micros as u128,
            b: self.stoppages_micros as u128,
        }
    }
}

/// The police against the organization in the last period (ADR366), in hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoliceAgainstOrganization {
    /// Pole A: the paid hours City PD and the forces above it spent against the organization.
    pub police_hours: u64,
    /// Pole B: the hours the organization's members gave.
    pub member_hours: u64,
    /// Of the police hours, the State Police's.
    #[serde(default)]
    pub state_police_hours: u64,
    /// Of the police hours, the federal force's.
    #[serde(default)]
    pub federal_hours: u64,
    /// The widest force that acted against the organization in the last 13 periods (ADR426 L2). Absent where none did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widest: Option<ForceKind>,
}

impl PoliceAgainstOrganization {
    /// The hours spent against the organization against the hours its members gave.
    #[must_use]
    pub const fn sides(&self) -> Sides {
        Sides {
            a: self.police_hours as u128,
            b: self.member_hours as u128,
        }
    }
}

/// What the game measured of the organization's own contradictions as a period closed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContradictionsPage {
    pub period: u64,
    /// City PD's watch against its detain (ADR361 R1.1), member by member in City PD's order. Empty while its
    /// file documents nobody it may detain.
    pub documented: Vec<RankedParticipant>,
    /// Each owner with a call standing at one of its workplaces, with those workplaces in site order.
    pub owners: Vec<Vec<StruckWorkplace>>,
    /// Absent where no movement was read.
    pub police: Option<PoliceAgainstOrganization>,
    /// Where a strike at each workplace of the county stands and would be decided (ADR426). Empty before a period has
    /// closed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strikes: Vec<StrikeLevels>,
    /// Each local's part of the police against the organization, in the order of their workplaces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locals: Vec<LocalAgainstPolice>,
    /// The sheet of every organization that decides in these: the forces from the city up, then the owners of the
    /// county's workplaces that had something to answer (ADR420 K5).
    pub sheets: Vec<AgentSheet>,
}

fn micros(amount: Currency) -> Result<u64> {
    u64::try_from(amount.micro_units()).map_err(|_| RuntimeSessionErrorCode::StorageRefused)
}

/// Everyone City PD weighed at the close of the register's period, whether it chose to watch or to detain.
fn documented(register: &MaterialWorldRegister) -> Vec<RankedParticipant> {
    let period = register.completed_tick();
    let Some(record) = register.city_pd().and_then(|pd| pd.detention.as_ref()) else {
        return Vec::new();
    };
    let watched = record
        .watch
        .as_ref()
        .filter(|watch| watch.period == period)
        .map(|watch| &watch.ranking);
    record
        .pending
        .as_ref()
        .filter(|pending| pending.decision.period == period)
        .map(|pending| &pending.ranking)
        .or(watched)
        .cloned()
        .unwrap_or_default()
}

/// Who answers for each workplace of the register's economy.
pub(super) fn employers(register: &MaterialWorldRegister) -> Employers {
    match &register.state().accounting {
        CircuitAccounting::Monetary(economy) => Employers::of(economy),
        CircuitAccounting::PhysicalControl => Employers::default(),
    }
}

/// Each owner's workplaces where a call stands, by the owner that answers for them.
pub(super) fn owners(
    register: &MaterialWorldRegister,
) -> Result<BTreeMap<Employer, Vec<StruckWorkplace>>> {
    let mut owners: BTreeMap<Employer, Vec<StruckWorkplace>> = BTreeMap::new();
    let Some(fight) = register.pay_fight() else {
        return Ok(owners);
    };
    let refused = |_| RuntimeSessionErrorCode::StorageRefused;
    let employers = employers(register);
    for ((site, unit), ask) in fight.book().asks() {
        let stoppages = fight
            .book()
            .employer_count(*site, register.completed_tick())
            .map_err(refused)?;
        owners
            .entry(employers.at(*site))
            .or_default()
            .push(StruckWorkplace {
                workplace: OrganizerStrikeTerms {
                    site_id: site.as_bytes(),
                    unit_id: unit.as_bytes(),
                },
                year_of_ask_micros: micros(ask.year().map_err(refused)?)?,
                stoppages_micros: micros(stoppages)?,
            });
    }
    Ok(owners)
}

/// What our standing strike asks for in a year, against what stoppages there have cost the employer, at each workplace it
/// stands at (ADR506): the two amounts the rule itself weighs (ADR323 PF7). An ask is priced on the hours it had when the
/// call was first put there (ADR349 R11), and not on today's as a new call's would be. None while no call stands.
///
/// # Errors
/// `StorageRefused` for an amount past the page's range.
pub(super) fn standing_asks(
    register: &MaterialWorldRegister,
    calls: impl IntoIterator<Item = OrganizerStrikeCall>,
) -> Result<Vec<StruckWorkplace>> {
    let home = register.organizer_config().and_then(|config| config.strike);
    let mut calls = calls
        .into_iter()
        .filter_map(|call| call.workplace.or(home))
        .peekable();
    if calls.peek().is_none() {
        return Ok(Vec::new());
    }
    let weighed: Vec<StruckWorkplace> = owners(register)?.into_values().flatten().collect();
    Ok(calls
        .filter_map(|at| weighed.iter().find(|row| row.workplace == at).copied())
        .collect())
}

/// The hours the orientation read of the movement and of the forces against it, the same on every class body.
fn police(session: &MaterialReplaySession<HypergraphStore>) -> Option<PoliceAgainstOrganization> {
    let graph = session.graph_session().graph();
    let register = session.material();
    let body = graph.nodes("CLASS_BODY").into_iter().next()?;
    let hours = |field| super::abroad::whole(graph, body, field).ok();
    // A body the orientation never weighed on carries none of the fields, and code 0 is no organization.
    hours("class-body/movement").filter(|code| *code != 0)?;
    let read = police_reading::read(
        register.organizer_state()?.organization.as_ref()?,
        register.organizer_journal()?,
        register.city_pd()?,
        session.forces(),
    );
    Some(PoliceAgainstOrganization {
        police_hours: hours("class-body/repression-hours")?,
        member_hours: hours("class-body/movement-hours")?,
        state_police_hours: read.state_police_hours,
        federal_hours: read.federal_hours,
        widest: read.widest,
    })
}

/// Read the page as the session's period closed.
///
/// # Errors
/// `StorageRefused` for an amount past the page's range.
pub(crate) fn read(
    session: &MaterialReplaySession<HypergraphStore>,
    closed: Option<&ClosedFundReceipts>,
) -> Result<ContradictionsPage> {
    let register = session.material();
    let graph = session.graph_session().graph();
    Ok(ContradictionsPage {
        period: register.completed_tick(),
        documented: documented(register),
        owners: owners(register)?.into_values().collect(),
        police: police(session),
        strikes: closed.map_or_else(Vec::new, |closed| closed.strike_levels(register)),
        locals: locals::against_police(session)?,
        sheets: sheets::read(graph, session.graph_session().stable_resolver(), register)?,
    })
}
