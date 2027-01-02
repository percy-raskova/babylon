//! The strikes a played game's graph tells of, set against the game's own books (ADR502).
//!
//! The ledger keeps every period's withheld-hours receipts, the workplaces the organization's strike stood at as the
//! period opened, and the contracts won, and from them alone writes out each strike the long way: every unbroken
//! run of periods out at one workplace, cut where a contract says it was won.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::GraphSubstrate;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId, StaffingMemberId, WithheldReceipt};
use babylon_practice_contract::OrganizerOutcome;
use babylon_tick::company_graph;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, MaterialWorldRegister};
use serde::{Deserialize, Serialize};

use super::walkouts::{self, WorkplaceWalkout};

/// The names of a strike's end, in the order the campaign declares them.
const ENDS: [&str; 4] = ["STANDING", "WON", "CALLED_OFF", "WENT_BACK"];

/// One strike: its workplace, its first period, its periods, its end, and each group's hours and periods out.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ToldStrike {
    pub(crate) site: [u8; 32],
    pub(crate) began: u64,
    pub(crate) turns: u64,
    pub(crate) end: &'static str,
    pub(crate) parts: BTreeMap<[u8; 32], (u64, u64)>,
}

/// One strike as a game's record keeps it, so that a replay can compare who walked out, for how long and to what end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StrikeRow {
    site: [u8; 32],
    began: u64,
    turns: u64,
    end: String,
    hours: u64,
    groups: Vec<StruckGroup>,
}

/// A group of households that walked out: the hours it withheld and the periods it was out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct StruckGroup {
    household: [u8; 32],
    hours: u64,
    periods: u64,
}

/// The record's row of each strike.
pub(crate) fn rows(told: &[ToldStrike]) -> Vec<StrikeRow> {
    told.iter()
        .map(|strike| StrikeRow {
            site: strike.site,
            began: strike.began,
            turns: strike.turns,
            end: strike.end.to_owned(),
            hours: strike.parts.values().map(|(hours, _)| hours).sum(),
            groups: strike
                .parts
                .iter()
                .map(|(household, (hours, periods))| StruckGroup {
                    household: *household,
                    hours: *hours,
                    periods: *periods,
                })
                .collect(),
        })
        .collect()
}

/// The last walkout at each workplace, as the player's own view of the session reports it.
pub(crate) fn reported(session: &MaterialReplaySession<HypergraphStore>) -> Vec<WorkplaceWalkout> {
    if on_the_graph(session).is_empty() {
        return Vec::new();
    }
    let snapshot = super::captured_organizer_snapshot(
        session.catalog(),
        session.material(),
        None,
        session.duration(),
    )
    .expect("the register discloses the workplaces");
    walkouts::read(session, &snapshot.view).expect("the workplace report")
}

/// What the books have said so far.
#[derive(Default)]
pub(crate) struct StrikeLedger {
    withheld: Vec<WithheldReceipt>,
    called: BTreeSet<SiteId>,
    withdrawn: BTreeSet<(SiteId, u64)>,
    won: BTreeSet<(SiteId, u64)>,
    last: u64,
}

impl StrikeLedger {
    /// Only strike receipts count. A person in custody or off the job can lose hours
    /// without striking. Never infer a strike from hours absent from the rolls.
    pub(crate) fn period(&mut self, opening: &MaterialWorldRegister, withheld: &[WithheldReceipt]) {
        let period = opening.completed_tick() + 1;
        assert!(self.last == 0 || self.last + 1 == period);
        assert!(withheld.iter().all(|row| row.period == period));
        self.last = period;
        self.withheld.extend_from_slice(withheld);
        let (Some(config), Some(state)) = (opening.organizer_config(), opening.organizer_state())
        else {
            self.called.clear();
            return;
        };
        for row in state.organization.iter().flat_map(|book| &book.contracts) {
            self.won
                .insert((SiteId::from_bytes(row.site_id), row.from_period));
        }
        let standing = material_world::strike_calls(config, state)
            .iter()
            .map(|call| call.site_id)
            .collect();
        let withdrawn = opening
            .organizer_journal()
            .and_then(|log| log.latest())
            .is_some_and(|entries| {
                entries
                    .receipts()
                    .any(|row| row.outcome == OrganizerOutcome::StrikeWithdrawn)
            });
        let raises = opening
            .pay_fight()
            .and_then(|book| book.orders())
            .into_iter()
            .flat_map(|orders| &orders.rates)
            .map(|row| row.site_id);
        self.decisions(period, standing, withdrawn, raises);
    }

