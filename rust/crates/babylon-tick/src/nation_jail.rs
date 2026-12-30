//! Whom the police of a county arrest, by nation (ADR486).
//!
//! The Director's design of 2026-12-24 ("Build it as designed") makes it a policy with a name: arrests go by the
//! record. The record is a count of the people Wayne's jail holds, and `[nations.arrests]` of the game's rules holds
//! it, with its source. How often one of a nation's people is arrested beside anyone else stands on the nation's own
//! node (`nation-body/arrested-bps`), so a law can change it. How many are arrested is not said here: that goes by the
//! hours the police are paid for and by the street (`prisons.bsl`), so a smaller force arrests fewer of everybody.
//!
//! The jail's own people stay whole. The arrests are shared over the household groups by what they were shared by
//! before (ADR493), times how often the police arrest the group's people, and inside a group over its nations in the
//! same way. Whoever comes home is of the nation that was away. Every deal is in whole people.

use crate::homes::{self, HomesError};
use crate::nation_work::WorkError;
use crate::nations::{MEMBER_COUNTS, MEMBER_WORK, NATION, NATION_BODY};
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_material_circuit::{self as circuit, FinalDemandPrincipalId, ORDINARY_CHANCE};

/// How often the police arrest one of a nation's people beside anyone else, in ten-thousandths, on its node.
pub const ARRESTED_BPS: &str = "nation-body/arrested-bps";
/// A nation's people in jail or prison, and those arrested in the period: of the nation, and of each of its groups.
pub const BODY_JAIL: [&str; 2] = ["nation-body/away", "nation-body/arrested"];
pub const MEMBER_JAIL: [&str; 2] = ["nation/away", "nation/arrested"];

/// What the doors of jail and prison did to one account in the period, in people.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Jailing {
    pub principal: FinalDemandPrincipalId,
    /// Its people away before that.
    pub before: u64,
    /// Those taken who were at work, those who looked for work, and those held since the opening who leave the count of
    /// people who live in no household.
    pub at_work: u64,
    pub looking: u64,
    pub idle: u64,
    pub home: u64,
    pub killed: u64,
}

/// One nation's people of an account who are away, and what moved of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NationJail {
    pub away: u64,
    /// Those arrested in the period.
    pub arrested: u64,
    /// Those held since the opening who left the count of people who live in no household.
    pub idle: u64,
    pub home: u64,
}

impl NationJail {
    /// The people of `own` that the nation still has in the account.
    pub(crate) const fn left_of(self, own: u64) -> u64 {
        (own + self.home).saturating_sub(self.arrested + self.idle)
    }
}

type Result<T> = std::result::Result<T, WorkError>;

fn weights(people: &[u64], arrested: &[u64]) -> Result<Vec<u64>> {
    let rows = people.iter().zip(arrested);
    rows.map(|(people, often)| people.checked_mul(*often).ok_or(WorkError::Arithmetic))
        .collect()
}

/// `total` people over `most` by `weights`, as many as there is room for.
fn deal(total: u64, weights: &[u64], most: &[u64]) -> Result<Vec<u64>> {
    let room = most.iter().sum();
    Ok(circuit::capped_shares(total.min(room), weights, most)?)
}

/// Who of each nation comes home and who was killed, from those away before: the book's own count, or where it holds
/// none yet, the account's people by how often the police arrest them. Returns those still away and those home.
pub(crate) fn return_home(
    row: &Jailing,
    own: &[u64],
    away: &[u64],
    arrested: &[u64],
) -> Result<(Vec<u64>, Vec<u64>)> {
    let by = if away.iter().all(|people| *people == 0) {
        weights(own, arrested)?
    } else {
        away.to_vec()
    };
    let before = deal(row.before, &by, &vec![row.before; by.len()])?;
    let home = deal(row.home, &before, &before)?;
    let mut left: Vec<u64> = before.iter().zip(&home).map(|(a, b)| a - b).collect();
    let killed = deal(row.killed, &left, &left)?;
    for (left, killed) in left.iter_mut().zip(killed) {
        *left -= killed;
    }
    Ok((left, home))
}

/// `total` people taken out of an account that no book of work holds them in, by its people of each nation.
pub(crate) fn take(total: u64, own: &[u64], arrested: &[u64]) -> Result<Vec<u64>> {
    deal(total, &weights(own, arrested)?, own)
}

/// How often the police arrest one of a household group's people, on the average of those of them who work or look for
/// work, in ten-thousandths of anyone else. A group no nation is counted in is anyone.
pub(crate) fn chance(
    graph: &impl GraphSubstrate,
    group: NodeId,
) -> std::result::Result<u64, HomesError> {
    let (mut force, mut people) = ([0_u128; 2], [0_u128; 2]);
    for nation in graph.hyperedges_of(group, NATION)? {
        let (body, _) = homes::anchored(graph, nation, NATION_BODY, "HOUSEHOLD")?;
        let often = u128::from(homes::node_count(graph, body, ARRESTED_BPS)?);
        let held = |field: &str| -> std::result::Result<u128, HomesError> {
            let value = graph.membership_attribute(nation, group, field)?;
            Ok(u128::from(homes::whole(value, field)?))
        };
        let [at_work, looking, ..] = MEMBER_WORK;
        let [persons, also, _] = MEMBER_COUNTS;
        // Whoever two nations count is one person.
        let own = held(persons)?.saturating_sub(held(also)?);
        for (sum, count) in [
            (&mut force, held(at_work)? + held(looking)?),
            (&mut people, own),
        ] {
            sum[0] += count * often;
            sum[1] += count;
        }
    }
    // Nobody is counted at work before a period has closed.
    let [sum, whole] = if force[1] > 0 { force } else { people };
    let average = (2 * sum + whole)
        .checked_div(2 * whole)
        .and_then(|average| u64::try_from(average).ok());
    Ok(average.unwrap_or(ORDINARY_CHANCE))
}

#[cfg(test)]
#[path = "nation_jail_tests.rs"]
mod tests;
