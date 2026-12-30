//! Whom jail and prison take from a place's households (ADR493).
//!
//! The rules of the jails (`content/scenarios/national/prisons.bsl`) say how many of a county's people are taken in a
//! period, how many come home and how many are killed, and nothing about whose they are: no record says it. This step
//! shares them over the county's household groups by what the game does count. Those taken for selling or taking are
//! shared by the hours each group put into the street, the others by each group's workforce, each times how often the
//! police arrest the group's people (ADR486), and those who come home by the people each group has away. The close then moves them out of their household and their work, or back.
//!
//! Someone away eats, works, cares and organizes in no household. Their home stays, with its whole rent.

use crate::homes::{self, HomesError};
use crate::material_staffing::{self, StaffingEffectContext};
use crate::nation_jail::{self, Jailing};
use crate::nations::{MEMBER_COUNTS, NATION, NATION_BODY, RECORD_AT_FIRST};
use crate::prisons;
use crate::street::{self, StreetError};
use babylon_bsl::types::BslType;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_material_circuit::{
    self as circuit, FinalDemandPrincipalId, JailedHousehold, MaterialCircuitState, StreetGroup,
};
use std::collections::BTreeMap;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, StreetError>;

/// A group's people in jail or prison.
pub const GROUP_AWAY: &str = "street-trade/away";
/// A group's people with a felony record, at home or away (ADR495).
pub const GROUP_RECORD: &str = "street-trade/record";
const BPS: u64 = 10_000;

/// What the jails of a county did in the period, in people, by the fields the rules write.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Doors {
    pub taken: u64,
    /// Those of them for selling or taking.
    pub taken_street: u64,
    pub home: u64,
    pub killed: u64,
    /// Everyone of the county's in jail or prison before that.
    pub before: u64,
    /// The hours that the people in jail for the street would have given it.
    pub street_hours: u64,
    /// Of those taken, the part who were looking for work.
    pub looking_bps: u64,
    /// Of those held as the game opened, the ones who left the county's jail, and its people who left state prison.
    pub first_gone: u64,
    pub first_back: u64,
    /// Of those home from state prison, the ones who had no felony record before.
    pub new_record: u64,
}

impl Doors {
    /// None where no jail stands in the county.
    pub fn read(
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        county: u64,
    ) -> Result<Option<Self>> {
        let mut doors: Option<Self> = None;
        for node in graph.nodes(prisons::PRISON) {
            let read = |field| {
                material_staffing::read_stock(graph, node, field, &context)
                    .map_err(HomesError::from)
            };
            if read(prisons::KIND)? != prisons::JAIL || read(prisons::COUNTY)? != county {
                continue;
            }
            let sum = doors.get_or_insert_with(Self::default);
            let (taken, home, killed) = (
                read("prison/taken")?,
                read("prison/home")?,
                read("prison/home-lost")?,
            );
            let after = read("prison/held")? + read("prison/away")?;
            sum.taken += taken;
            sum.taken_street += read("prison/taken-street")?;
            sum.home += home;
            sum.killed += killed;
            sum.before += (after + home + killed).saturating_sub(taken);
            sum.street_hours += read("prison/held-street")? * read("prison/month-hours")?;
            sum.looking_bps = read("prison/looking-bps")?;
            sum.first_gone += read("prison/first-gone")?;
            sum.first_back += read("prison/first-back")?;
            sum.new_record += read("prison/new-record")?;
        }
        Ok(doors)
    }
}

/// What the step reads of one household group: whose it is, its people looking for work and its whole workforce, and
/// the hours it put into the street.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Home {
    pub principal: FinalDemandPrincipalId,
    pub looking: u64,
    pub workforce: u64,
    pub hours: u64,
    pub away: u64,
    pub record: u64,
    /// How often the police arrest one of its people beside anyone else, in ten-thousandths.
    pub chance: u64,
}

/// Each group's people away once the period has moved them, those it moves, and the street hours it misses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Away {
    pub counts: Vec<u64>,
    pub moved: Vec<JailedHousehold>,
    pub hours: Vec<u64>,
    /// Each group's people with a felony record, and those of them who got it with this period's move.
    pub records: Vec<u64>,
    pub new_records: Vec<u64>,
    /// What the doors did to each account that anybody left or came home to, for its nations.
    pub doors: Vec<Jailing>,
}

/// `total` people over `weights`, no more of any group than it has `room` for.
fn people(total: u64, weights: &[u64], room: &[u64]) -> Vec<u64> {
    let mut rows = circuit::apportion_homes(total, weights);
    for (row, room) in rows.iter_mut().zip(room) {
        *row = (*row).min(*room);
    }
    rows
}

fn less(all: &[u64], some: &[u64]) -> Vec<u64> {
    all.iter().zip(some).map(|(a, b)| a - b).collect()
}

