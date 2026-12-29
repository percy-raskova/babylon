//! The politics of the regions abroad as a period closed (ADR392), and what the country lives on from them, as lines
//! of print for a play of the game.
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_tick::labour_access;
use babylon_tick::material_replay::MaterialReplaySession;

/// The hours of imperial rent on the class bodies, in millions, and the persons who sell labour power (the
/// proletariat and the labour aristocracy) by corner, a person each: one county's movement turns thousands.
pub fn rent_line(live: &MaterialReplaySession<HypergraphStore>) -> String {
    const CORNERS: [(f64, &str); 5] = [
        (0.0, "unread"),
        (1.0, "liberal"),
        (2.0, "revolutionary"),
        (3.0, "fascist"),
        (4.0, "stranded"),
    ];
    let graph = live.graph_session().graph();
    let rent: f64 = graph
        .nodes("CLASS_BODY")
        .into_iter()
        .map(|body| {
            graph
                .node_attribute(body, "class-body/imperial-rent")
                .expect("a class body's rent")
        })
        .sum();
    let mut persons = [0.0; CORNERS.len()];
    for class in graph.hyperedges("CLASS") {
        let relation = graph
            .hyperedge_attribute(class, "class/relation")
            .expect("a class's relation");
        if relation > 1.0 {
            continue;
        }
        for member in graph.members_of(class).expect("the class's members") {
            let read = |field| graph.membership_attribute(class, member, field);
            let amount = |field| read(field).expect("the orientation's field");
            if read("class/corner").is_err() {
                continue;
            }
            let without = amount("class/without");
            for (corner, count) in [
                ("class/corner", amount("class/persons") - without),
                ("class/corner-without", without),
            ] {
                let at = CORNERS
                    .iter()
                    .position(|(code, _)| code.total_cmp(&amount(corner)).is_eq())
                    .expect("a corner's code");
                persons[at] += count;
            }
        }
    }
    format!(
        "RENT {} {:.1}m hours; {}",
        live.completed_tick(),
        rent / 1e12,
        CORNERS
            .iter()
            .zip(persons)
            .map(|((_, name), persons)| format!("{name} {persons:.0}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// What broke a region away, by the code `labour-access.bsl` writes.
fn cause(code: f64) -> &'static str {
    match format!("{code:.0}").as_str() {
        "1" => "its own movement grew past its police",
        "2" => "the help of other movements carried it",
        "3" => "its police shrank",
        _ => "the cause is not written",
    }
}

/// One line a region whose rulers live on a cut of what leaves, broken away or not: the movement's hours over the
/// police's, the part of its hours that wages bring back, its members, the hours sent to it, and what broke it. A
/// region that broke away in this period has a `REGION-LEFT` line before its own. The
/// last line is the country's people at work, what a person paid for needed goods and how many went without.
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
        let since = format!("{:.0}", read("region/limited-since"));
        if read("region/holder") > 2.0 && since == period.to_string() {
            lines.push(format!(
                "REGION-LEFT {period} {}: {}",
                region.as_str(),
                cause(read("region/cause"))
            ));
        }
        lines.push(format!(
            "POLITICS {period} {}: movement/police {:.4}, back/given {:.3}, members {:.3}m of {:.1}m, police {:.1}m h, \
             aid {:.1}m h, needs unmet {:.1}%, cause {}, since {}",
            region.as_str(),
            read("region/movement-hours") / read("region/police-hours").max(1.0),
            read("region/hours-back") / read("region/hours-given").max(1.0),
            read("region/members") / 1e6,
            read("region/persons") / 1e6,
            read("region/police-hours") / 1e6,
            read("region/aid-hours") / 1e6,
            read("region/needs-unmet-bps") / 100.0,
            read("region/cause"),
            read("region/limited-since"),
        ));
    }
    for node in graph.nodes(labour_access::COUNTRY) {
        let read = |field| {
            graph
                .node_attribute(node, field)
                .expect("the country's measure")
        };
        lines.push(format!(
            "POLITICS {period} home: at work {:.0}, paid ${:.2} for needed goods, went without {:.0}",
            read(labour_access::AT_WORK),
            read(labour_access::NEEDS_PAID) / 1e6,
            read(labour_access::WENT_WITHOUT),
        ));
    }
    lines
}
