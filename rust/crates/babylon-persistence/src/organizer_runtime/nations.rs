//! The nations of the county's people and the settler program (ADR480), on the organizer's snapshot. Who lives in
//! the county is the Census's to count and the program is a public one, so all of it is public (R2 and R4 of
//! ADR367).

use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_tick::nation_jail::{ARRESTED_BPS, BODY_JAIL};
use babylon_tick::nation_sides::BODY_SIDES;
use babylon_tick::nations::{self, NATION_BODY, SETTLER_PROGRAM};
use babylon_tick::owners_council::{COUNCIL_PAID, OWNERS_COUNCIL, SET_ASIDE};
use serde::{Deserialize, Serialize};
use std::result::Result as StdResult;

use super::abroad;
use crate::national_economy::nations::NATION_PREFIX;
use crate::runtime_session::RuntimeSessionErrorCode;

type Result<T> = StdResult<T, RuntimeSessionErrorCode>;

/// One nation of the county in the closed period.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationRow {
    /// Its key in the scenario's `[nations]` table; "unnamed" for the people no nation is named for.
    pub key: String,
    pub oppressed: bool,
    pub settler: bool,
    pub persons: u64,
    /// Those of them another nation counts too.
    pub also_counted: u64,
    /// The hours its people spent against those who hold power over them.
    pub hours_against: u64,
    /// Of those, the hours of national liberation.
    pub liberation_hours: u64,
    /// What the settler program took from its people, in millionths of the currency unit.
    pub taken_micros: i64,
    pub paid_micros: i64,
    pub work: NationWorkRow,
    pub homes: NationHomesRow,
    pub jail: NationJailRow,
    pub sides: NationSidesRow,
}

/// How a nation's people lean (ADR487). The four come to its people in the classes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationSidesRow {
    /// They go along, and it holds.
    pub along: u64,
    /// They stand with the movement.
    pub movement: u64,
    /// They took the fascist offer.
    pub fascist: u64,
    /// They went without or lost ground, and nobody who can help them has reached them.
    pub stranded: u64,
}

/// A nation's people in jail or prison (ADR486).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationJailRow {
    pub away: u64,
    /// Those the police took in the closed period.
    pub arrested: u64,
    /// How often the police arrest one of them beside anyone else, in ten-thousandths.
    pub arrested_bps: u64,
}

/// A nation's households by the home they have (ADR436).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationHomesRow {
    pub owns: u64,
    pub rents: u64,
    /// Those with no home of their own.
    pub without: u64,
    /// Those whom the court's officers put out in the closed period.
    pub put_out: u64,
}

/// A nation's people in the county's labor force, and how often employers call them back and let them go (ADR482).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationWorkRow {
    pub at_work: u64,
    pub looking: u64,
    /// Those of them who have looked for work for a year or longer.
    pub shut_out: u64,
    /// Those at work or looking who have a prison record.
    pub with_record: u64,
    /// Those shut out for the year who have one.
    pub shut_out_with_record: u64,
    /// Its lumpen: those who neither work nor look for work, and whom the labour market shuts out (ADR485).
    pub lumpen: u64,
    /// How often one of them is called back beside someone nobody turns away, in ten-thousandths.
    pub called_bps: u64,
    /// How often one with a prison record is, beside one of the same nation without.
    pub called_with_record_bps: u64,
    /// How often one of them is let go beside anyone else.
    pub let_go_bps: u64,
}

/// The settler program in the closed period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettlerProgramRow {
    /// The period in which it last began to take; 0 while it takes nothing.
    pub since: u64,
    pub taken_micros: i64,
    pub paid_micros: i64,
    /// Of the relief owed to oppressed nations, the part it takes in the next period, in basis points.
    pub next_cut_bps: u64,
}

/// The council of the oppressed nations' owners and the county's contracts with it in the closed period (ADR484).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnersCouncilRow {
    /// The owners it is made of.
    pub people: u64,
    /// The hours the oppressed nations' people spent against those who hold power over them, and the hours the
    /// county's police are paid for.
    pub pressure: u64,
    pub force_hours: u64,
    /// The period in which the contracts last began; 0 while there are none.
    pub since: u64,
    pub paid_micros: i64,
    /// Of the police force's pay, the part that goes to the contracts in the next period, in basis points.
    pub next_bps: u64,
}

/// The county's nations as a period closed, the largest first and the unnamed last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationsPage {
    pub period: u64,
    pub program: SettlerProgramRow,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub council: Option<OwnersCouncilRow>,
    pub nations: Vec<NationRow>,
}