/// Share the doors' people over the groups. A first period finds nobody away yet: those held as the game opens are
/// shared by workforce.
pub(crate) fn share(doors: Doors, homes: &[Home]) -> Away {
    let column = |field: fn(&Home) -> u64| homes.iter().map(field).collect::<Vec<_>>();
    let workforce = column(|row| row.workforce);
    let sought = |of: &[u64]| {
        let rows = of.iter().zip(homes);
        rows.map(|(count, row)| count.saturating_mul(row.chance))
            .collect::<Vec<_>>()
    };
    let hours = sought(&column(|row| row.hours));
    let mut before = column(|row| row.away);
    if before.iter().all(|count| *count == 0) {
        before = people(doors.before, &sought(&workforce), &workforce);
    }
    // Where nobody has put an hour into the street yet, those taken for it are taken from people without work.
    let on_street = if hours.iter().all(|count| *count == 0) {
        sought(&column(|row| row.looking))
    } else {
        hours.clone()
    };
    let street = people(doors.taken_street.min(doors.taken), &on_street, &workforce);
    let room = less(&workforce, &street);
    let rest = people(
        doors.taken - street.iter().sum::<u64>(),
        &sought(&room),
        &room,
    );
    let home = circuit::apportion_homes(doors.home, &before);
    let new_records = circuit::apportion_homes(doors.new_record, &before);
    let left = less(&before, &home);
    let killed = circuit::apportion_homes(doors.killed, &left);
    let left = less(&left, &killed);

    let mut away = Away {
        hours: circuit::apportion_homes(doors.street_hours, &hours),
        records: homes
            .iter()
            .zip(&new_records)
            .map(|(row, new)| row.record + new)
            .collect(),
        new_records,
        ..Away::default()
    };
    // The part who looked for work, on one running sum, so that rounding loses nobody.
    let mut upto = 0;
    for (at, row) in homes.iter().enumerate() {
        let taken = street[at] + rest[at];
        let looking = |count: u64| count * doors.looking_bps / BPS;
        let sought = looking(upto + taken) - looking(upto);
        away.doors.push(Jailing {
            principal: row.principal,
            before: before[at],
            at_work: taken - sought,
            looking: sought,
            idle: 0,
            home: home[at],
            killed: killed[at],
        });
        if taken > 0 || home[at] > 0 {
            away.moved.push(JailedHousehold {
                principal_id: row.principal,
                taken,
                looking: sought,
                idle: 0,
                home: home[at],
            });
        }
        upto += taken;
        away.counts.push(left[at] + taken);
    }
    away.moved.sort_by_key(|row| row.principal_id);
    away
}

/// The people that the Census counted in jail and prison, where they were held as the game opened.
///
/// It counted them among those who live in no household. They leave that count as they leave the jail or the prison, so
/// that nobody is counted there and at home.
pub(crate) struct Counted {
    /// The residents of the county who live in no household, and those of the other places of its state.
    county: Option<Residents>,
    state: Vec<Residents>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Residents {
    principal: FinalDemandPrincipalId,
    adults: u64,
}

impl Counted {
    /// `accounts` are the household accounts by their nodes.
    pub fn read(
        graph: &impl GraphSubstrate,
        accounts: &BTreeMap<NodeId, FinalDemandPrincipalId>,
        state: &MaterialCircuitState,
        county: u64,
    ) -> Self {
        let held = |node, field| graph.node_attribute(node, field).ok();
        let is = |value: Option<f64>, code: u64| {
            value.is_some_and(|value| homes::whole(value, "a place's code") == Ok(code))
        };
        let mut counted = Self {
            county: None,
            state: Vec::new(),
        };
        for (node, principal) in accounts {
            let Some(position) = state
                .household_lifecycle()
                .and_then(|life| life.position(*principal))
            else {
                continue;
            };
            let residents = Residents {
                principal: *principal,
                adults: position.ages.age_18_64,
            };
            if is(held(*node, prisons::HELD_COUNTY), county) {
                counted.county = Some(residents);
            } else if is(held(*node, prisons::HELD_STATE), county / 1_000) {
                counted.state.push(residents);
            }
        }
        counted
    }