    /// A withdrawal applies only where the call stood in the preceding period. A raise
    /// won at that close still counts, even without a retained contract.
    fn decisions(
        &mut self,
        period: u64,
        standing: BTreeSet<SiteId>,
        withdrawn: bool,
        raises: impl IntoIterator<Item = SiteId>,
    ) {
        if withdrawn {
            for site in self.called.difference(&standing) {
                self.withdrawn.insert((*site, period));
            }
        }
        for site in raises {
            if !standing.contains(&site) {
                self.won.insert((site, period));
            }
        }
        self.called = standing;
    }

    /// Every strike the books tell of.
    pub(crate) fn strikes(&self) -> Vec<ToldStrike> {
        let struck: BTreeSet<(SiteId, u64)> = self
            .withheld
            .iter()
            .filter(|row| row.withheld_hours > 0)
            .map(|row| (row.site_id, row.period))
            .collect();
        let mut told = Vec::new();
        for (site, began) in &struck {
            let goes_on = |period: u64| {
                struck.contains(&(*site, period)) && !self.won.contains(&(*site, period))
            };
            if *began > 1 && struck.contains(&(*site, began - 1)) && goes_on(*began) {
                continue;
            }
            let mut after = began + 1;
            while goes_on(after) {
                after += 1;
            }
            let end = if after > self.last {
                ENDS[0]
            } else if self.won.contains(&(*site, after)) {
                ENDS[1]
            } else if self.withdrawn.contains(&(*site, after)) {
                ENDS[2]
            } else {
                ENDS[3]
            };
            told.push(ToldStrike {
                site: site.as_bytes(),
                began: *began,
                turns: after - began,
                end,
                parts: self.parts(*site, *began..after),
            });
        }
        told.sort();
        told
    }

    fn parts(&self, site: SiteId, periods: Range<u64>) -> BTreeMap<[u8; 32], (u64, u64)> {
        let mut hours: BTreeMap<FinalDemandPrincipalId, BTreeMap<u64, u64>> = BTreeMap::new();
        for row in self.withheld.iter().filter(|row| {
            row.site_id == site && row.withheld_hours > 0 && periods.contains(&row.period)
        }) {
            *hours
                .entry(row.payee)
                .or_default()
                .entry(row.period)
                .or_default() += row.withheld_hours;
        }
        hours
            .into_iter()
            .map(|(home, by_period)| {
                (
                    home.as_bytes(),
                    (by_period.values().sum(), by_period.len() as u64),
                )
            })
            .collect()
    }
}