fn micros(graph: &impl GraphSubstrate, node: NodeId, field: &str) -> Result<i64> {
    graph
        .node_attribute_currency(node, field)
        .ok()
        .and_then(|amount| i64::try_from(amount.micro_units()).ok())
        .ok_or(RuntimeSessionErrorCode::StorageRefused)
}

fn nation(
    graph: &impl GraphSubstrate,
    resolver: &StableElementResolver,
    node: NodeId,
) -> Result<NationRow> {
    let read = |field| abroad::whole(graph, node, field);
    let key = match resolver.node_key(node) {
        Ok(StableElementKey::Node { local_name, .. }) => local_name.strip_prefix(NATION_PREFIX),
        _ => None,
    }
    .ok_or(RuntimeSessionErrorCode::StorageRefused)?;
    let [at_work, looking, shut_out, with_record, shut_out_with_record] = nations::BODY_WORK;
    let [called, called_with_record, let_go, ..] = nations::BODY_CHANCES;
    let work = NationWorkRow {
        at_work: read(at_work)?,
        looking: read(looking)?,
        shut_out: read(shut_out)?,
        with_record: read(with_record)?,
        shut_out_with_record: read(shut_out_with_record)?,
        lumpen: read(nations::BODY_LUMPEN)?,
        called_bps: read(called)?,
        called_with_record_bps: read(called_with_record)?,
        let_go_bps: read(let_go)?,
    };
    let [owns, rents, without, put_out] = nations::BODY_HOMES;
    let homes = NationHomesRow {
        owns: read(owns)?,
        rents: read(rents)?,
        without: read(without)?,
        put_out: read(put_out)?,
    };
    let [away, arrested] = BODY_JAIL;
    let jail = NationJailRow {
        away: read(away)?,
        arrested: read(arrested)?,
        arrested_bps: read(ARRESTED_BPS)?,
    };
    let [along, movement, fascist, stranded] = BODY_SIDES;
    let sides = NationSidesRow {
        along: read(along)?,
        movement: read(movement)?,
        fascist: read(fascist)?,
        stranded: read(stranded)?,
    };
    Ok(NationRow {
        work,
        homes,
        jail,
        sides,
        key: key.to_owned(),
        oppressed: read(nations::OPPRESSED)? > 0,
        settler: read(nations::SETTLER)? > 0,
        persons: read("nation-body/persons")?,
        also_counted: read("nation-body/also-counted")?,
        hours_against: read("nation-body/hours-against")?,
        liberation_hours: read(nations::LIBERATION_HOURS)?,
        taken_micros: micros(graph, node, "nation-body/taken")?,
        paid_micros: micros(graph, node, "nation-body/paid")?,
    })
}

fn council(graph: &impl GraphSubstrate) -> Result<Option<OwnersCouncilRow>> {
    let [node] = graph.nodes(OWNERS_COUNCIL)[..] else {
        return Ok(None);
    };
    let read = |field| abroad::whole(graph, node, field);
    Ok(Some(OwnersCouncilRow {
        people: read("owners-council/people")?,
        pressure: read("owners-council/pressure")?,
        force_hours: read("owners-council/force-hours")?,
        since: read("owners-council/since")?,
        paid_micros: micros(graph, node, COUNCIL_PAID)?,
        next_bps: read(SET_ASIDE)?,
    }))
}

/// Read the page from the graph as `period` closed. None where the world counts no nation.
///
/// # Errors
/// `StorageRefused` for a node whose fields do not read as the engine writes them.
pub(crate) fn read(
    graph: &impl GraphSubstrate,
    resolver: &StableElementResolver,
    period: u64,
) -> Result<Option<NationsPage>> {
    let [program] = graph.nodes(SETTLER_PROGRAM)[..] else {
        return Ok(None);
    };
    let mut nations = graph
        .nodes(NATION_BODY)
        .into_iter()
        .map(|node| nation(graph, resolver, node))
        .collect::<Result<Vec<_>>>()?;
    nations.sort_by_key(|row| {
        (
            !(row.oppressed || row.settler),
            std::cmp::Reverse(row.persons),
        )
    });
    Ok(Some(NationsPage {
        period,
        program: SettlerProgramRow {
            since: abroad::whole(graph, program, "settler-program/since")?,
            taken_micros: micros(graph, program, "settler-program/taken")?,
            paid_micros: micros(graph, program, "settler-program/paid")?,
            next_cut_bps: abroad::whole(graph, program, nations::CUT)?,
        },
        council: council(graph)?,
        nations,
    }))
}
