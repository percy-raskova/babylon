//! The politics of the regions abroad as a period closed (ADR392), and what the country lives on from them, as lines
//! of print for a play of the game.
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_tick::class_orientation::LEANINGS;
use babylon_tick::labour_access;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::PERSON;

#[allow(
    clippy::cast_precision_loss,
    reason = "a printed figure keeps six digits, and a double holds fifteen"
)]
fn dollars(micros: i128) -> f64 {
    micros as f64 / 1e6
}

const WAYNE_FIPS: f64 = 26163.0;

/// The persons who sell labour power in one place or in all: below the line of the transfer and above it, then by how
/// they lean (ADR425).
#[derive(Default)]
struct Sellers {
    by_line: [f64; 2],
    leaning: [f64; LEANINGS.len()],
    /// In dollars.
    pay: f64,
    clock: f64,
    commanded: f64,
    /// On the clock and at home.
    given: f64,
}

impl Sellers {
    fn shown(&self) -> String {
        let [below, above] = self.by_line;
        let leaning = LEANINGS
            .iter()
            .zip(self.leaning)
            .map(|(field, persons)| format!("{} {persons:.0}", field.trim_start_matches("class/")))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "below the line {below:.0}, above {above:.0}, {leaning}; paid ${:.2} an hour, the world pays \
             ${:.2} for an hour given, {:.2} hours given for one on the clock, so the line is ${:.2}",
            self.pay / self.clock,
            self.pay / self.commanded,
            self.given / self.clock,
            self.pay / self.commanded * self.given / self.clock,
        )
    }
}

/// The hours of imperial rent on the class bodies, in millions, and the persons who sell labour power (the
/// proletariat and the labour aristocracy), in the country and in Wayne: one county's movement turns thousands.
pub fn rent_line(live: &MaterialReplaySession<HypergraphStore>) -> String {
    let graph = live.graph_session().graph();
    let [mut country, mut wayne] = [Sellers::default(), Sellers::default()];
    let mut rent = 0.0;
    for body in graph.nodes("CLASS_BODY") {
        let read = |field| {
            graph
                .node_attribute(body, field)
                .expect("a class body's sum")
        };
        rent += read("class-body/imperial-rent");
        country.given += read("class-body/hours-given");
        if read("class-body/county-fips")
            .total_cmp(&WAYNE_FIPS)
            .is_eq()
        {
            wayne.given += read("class-body/hours-given");
        }
    }
    for class in graph.hyperedges("CLASS") {
        let of_class = |field| {
            graph
                .hyperedge_attribute(class, field)
                .expect("a class names its relation and place")
        };
        let side = match of_class("class/relation") {
            0.0 => 0,
            1.0 => 1,
            _ => continue,
        };
        let in_wayne = of_class("class/county-fips").total_cmp(&WAYNE_FIPS).is_eq();
        for member in graph.members_of(class).expect("the class's members") {
            let read = |field| {
                graph
                    .membership_attribute(class, member, field)
                    .unwrap_or(0.0)
            };
            for sellers in std::iter::once(&mut country).chain(in_wayne.then_some(&mut wayne)) {
                sellers.by_line[side] += read("class/persons");
                sellers.clock += read("class/hours");
                sellers.commanded += read("class/hours-commanded");
                sellers.pay += graph
                    .membership_attribute_currency(class, member, "class/income")
                    .map_or(0.0, |amount| dollars(amount.micro_units()));
                for (sum, field) in sellers.leaning.iter_mut().zip(LEANINGS) {
                    *sum += read(field);
                }
            }
        }
    }
    let [mut looking_down, mut turned, mut won] = [0_u64; 3];
    if let Some(memory) = live.material().class_hours() {
        for group in memory.groups.values() {
            looking_down += group.looking_down;
            turned += group.turned;
        }
        for workplace in memory.workplaces.values() {
            won += workplace.won.values().sum::<u64>() / PERSON;
        }
    }
    format!(
        "RENT {} {:.1}m hours; {}; Wayne {}; lost ground in the country {}, {turned} of them for getting it back; \
         came over for having nothing to lose {won}",
        live.completed_tick(),
        rent / 1e6,
        country.shown(),
        wayne.shown(),
        looking_down + turned,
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
        assert_eq!(read("region/police-bps"), 10000.0);
        assert_eq!(read("region/holder"), 2.0);
        lines.push(format!(
            "CONTROL {period} {} persons={} given={} back={} tax={} police={} members={} movement={} aid={}",
            region.as_str(), read("region/persons"), read("region/hours-given"), read("region/hours-back"),
            read("region/state-hours"), read("region/police-hours"), read("region/members"),
            read("region/movement-hours"), read("region/aid-hours"),
        ));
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