    /// Take those who left out of the residents they were counted among.
    pub fn leave(
        &self,
        doors: Doors,
        moved: &mut Vec<JailedHousehold>,
        nations: &mut Vec<Jailing>,
    ) {
        let mut gone: BTreeMap<FinalDemandPrincipalId, (u64, u64)> = BTreeMap::new();
        if let Some(row) = self.county {
            gone.entry(row.principal).or_insert((0, row.adults)).0 += doors.first_gone;
        }
        let adults: Vec<_> = self.state.iter().map(|row| row.adults).collect();
        for (row, left) in self
            .state
            .iter()
            .zip(circuit::apportion_homes(doors.first_back, &adults))
        {
            gone.entry(row.principal).or_insert((0, row.adults)).0 += left;
        }
        for (principal, (left, adults)) in gone {
            let known = moved.iter_mut().find(|row| row.principal_id == principal);
            let taken = known.as_ref().map_or(0, |row| row.taken);
            let left = left.min(adults.saturating_sub(taken));
            // Those among them who live on the street's trade have a row already, and one account gets one.
            match nations.iter_mut().find(|row| row.principal == principal) {
                Some(row) => row.idle += left,
                None => nations.push(Jailing {
                    principal,
                    before: 0,
                    at_work: 0,
                    looking: 0,
                    idle: left,
                    home: 0,
                    killed: 0,
                }),
            }
            match known {
                Some(row) => {
                    row.taken += left;
                    row.idle += left;
                }
                None if left > 0 => moved.push(JailedHousehold {
                    principal_id: principal,
                    taken: left,
                    looking: 0,
                    idle: left,
                    home: 0,
                }),
                None => {}
            }
        }
        moved.sort_by_key(|row| row.principal_id);
    }
}

/// Each group as the last period left it: `work` is its people looking for work and its whole workforce. Until a period
/// has closed nobody is written down with a record yet, and each group opens with the part of its adults that its
/// nations' shares come to (ADR482 W8, ADR495); with nobody, where no nation is counted.
pub(crate) fn homes(
    graph: &impl GraphSubstrate,
    state: &MaterialCircuitState,
    trade: HyperedgeId,
    groups: &[StreetGroup],
    members: &[NodeId],
    work: &[(u64, u64)],
) -> Result<Vec<Home>> {
    let mut rows = Vec::with_capacity(groups.len());
    for ((group, member), (looking, workforce)) in groups.iter().zip(members).zip(work) {
        let read = |field: &str| -> Result<u64> {
            let value = graph
                .membership_attribute(trade, *member, field)
                .map_err(HomesError::from)?;
            Ok(homes::whole(value, field)?)
        };
        rows.push(Home {
            principal: group.principal,
            looking: *looking,
            workforce: *workforce,
            hours: read(street::GROUP_HOURS)?,
            away: read(GROUP_AWAY)?,
            record: read(GROUP_RECORD)?,
            chance: nation_jail::chance(graph, *member)?,
        });
    }
    if rows.iter().all(|row| row.record == 0) {
        for (row, member) in rows.iter_mut().zip(members) {
            let adults = state
                .household_lifecycle()
                .and_then(|life| life.position(row.principal))
                .map_or(0, |held| held.ages.age_18_64 + held.ages.age_65_plus);
            row.record = recorded(graph, *member, adults)?;
        }
    }
    Ok(rows)
}

/// How many of a group's adults have a felony record as the game opens, from its people of each nation and the part of
/// that nation who have one.
fn recorded(graph: &impl GraphSubstrate, group: NodeId, adults: u64) -> Result<u64> {
    let mut nations = Vec::new();
    for nation in graph
        .hyperedges_of(group, NATION)
        .map_err(HomesError::from)?
    {
        let (body, _) = homes::anchored(graph, nation, NATION_BODY, "HOUSEHOLD")?;
        let held = |field: &str| -> Result<u64> {
            let value = graph
                .membership_attribute(nation, group, field)
                .map_err(HomesError::from)?;
            Ok(homes::whole(value, field)?)
        };
        let [persons, also, _] = MEMBER_COUNTS;
        // Whoever two nations count is one person.
        let own = held(persons)?.saturating_sub(held(also)?);
        nations.push((own, homes::node_count(graph, body, RECORD_AT_FIRST)?));
    }
    records_of(adults, &nations).ok_or_else(|| HomesError::Stored(GROUP_RECORD.to_owned()).into())
}

/// Of a group's adults, those with a record, from its people of each nation and the part of them who have one, in
/// basis points. Its adults are of each nation as its people are.
fn records_of(adults: u64, nations: &[(u64, u64)]) -> Option<u64> {
    let (mut people, mut parts) = (0_u128, 0_u128);
    for (own, share) in nations {
        people += u128::from(*own);
        parts += u128::from(*own) * u128::from(*share);
    }
    // The part first, so that the product stays in range for any count.
    let whole = people * u128::from(BPS);
    let record = (u128::from(adults) * (parts / people.max(1)))
        .checked_add(u128::from(adults).checked_mul(parts % people.max(1))? / people.max(1))?;
    (whole >= parts).then(|| u64::try_from(record / u128::from(BPS)).ok())?
}

pub(crate) fn validate(context: StaffingEffectContext<'_>) -> Result<()> {
    for field in [GROUP_AWAY, GROUP_RECORD] {
        homes::declared(context, field, &BslType::Int, true)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "street_away_tests.rs"]
mod tests;
