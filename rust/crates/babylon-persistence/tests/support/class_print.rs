//! A print of the class hypergraph of ADR342, read after each close and never asserted.
//!
//! Three tables from the graph's `CLASS` hyperedges alone: the country's six relations, one
//! place's six relations, and the places with the most lumpen persons. Persons and hours on the
//! clock print as the reading wrote them. Income, hours brought back through wages, hours of
//! unknown kind and units never measured are stored in millionths and print in whole dollars,
//! hours and units, rounded toward zero.
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The relations in their declaration order, which is the ordinal the graph stores.
pub const RELATIONS: [&str; 6] = [
    "PROLETARIAT",
    "LABOUR_ARISTOCRACY",
    "LABOUR_RESERVE",
    "LUMPEN",
    "OWNERSHIP",
    "PUBLIC_REVENUE",
];
/// The first two relations sell labour power, so only they carry hours back through wages.
const WAGE_SELLING: usize = 2;
const LUMPEN: usize = 3;
const MILLION: u128 = 1_000_000;

/// The amounts of one relation summed over household members.
#[derive(Clone, Copy, Default)]
pub struct Amounts {
    persons: u128,
    hours: u128,
    income: u128,
    commanded: u128,
    unknown: u128,
    unmeasured: u128,
}

impl Amounts {
    fn add(&mut self, other: &Self) {
        self.persons += other.persons;
        self.hours += other.hours;
        self.income += other.income;
        self.commanded += other.commanded;
        self.unknown += other.unknown;
        self.unmeasured += other.unmeasured;
    }

    fn row(&self, relation: usize) -> String {
        let wage_only = |value: u128| {
            if relation < WAGE_SELLING {
                (value / MILLION).to_string()
            } else {
                "-".to_owned()
            }
        };
        format!(
            "  {:<20}{:>14}{:>16}{:>18}{:>18}{:>16}{:>18}",
            RELATIONS[relation],
            self.persons,
            self.hours,
            self.income / MILLION,
            wage_only(self.commanded),
            wage_only(self.unknown),
            wage_only(self.unmeasured),
        )
    }
}

/// One place's six relations, and whether its households were banded this period.
#[derive(Clone, Copy, Default)]
pub struct Place {
    classes: [Amounts; 6],
    banded: bool,
}

/// Every place's class reading of one period, by county FIPS.
pub struct Reading {
    places: BTreeMap<u128, Place>,
}

fn hyperedge_integer(graph: &HypergraphStore, hyperedge: HyperedgeId, field: &str) -> u128 {
    super::integer(
        graph
            .hyperedge_attribute(hyperedge, field)
            .expect("a class hyperedge carries its relation and place"),
    )
}

/// One membership amount as the exact integer the reading wrote. Money stands on the
/// membership's exact Currency lane; persons and hours stand in binary64 slots.
pub fn membership_amount(
    graph: &HypergraphStore,
    hyperedge: HyperedgeId,
    member: NodeId,
    field: &str,
) -> u128 {
    if ["workforce/wages", "owners/distributions", "class/income"].contains(&field) {
        let amount = graph
            .membership_attribute_currency(hyperedge, member, field)
            .expect("the membership carries the amount");
        return u128::try_from(amount.micro_units()).expect("a class amount is nonnegative");
    }
    super::integer(
        graph
            .membership_attribute(hyperedge, member, field)
            .expect("the membership carries the field"),
    )
}

fn member_amounts(graph: &HypergraphStore, hyperedge: HyperedgeId) -> Amounts {
    let mut sum = Amounts::default();
    for member in graph.members_of(hyperedge).expect("the hyperedge exists") {
        if graph.node_type_of(member).expect("the member exists") != "HOUSEHOLD" {
            continue;
        }
        let amount = |field| membership_amount(graph, hyperedge, member, field);
        sum.add(&Amounts {
            persons: amount("class/persons"),
            hours: amount("class/hours"),
            income: amount("class/income"),
            commanded: amount("class/hours-commanded"),
            unknown: amount("class/hours-unknown"),
            unmeasured: amount("class/units-unmeasured"),
        });
    }
    sum
}

impl Reading {
    /// Read every `CLASS` hyperedge of the graph.
    pub fn read(graph: &HypergraphStore) -> Self {
        let mut places: BTreeMap<u128, Place> = BTreeMap::new();
        for hyperedge in graph.hyperedges("CLASS") {
            let relation = usize::try_from(hyperedge_integer(graph, hyperedge, "class/relation"))
                .expect("a relation ordinal");
            let fips = hyperedge_integer(graph, hyperedge, "class/county-fips");
            let place = places.entry(fips).or_default();
            place.classes[relation].add(&member_amounts(graph, hyperedge));
            if relation == LUMPEN {
                place.banded = hyperedge_integer(graph, hyperedge, "class/banded") == 1;
            }
        }
        Self { places }
    }

    fn country(&self) -> [Amounts; 6] {
        let mut sum = [Amounts::default(); 6];
        for place in self.places.values() {
            for (total, amounts) in sum.iter_mut().zip(&place.classes) {
                total.add(amounts);
            }
        }
        sum
    }

    fn not_banded(&self) -> usize {
        self.places.values().filter(|place| !place.banded).count()
    }
}

fn table(title: String, classes: &[Amounts; 6]) -> Vec<String> {
    let mut lines = vec![
        title,
        format!(
            "  {:<20}{:>14}{:>16}{:>18}{:>18}{:>16}{:>18}",
            "relation", "persons", "hours", "income $", "commanded h", "unknown h", "unmeasured u"
        ),
    ];
    lines.extend(
        classes
            .iter()
            .enumerate()
            .map(|(relation, amounts)| amounts.row(relation)),
    );
    lines
}

/// The country's table and each named place's table for one period.
pub fn period_lines(period: u64, reading: &Reading, named: &[(u128, &str)]) -> Vec<String> {
    let mut lines = table(
        format!(
            "CLASS period {period} COUNTRY: {} places, {} not banded",
            reading.places.len(),
            reading.not_banded()
        ),
        &reading.country(),
    );
    for (fips, name) in named {
        match reading.places.get(fips) {
            Some(place) => lines.extend(table(
                format!(
                    "CLASS period {period} {name} ({fips:05}): banded {}",
                    if place.banded { "yes" } else { "no" }
                ),
                &place.classes,
            )),
            None => lines.push(format!(
                "CLASS period {period} {name} ({fips:05}): no class hyperedge"
            )),
        }
    }
    lines.push(String::new());
    lines
}

/// The `count` places with the most lumpen persons, with their persons in every relation.
pub fn lumpen_lines(period: u64, reading: &Reading, count: usize) -> Vec<String> {
    let mut ranked: Vec<(&u128, &Place)> = reading.places.iter().collect();
    ranked.sort_by(|a, b| {
        b.1.classes[LUMPEN]
            .persons
            .cmp(&a.1.classes[LUMPEN].persons)
            .then(a.0.cmp(b.0))
    });
    let mut header = format!("  {:<6}{:>8}", "fips", "banded");
    for relation in RELATIONS {
        write!(header, "{relation:>20}").expect("a string takes text");
    }
    let mut lines = vec![
        format!("CLASS period {period} the {count} places with the most lumpen persons"),
        header,
    ];
    for (fips, place) in ranked.into_iter().take(count) {
        let mut line = format!("  {fips:05} {:>8}", if place.banded { "yes" } else { "no" });
        for amounts in &place.classes {
            write!(line, "{:>20}", amounts.persons).expect("a string takes text");
        }
        lines.push(line);
    }
    lines
}