/// Every strike the graph tells of.
pub(crate) fn on_the_graph(session: &MaterialReplaySession<HypergraphStore>) -> Vec<ToldStrike> {
    let graph = session.graph_session().graph();
    let resolver = session.graph_session().stable_resolver();
    let sites: BTreeMap<_, _> = session
        .labor()
        .bindings()
        .iter()
        .map(|row| (row.subject(), row.pool().site_id().as_bytes()))
        .collect();
    let homes: BTreeMap<_, _> = session
        .labor()
        .households()
        .iter()
        .map(|row| (row.subject(), row.principal().as_bytes()))
        .collect();
    let count = |value| company_graph::whole_number(value).expect("a whole count");
    let mut told: Vec<_> = graph
        .hyperedges("STRIKE")
        .into_iter()
        .map(|id| {
            let StableElementKey::Hyperedge { local_name, .. } =
                resolver.hyperedge_key(id).expect("a named strike")
            else {
                panic!("a strike is a hyperedge");
            };
            assert_eq!(local_name, &format!("strike-m{}", id.0));
            let on_tie = |field| {
                count(
                    graph
                        .hyperedge_attribute(id, field)
                        .expect("a strike carries its fields"),
                )
            };
            let mut site = None;
            let mut parts = BTreeMap::new();
            for member in graph.members_of(id).expect("a standing tie") {
                let key = resolver.node_key(member).expect("a named member");
                if let Some(place) = sites.get(key) {
                    assert_eq!(site.replace(*place), None, "one workplace to a strike");
                    continue;
                }
                let on_member = |field| {
                    count(
                        graph
                            .membership_attribute(id, member, field)
                            .expect("a group carries its part"),
                    )
                };
                let part = (on_member("strike/hours"), on_member("strike/turns-out"));
                assert_eq!(parts.insert(homes[key], part), None, "a group appears once");
            }
            let end = usize::try_from(on_tie("strike/end")).expect("a small number");
            ToldStrike {
                site: site.expect("a strike has its workplace"),
                began: on_tie("strike/began"),
                turns: on_tie("strike/turns"),
                end: ENDS[end],
                parts,
            }
        })
        .collect();
    told.sort();
    told
}

fn withheld(period: u64, home: u8, hours: u64) -> WithheldReceipt {
    WithheldReceipt {
        period,
        member_id: StaffingMemberId::from_bytes([home; 32]),
        site_id: SiteId::from_bytes([10; 32]),
        payee: FinalDemandPrincipalId::from_bytes([home; 32]),
        rolls_hours: 160,
        withheld_hours: hours,
    }
}

#[test]
fn a_win_splits_consecutive_periods_and_a_gap_starts_a_new_strike() {
    let ledger = StrikeLedger {
        withheld: vec![
            withheld(1, 1, 10),
            withheld(1, 2, 20),
            withheld(2, 2, 4),
            withheld(3, 1, 5),
            withheld(4, 1, 0),
            withheld(5, 1, 7),
            withheld(7, 2, 8),
        ],
        won: BTreeSet::from([(SiteId::from_bytes([10; 32]), 3)]),
        withdrawn: BTreeSet::from([(SiteId::from_bytes([10; 32]), 4)]),
        last: 7,
        ..StrikeLedger::default()
    };
    let told = ledger.strikes();
    assert_eq!(
        told.iter()
            .map(|s| (s.began, s.turns, s.end))
            .collect::<Vec<_>>(),
        [
            (1, 2, "WON"),
            (3, 1, "CALLED_OFF"),
            (5, 1, "WENT_BACK"),
            (7, 1, "STANDING")
        ]
    );
    assert_eq!(
        told[0].parts,
        BTreeMap::from([([1; 32], (10, 1)), ([2; 32], (24, 2))])
    );
}

#[test]
fn withdrawing_at_one_workplace_does_not_end_another_call_or_cancel_a_win() {
    let here = SiteId::from_bytes([10; 32]);
    let there = SiteId::from_bytes([11; 32]);
    let ends = |raises: Vec<SiteId>| {
        let mut ledger = StrikeLedger {
            withheld: vec![
                withheld(1, 1, 12),
                WithheldReceipt {
                    site_id: there,
                    ..withheld(1, 2, 15)
                },
            ],
            last: 2,
            ..StrikeLedger::default()
        };
        ledger.decisions(1, [here].into(), false, []);
        ledger.decisions(2, BTreeSet::new(), true, raises);
        ledger
            .strikes()
            .into_iter()
            .map(|s| (s.site, s.end))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ends(vec![]),
        [
            (here.as_bytes(), "CALLED_OFF"),
            (there.as_bytes(), "WENT_BACK")
        ]
    );
    assert_eq!(
        ends(vec![here]),
        [(here.as_bytes(), "WON"), (there.as_bytes(), "WENT_BACK")]
    );
    assert_eq!(
        ends(vec![there]),
        [(here.as_bytes(), "CALLED_OFF"), (there.as_bytes(), "WON")]
    );
}
