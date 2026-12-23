//! The politics of the regions abroad as a period closed (ADR392), as lines of print for a play of the game.
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_tick::labour_access;
use babylon_tick::material_replay::MaterialReplaySession;

/// One line a region whose rulers live on a cut of what leaves, broken away or not: the movement's hours over the
/// police's, the part of its hours that wages bring back, its members, the hours sent to it, and what broke it. The
/// last line is the country's people at work.
pub fn lines(live: &MaterialReplaySession<HypergraphStore>) -> Vec<String> {
    let graph = live.graph_session().graph();
    let period = live.completed_tick();
    let mut lines = Vec::new();
    for node in graph.nodes(labour_access::REGION) {
        let read = |field: &str| graph.node_attribute(node, field).expect("a region's field");
        if read("region/holder") < 2.0 {
            continue;
        }
        let region = ForeignCounterpart::ALL
            .into_iter()
            .find(|region| {
                f64::from(*region as u32)
                    .total_cmp(&read("region/code"))
                    .is_eq()
            })
            .expect("a region's code");
        lines.push(format!(
            "POLITICS {period} {}: movement/police {:.4}, back/given {:.3}, members {:.3}m of {:.1}m, police {:.1}m h, \
             aid {:.1}m h, cause {}, since {}",
            region.as_str(),
            read("region/movement-hours") / read("region/police-hours").max(1.0),
            read("region/hours-back") / read("region/hours-given").max(1.0),
            read("region/members") / 1e6,
            read("region/persons") / 1e6,
            read("region/police-hours") / 1e6,
            read("region/aid-hours") / 1e6,
            read("region/cause"),
            read("region/limited-since"),
        ));
    }
    for node in graph.nodes(labour_access::COUNTRY) {
        let at_work = graph
            .node_attribute(node, labour_access::AT_WORK)
            .expect("the country's people at work");
        lines.push(format!("POLITICS {period} home: at work {at_work:.0}"));
    }
    lines
}
