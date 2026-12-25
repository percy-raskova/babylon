//! The strikes a played game's graph tells of, set against the game's own books (ADR502).
//!
//! The ledger keeps every period's withheld-hours receipts, the workplace the organization's call stood at as the
//! period opened, and the contracts won, and from them alone writes out each strike the long way: every unbroken
//! run of periods out at one workplace, cut where a contract says it was won.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId, WithheldReceipt};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, MaterialWorldRegister};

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

/// What the books have said so far.
#[derive(Default)]
pub(crate) struct StrikeLedger {
    withheld: Vec<WithheldReceipt>,
    called: BTreeMap<u64, SiteId>,
    won: BTreeSet<(SiteId, u64)>,
    last: u64,
}

impl StrikeLedger {
    /// The world as a period opens, and the hours withheld in it.
    pub(crate) fn period(&mut self, opening: &MaterialWorldRegister, withheld: &[WithheldReceipt]) {
        self.last = opening.completed_tick() + 1;
        self.withheld.extend_from_slice(withheld);
        let (Some(config), Some(state)) = (opening.organizer_config(), opening.organizer_state())
        else {
            return;
        };
        if let Some(call) = material_world::strike_calls(config, state).first() {
            self.called.insert(self.last, call.site_id);
        }
        for row in state.organization.iter().flat_map(|book| &book.contracts) {
            self.won
                .insert((SiteId::from_bytes(row.site_id), row.from_period));
        }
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
            } else if self.called.get(&after) == Some(site) {
                ENDS[3]
            } else {
                ENDS[2]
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
    let count = |value: f64| {
        assert!(
            value >= 0.0 && value.fract() == 0.0,
            "a whole count: {value}"
        );
        format!("{value:.0}").parse::<u64>().expect("a count")
    };
    let mut told: Vec<_> = graph
        .hyperedges("STRIKE")
        .into_iter()
        .map(|id| {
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
                parts.insert(
                    homes[key],
                    (on_member("strike/hours"), on_member("strike/turns-out")),
                );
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
