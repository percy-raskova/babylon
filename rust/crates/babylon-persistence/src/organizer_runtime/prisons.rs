//! The jails and prisons (ADR450 to ADR452), on the organizer's snapshot: who is held where, who works there, who came
//! and went in the last closed period, and where each uprising stands.
//!
//! How many people a jail or a prison holds, its officers and its money are published, and an uprising is news. How
//! many are organized inside is not, and a client shows it in the full view alone, or at the place where the
//! organization's own members work.

use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::opposition::Sides;
use babylon_practice_contract::StreetPolicing;
use babylon_tick::prisons;
use serde::{Deserialize, Serialize};
use std::result::Result as StdResult;

use crate::runtime_session::RuntimeSessionErrorCode;

type Result<T> = StdResult<T, RuntimeSessionErrorCode>;

/// Where a jail or a prison stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrisonStanding {
    Quiet,
    /// The people held have risen and hold it.
    Risen,
    /// The State has settled with them.
    Settled,
    /// The State took it back by force.
    Retaken,
}

/// What organizing inside has come to. Not public.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrisonOrganizing {
    /// The people held who are organized.
    pub members: u64,
    /// The families outside who are organized with them.
    pub families: u64,
    /// The organized it takes to rise as the prison is staffed now; 0 where none would do.
    pub rises_from: u64,
    /// The organized it takes to hold the prison once they have risen.
    pub holds_from: u64,
}

/// One jail or prison as a period closed. People are counted, never estimated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrisonRow {
    /// Its number, from 1: its place among the names of the organizer's view.
    pub prison: u16,
    /// A county's jail, or a state's prison.
    pub jail: bool,
    pub held: u64,
    pub held_at_opening: u64,
    /// The officers' posts, and the officers at work.
    pub posts: u64,
    pub officers: u64,
    /// The people taken in.
    pub taken: u64,
    /// Those taken in for selling or taking on the street (ADR491).
    pub taken_street: u64,
    /// Of a jail's county: its people in state prison, and those who came home from jail or prison (ADR493).
    pub in_prison: u64,
    pub home: u64,
    /// Those who came from another jail or prison, those who went home, and those whom the last settlement let go.
    pub arrived: u64,
    pub released: u64,
    pub freed: u64,
    /// How the police of a jail's county go after the street from here on (ADR492); none where no law says.
    pub policing: Option<StreetPolicing>,
    pub standing: PrisonStanding,
    /// The period in which that began; 0 before any uprising.
    pub since: u64,
    /// The organized who rose in the last uprising.
    pub rose_with: u64,
    /// The hours that people outside gave to the last uprising, and those the State needed to end it by force.
    pub outside_hours: u64,
    pub force_hours: u64,
    /// The people the State killed in the last retaking.
    pub dead: u64,
    /// The hours that the organization's members gave there: study with the people held, and work with families.
    pub study_hours: u64,
    pub family_hours: u64,
    pub organizing: PrisonOrganizing,
}

impl PrisonRow {
    /// Prisoners against guards (ADR361, ADR451 B8), in people. Pole A is the most who could be organized here with the
    /// guards still on top: one fewer than it takes to rise, one fewer than it takes to hold the place once they have,
    /// and everyone held where no number would rise. Pole B is the organized. It is the pair that the rules compare, so
    /// where B leads, the people held can rise or can hold what they took.
    #[must_use]
    pub const fn sides(&self) -> Sides {
        let organizing = self.organizing;
        let takes = match self.standing {
            PrisonStanding::Risen => organizing.holds_from,
            _ => organizing.rises_from,
        };
        Sides {
            a: if takes == 0 {
                self.held as u128
            } else {
                (takes - 1) as u128
            },
            b: organizing.members as u128,
        }
    }
}

/// The jails and prisons as a period closed, in the order of their numbers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrisonsPage {
    pub period: u64,
    pub prisons: Vec<PrisonRow>,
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

