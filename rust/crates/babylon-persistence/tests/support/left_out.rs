//! Where the people work whom the transfer from abroad misses, and whom of them our members met: what a player reads on
//! the workplace page, for a test player that goes to them.

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::GraphSubstrate;
use babylon_practice_contract::{
    OrganizerChoice, OrganizerInquiry, OrganizerStrikeTerms, OrganizerView,
};
use babylon_tick::company_graph;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{WorkplaceMemory, PERSON};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

type Live = MaterialReplaySession<HypergraphStore>;

/// The people of one workplace of the county.
struct Place {
    at: OrganizerStrikeTerms,
    at_work: u64,
    missed: u64,
    met: u64,
    came_over: u64,
}

/// Every workplace of the county that has somebody the transfer misses, the most first.
fn places(live: &Live) -> Vec<Place> {
    let register = live.material();
    let (config, Some(memory)) = (
        register.organizer_config().expect("the organizer's terms"),
        register.class_hours(),
    ) else {
        return Vec::new();
    };
    let nodes: BTreeMap<_, _> = live
        .labor()
        .bindings()
        .iter()
        .map(|row| (row.pool().site_id().as_bytes(), row.subject()))
        .collect();
    let session = live.graph_session();
    let (graph, resolver) = (session.graph(), session.stable_resolver());
    let ours = config.strike.into_iter();
    let county = config.county_workplaces.iter().map(|row| row.workplace);
    let mut places: Vec<_> = ours
        .chain(county)
        .map(|at| {
            let Some(StableElementKey::Node { local_name, .. }) = nodes.get(&at.site_id) else {
                panic!("a workplace is a node");
            };
            let node = resolver
                .node_handle_by_local_name(local_name)
                .expect("a node");
            let (mut at_work, mut missed) = (0, 0);
            for edge in graph.hyperedges_of(node, "WORKFORCE").expect("its crews") {
                for member in graph.members_of(edge).expect("who works there") {
                    if member == node {
                        continue;
                    }
                    let people = |field: &str| {
                        let count = graph
                            .membership_attribute(edge, member, field)
                            .expect("a count");
                        company_graph::whole_number(count).expect("whole people")
                    };
                    at_work += people("workforce/employed");
                    missed += people("workforce/left-out");
                }
            }
            let kept = memory
                .workplaces
                .iter()
                .find(|(site, _)| site.as_bytes() == at.site_id)
                .map(|(_, place)| place);
            Place {
                at,
                at_work,
                missed,
                met: kept.map_or(0, WorkplaceMemory::met_in_a_year),
                came_over: kept.map_or(0, |place| place.won.values().sum::<u64>() / PERSON),
            }
        })
        .filter(|place| place.missed > 0)
        .collect();
    places.sort_by_key(|place| (Reverse(place.missed), place.at.site_id));
    places
}

/// Where they work: all of them in the county, then the places with the most and every place where we met somebody.
pub(crate) fn line(live: &Live) -> String {
    let places = places(live);
    let sum = |of: fn(&Place) -> u64| places.iter().map(of).sum::<u64>();
    let rows: Vec<_> = places
        .iter()
        .enumerate()
        .filter(|(rank, place)| *rank < 6 || place.met > 0)
        .map(|(_, place)| {
            let [a, b, c, d, ..] = place.at.site_id;
            format!(
                "{a:02x}{b:02x}{c:02x}{d:02x} {} of {} met {} came {}",
                place.missed, place.at_work, place.met, place.came_over
            )
        })
        .collect();
    format!(
        "MISSED {} of {} at work in {} places, met {} came {} | {}",
        sum(|place| place.missed),
        sum(|place| place.at_work),
        places.len(),
        sum(|place| place.met),
        sum(|place| place.came_over),
        rows.join("; ")
    )
}

/// The next step towards them: look over the workplace with the most of them where none of ours works, then organize
/// there.
pub(crate) fn go(
    live: &Live,
    view: &OrganizerView,
    ready: bool,
) -> Option<(OrganizerChoice, &'static str)> {
    let slices = view.meeting.iter().flat_map(|meeting| &meeting.slices);
    let crews: BTreeSet<_> = slices.map(|row| row.site_id).collect();
    let open: BTreeSet<_> = view
        .county_workplaces
        .iter()
        .map(|row| row.workplace.site_id)
        .collect();
    let next = places(live)
        .into_iter()
        .find(|place| open.contains(&place.at.site_id) && !crews.contains(&place.at.site_id))?;
    let workplace = next.at;
    let known = view
        .investigated_workplaces
        .iter()
        .any(|row| row.workplace == workplace);
    if !known {
        let inquiry = OrganizerInquiry::Workplace(workplace);
        return Some((
            OrganizerChoice::Inquiry(inquiry),
            "look over the lowest paid",
        ));
    }
    ready.then_some((
        OrganizerChoice::OrganizeAt { workplace },
        "organize the lowest paid",
    ))
}