fn row(graph: &impl GraphSubstrate, node: NodeId) -> Result<PrisonRow> {
    let read = |field| whole(graph, node, field);
    let held = read("prison/held")?;
    let refused = RuntimeSessionErrorCode::StorageRefused;
    Ok(PrisonRow {
        prison: u16::try_from(read(prisons::CODE)?).map_err(|_| refused)?,
        jail: read(prisons::KIND)? == prisons::JAIL,
        held,
        held_at_opening: read("prison/held-open")?,
        posts: read("prison/posts")?,
        officers: read("prison/officers")?,
        taken: read("prison/taken")?,
        taken_street: read("prison/taken-street")?,
        in_prison: read("prison/away")?,
        home: read("prison/home")?,
        policing: match read(prisons::POLICING)? {
            0 => None,
            1 => Some(StreetPolicing::Sweeps),
            2 => Some(StreetPolicing::ReportedThefts),
            3 => Some(StreetPolicing::NoJail),
            _ => return Err(refused),
        },
        arrived: read("prison/arrived")?,
        released: read("prison/released")?,
        freed: read("prison/freed")?,
        standing: match read("prison/standing")? {
            0 => PrisonStanding::Quiet,
            1 => PrisonStanding::Risen,
            2 => PrisonStanding::Settled,
            3 => PrisonStanding::Retaken,
            _ => return Err(refused),
        },
        since: read("prison/since")?,
        rose_with: read("prison/rose-with")?,
        outside_hours: read("prison/outside-hours")?,
        force_hours: read("prison/force-hours")?,
        dead: read("prison/dead")?,
        study_hours: read(prisons::STUDY_HOURS)?,
        family_hours: read(prisons::FAMILY_HOURS)?,
        organizing: PrisonOrganizing {
            members: read("prison/members")?,
            families: read("prison/families")?,
            rises_from: read("prison/rises-from")?,
            holds_from: held
                .checked_mul(read("prison/hold-bps")?)
                .ok_or(refused)?
                .div_ceil(10_000),
        },
    })
}

/// Read the page from the graph as `period` closed. None where the world holds no jail and no prison.
///
/// # Errors
/// `StorageRefused` for a node whose fields do not read as the rules write them.
pub(crate) fn read(graph: &impl GraphSubstrate, period: u64) -> Result<Option<PrisonsPage>> {
    let mut rows = graph
        .nodes(prisons::PRISON)
        .into_iter()
        .map(|node| row(graph, node))
        .collect::<Result<Vec<_>>>()?;
    if rows.is_empty() {
        return Ok(None);
    }
    rows.sort_by_key(|row| row.prison);
    Ok(Some(PrisonsPage {
        period,
        prisons: rows,
    }))
}

#[cfg(test)]
mod tests {
    use super::{PrisonOrganizing, PrisonRow, PrisonStanding};
    use babylon_kernel::opposition::{Pole, Sides};

    fn row(standing: PrisonStanding, members: u64, rises_from: u64) -> PrisonRow {
        PrisonRow {
            prison: 1,
            jail: false,
            held: 500,
            held_at_opening: 500,
            posts: 100,
            officers: 80,
            taken: 0,
            taken_street: 0,
            in_prison: 0,
            home: 0,
            policing: None,
            arrived: 0,
            released: 0,
            freed: 0,
            standing,
            since: 0,
            rose_with: 0,
            outside_hours: 0,
            force_hours: 0,
            dead: 0,
            study_hours: 0,
            family_hours: 0,
            organizing: PrisonOrganizing {
                members,
                families: 0,
                rises_from,
                holds_from: 250,
            },
        }
    }

    #[test]
    fn the_side_that_leads_is_the_side_the_rules_go_by() {
        let leads = |standing, members, rises| row(standing, members, rises).sides().leading();
        // Quiet: they can rise from 120 organized (ADR451 B1).
        assert_eq!(leads(PrisonStanding::Quiet, 119, 120), None);
        assert_eq!(leads(PrisonStanding::Quiet, 118, 120), Some(Pole::A));
        assert_eq!(leads(PrisonStanding::Quiet, 120, 120), Some(Pole::B));
        // Risen: half of the 500 hold it, however few it took to rise (B3).
        assert_eq!(leads(PrisonStanding::Risen, 248, 120), Some(Pole::A));
        assert_eq!(leads(PrisonStanding::Risen, 250, 120), Some(Pole::B));
        // The officers can hold them all by force: no number would rise, so everyone held stands on the guards' side.
        assert_eq!(
            row(PrisonStanding::Quiet, 300, 0).sides(),
            Sides { a: 500, b: 300 }
        );
    }
}
