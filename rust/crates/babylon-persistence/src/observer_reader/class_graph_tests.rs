//! The county's class graph is aggregated from stored rows alone, exactly or not at all.

use super::{
    ClassLink, ClassLinkTarget, ClassNode, ClassOrientation, ClassRelation, ClassSurvival,
    CountyClassGraph, HouseholdGroup, HouseholdTie, MovementStanding, ObserverEconomyError,
    OtherOwners, OwnerNode, OwnersAggregate, PublicClassGraph, PublicClassLink, PublicLinkTarget,
    StoredBody, StoredClassGraph, StoredHyperedge, StoredMember, SurvivalWeighing, WorkforceGroup,
    WorkforceGroupKey, WorkplacePlacement,
};
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::geography::CountyGeoid;
use std::collections::BTreeMap;

const MILLION: f64 = 1_000_000.0;

fn wayne() -> CountyGeoid {
    CountyGeoid::try_from("26163").expect("a county of Michigan")
}

fn values(fields: &[(&str, f64)]) -> BTreeMap<String, u64> {
    fields
        .iter()
        .map(|(field, value)| ((*field).to_owned(), value.to_bits()))
        .collect()
}

/// The membership fields that are money, which stand on the exact lane in micro-units.
const MONEY: [&str; 4] = [
    "class/income",
    "class/rent-share",
    "workforce/wages",
    "owners/distributions",
];

/// A stored membership: its money on the exact lane and its other amounts as binary64 bits.
fn member(name: &str, fields: &[(&str, f64)]) -> StoredMember {
    let (money, counts): (Vec<_>, Vec<_>) = fields
        .iter()
        .copied()
        .partition(|(field, _)| MONEY.contains(field));
    StoredMember {
        name: name.to_owned(),
        values: values(&counts),
        money: money
            .into_iter()
            .map(|(field, value)| {
                let micros = super::exact_integer(value.to_bits()).expect("a whole test amount");
                (field.to_owned(), i128::from(micros))
            })
            .collect(),
    }
}

/// A class membership that nobody has read the leaning of: persons, hours, income, then hours commanded.
fn class_member(name: &str, amounts: [f64; 4]) -> StoredMember {
    member(
        name,
        &[
            ("class/persons", amounts[0]),
            ("class/hours", amounts[1]),
            ("class/income", amounts[2]),
            ("class/hours-commanded", amounts[3]),
            ("class/liberal", 0.0),
            ("class/revolutionary", 0.0),
            ("class/fascist", 0.0),
            ("class/stranded", 0.0),
        ],
    )
}

fn ordinal(relation: ClassRelation) -> f64 {
    match relation {
        ClassRelation::Proletariat => 0.0,
        ClassRelation::LabourAristocracy => 1.0,
        ClassRelation::LabourReserve => 2.0,
        ClassRelation::Lumpen => 3.0,
        ClassRelation::Ownership => 4.0,
        ClassRelation::PublicRevenue => 5.0,
    }
}

fn class_edge(relation: ClassRelation, members: Vec<StoredMember>) -> StoredHyperedge {
    let mut fields = vec![
        ("class/relation", ordinal(relation)),
        ("class/county-fips", 26163.0),
    ];
    if relation == ClassRelation::Lumpen {
        fields.push(("class/banded", 1.0));
    }
    StoredHyperedge {
        local_name: format!("class-26163-{}", relation.tag()),
        values: values(&fields),
        members,
    }
}

/// Six class hyperedges over three households; `amounts` names the nonzero memberships.
fn classes(amounts: &[(ClassRelation, &str, [f64; 4])]) -> Vec<StoredHyperedge> {
    ClassRelation::ALL
        .into_iter()
        .map(|relation| {
            let members = ["h1", "h2", "h3"]
                .into_iter()
                .map(|home| {
                    let found = amounts
                        .iter()
                        .find(|(at, name, _)| *at == relation && *name == home)
                        .map_or([0.0; 4], |(_, _, found)| *found);
                    class_member(home, found)
                })
                .collect();
            class_edge(relation, members)
        })
        .collect()
}

fn anchor(name: &str) -> StoredMember {
    member(name, &[])
}

/// A workforce membership: employed, left out of the transfer, hours, then wages.
fn worker(name: &str, amounts: [f64; 4]) -> StoredMember {
    member(
        name,
        &[
            ("workforce/employed", amounts[0]),
            ("workforce/left-out", amounts[1]),
            ("workforce/hours", amounts[2]),
            ("workforce/wages", amounts[3]),
        ],
    )
}

fn workforce(workplace: &str, members: Vec<StoredMember>) -> StoredHyperedge {
    let mut all = vec![anchor(workplace)];
    all.extend(members);
    StoredHyperedge {
        local_name: format!("workforce-{workplace}"),
        values: BTreeMap::new(),
        members: all,
    }
}

fn owners(company: &str, claimants: &[(&str, f64)]) -> StoredHyperedge {
    let mut members = vec![anchor(company)];
    members.extend(
        claimants
            .iter()
            .map(|(home, paid)| member(home, &[("owners/distributions", *paid)])),
    );
    StoredHyperedge {
        local_name: format!("owners-{company}"),
        values: BTreeMap::new(),
        members,
    }
}

fn workplaces() -> BTreeMap<&'static str, (EconomicFunction, WorkplacePlacement)> {
    BTreeMap::from([
        (
            "plant",
            (
                EconomicFunction::Manufacturing,
                WorkplacePlacement::InCounty,
            ),
        ),
        (
            "depot",
            (
                EconomicFunction::Manufacturing,
                WorkplacePlacement::InCounty,
            ),
        ),
        (
            "office",
            (
                EconomicFunction::BusinessServices,
                WorkplacePlacement::OutsideCounty,
            ),
        ),
        (
            "idle",
            (EconomicFunction::Food, WorkplacePlacement::InCounty),
        ),
    ])
}

fn stored() -> StoredClassGraph {
    let mut owner_edges: Vec<StoredHyperedge> = (0..10_u8)
        .map(|index| {
            let paid = f64::from(index + 1) * MILLION;
            let name = format!("c{index:02}");
            if index == 5 {
                owners(&name, &[("h1", 0.0), ("h3", paid), ("x9", 99.0 * MILLION)])
            } else {
                owners(&name, &[("h3", paid)])
            }
        })
        .collect();
    owner_edges.reverse();
    StoredClassGraph {
        classes: classes(&[
            (
                ClassRelation::Proletariat,
                "h1",
                [10.0, 400.0, 5.0 * MILLION, 3.0],
            ),
            (
                ClassRelation::Proletariat,
                "h2",
                [4.0, 100.0, 2.0 * MILLION, 0.0],
            ),
            (
                ClassRelation::LabourAristocracy,
                "h3",
                [2.0, 80.0, 9.0 * MILLION, 90.0],
            ),
            (ClassRelation::Lumpen, "h2", [1.0, 0.0, 0.0, 0.0]),
            (
                ClassRelation::Ownership,
                "h3",
                [0.0, 0.0, 7.0 * MILLION, 0.0],
            ),
        ]),
        workforces: vec![
            workforce(
                "plant",
                vec![
                    worker("h1", [8.0, 1.0, 320.0, 4.0 * MILLION]),
                    worker("h2", [2.0, 0.0, 60.0, MILLION]),
                    worker("x9", [50.0, 5.0, 2000.0, 30.0 * MILLION]),
                ],
            ),
            workforce("depot", vec![worker("h1", [2.0, 0.0, 80.0, MILLION])]),
            workforce(
                "office",
                vec![worker("h3", [2.0, 0.0, 80.0, 9.0 * MILLION])],
            ),
            workforce("ghost", vec![worker("h2", [1.0, 0.0, 40.0, MILLION])]),
            workforce("idle", vec![worker("h1", [0.0; 4])]),
        ],
        owners: owner_edges,
        rents: BTreeMap::new(),
        given: BTreeMap::new(),
        bodies: BTreeMap::new(),
    }
}

fn read() -> CountyClassGraph {
    super::aggregate(wayne(), &stored(), &workplaces()).expect("the stored rows are whole")
}

fn group(function: Option<EconomicFunction>, placement: WorkplacePlacement) -> WorkforceGroupKey {
    WorkforceGroupKey {
        function,
        placement,
    }
}

#[test]
fn a_class_node_sums_its_households_exactly() {
    let graph = read();
    assert_eq!(graph.county, wayne());
    assert_eq!(graph.households, 3);
    assert_eq!(
        graph.classes.map(|node| node.relation),
        ClassRelation::ALL,
        "the six relations stand in declaration order"
    );
    assert_eq!(
        graph.classes[0],
        ClassNode {
            relation: ClassRelation::Proletariat,
            households: 2,
            persons: 14,
            hours: 500,
            income_micros: 7_000_000,
            hours_commanded_micros: 3_000_000,
            hours_given_micros: None,
            imperial_rent_micros: None,
            survival: None,
            banded: None,
            // Memberships written before the first period is read carry no leaning.
            orientation: ClassOrientation {
                unread: 14,
                ..ClassOrientation::default()
            },
        }
    );
    assert_eq!(graph.classes[2].households, 0);
    assert_eq!(graph.classes[3].banded, Some(true));
    assert_eq!(graph.classes[3].persons, 1);
    // Income without a person still places the household in the relation.
    assert_eq!(graph.classes[4].households, 1);
    assert_eq!(graph.classes[4].income_micros, 7_000_000);
}

#[test]
fn a_workforce_group_sums_only_this_countys_memberships() {
    let graph = read();
    assert_eq!(
        graph.workforces,
        vec![
            WorkforceGroup {
                key: group(None, WorkplacePlacement::Unknown),
                workplaces: 1,
                households: 1,
                employed: 1,
                left_out: 0,
                hours: 40,
                wages_micros: 1_000_000,
            },
            WorkforceGroup {
                key: group(
                    Some(EconomicFunction::BusinessServices),
                    WorkplacePlacement::OutsideCounty
                ),
                workplaces: 1,
                households: 1,
                employed: 2,
                left_out: 0,
                hours: 80,
                wages_micros: 9_000_000,
            },
            // The plant's commuters from another county and the idle workplace add nothing.
            WorkforceGroup {
                key: group(
                    Some(EconomicFunction::Manufacturing),
                    WorkplacePlacement::InCounty
                ),
                workplaces: 2,
                households: 2,
                employed: 12,
                left_out: 1,
                hours: 460,
                wages_micros: 6_000_000,
            },
        ]
    );
}

#[test]
fn the_largest_owners_are_named_and_the_others_stand_together() {
    let graph = read();
    let named: Vec<&str> = graph.owners.iter().map(|o| o.company.as_str()).collect();
    assert_eq!(
        named,
        ["c09", "c08", "c07", "c06", "c05", "c04", "c03", "c02"]
    );
    assert_eq!(
        graph.owners[4],
        OwnerNode {
            company: "c05".to_owned(),
            label: None,
            households: 2,
            distributions_micros: 6_000_000,
        }
    );
    assert_eq!(
        graph.other_owners,
        Some(OtherOwners {
            companies: 2,
            households: 1,
            distributions_micros: 3_000_000,
        })
    );
}

#[test]
fn equal_owners_rank_by_name_and_few_owners_leave_no_aggregate() {
    let mut rows = stored();
    rows.owners = vec![
        owners("zeta", &[("h1", MILLION)]),
        owners("alpha", &[("h2", MILLION)]),
        owners("elsewhere", &[("x9", 5.0 * MILLION)]),
    ];
    let graph = super::aggregate(wayne(), &rows, &workplaces()).expect("the stored rows are whole");
    let named: Vec<&str> = graph.owners.iter().map(|o| o.company.as_str()).collect();
    assert_eq!(named, ["alpha", "zeta"]);
    assert_eq!(graph.other_owners, None);
}

#[test]
fn a_link_counts_shared_households_and_apportions_nothing() {
    let graph = read();
    let of =
        |class| -> Vec<&ClassLink> { graph.links.iter().filter(|l| l.class == class).collect() };
    let link = |class, target, households| ClassLink {
        class,
        target,
        households,
    };
    let manufacturing = group(
        Some(EconomicFunction::Manufacturing),
        WorkplacePlacement::InCounty,
    );
    let unknown = group(None, WorkplacePlacement::Unknown);
    assert_eq!(
        of(ClassRelation::Proletariat),
        [
            &link(
                ClassRelation::Proletariat,
                ClassLinkTarget::Workforce(unknown),
                1
            ),
            &link(
                ClassRelation::Proletariat,
                ClassLinkTarget::Workforce(manufacturing),
                2
            ),
            &link(
                ClassRelation::Proletariat,
                ClassLinkTarget::Owner("c05".to_owned()),
                1
            ),
        ]
    );
    assert_eq!(
        of(ClassRelation::Lumpen),
        [
            &link(
                ClassRelation::Lumpen,
                ClassLinkTarget::Workforce(unknown),
                1
            ),
            &link(
                ClassRelation::Lumpen,
                ClassLinkTarget::Workforce(manufacturing),
                1
            ),
        ]
    );
    // The office, eight named owners and the other owners, each through the one household.
    let aristocracy = of(ClassRelation::LabourAristocracy);
    assert_eq!(aristocracy.len(), 10);
    assert!(aristocracy.iter().all(|l| l.households == 1));
    assert_eq!(
        aristocracy.last().map(|l| &l.target),
        Some(&ClassLinkTarget::OtherOwners)
    );
    assert_eq!(of(ClassRelation::LabourReserve), Vec::<&ClassLink>::new());
    assert!(graph.links.iter().all(|l| l.households > 0));
}

#[test]
fn money_no_binary64_holds_is_read_exactly() {
    let mut rows = stored();
    // 2^60 + 1 micro-units: past 2^53 and odd, so no binary64 holds it.
    rows.classes[0].members[0]
        .money
        .insert("class/income".to_owned(), (1 << 60) + 1);
    let graph = super::aggregate(wayne(), &rows, &workplaces()).expect("the stored rows are whole");
    assert_eq!(graph.classes[0].income_micros, (1 << 60) + 1 + 2_000_000);
}

#[test]
fn money_that_is_negative_or_past_its_range_refuses_the_reading() {
    for bad in [-1, 1_i128 << 64] {
        let mut rows = stored();
        rows.workforces[0].members[1]
            .money
            .insert("workforce/wages".to_owned(), bad);
        assert_eq!(
            super::aggregate(wayne(), &rows, &workplaces()),
            Err(ObserverEconomyError::InvalidProjection),
            "{bad} is refused"
        );
    }
}

#[test]
fn money_left_on_the_binary64_lane_refuses_the_reading() {
    let mut rows = stored();
    let member = &mut rows.workforces[0].members[1];
    let wages = member
        .money
        .remove("workforce/wages")
        .expect("a worker has wages");
    assert!(wages > 0);
    member
        .values
        .insert("workforce/wages".to_owned(), MILLION.to_bits());
    assert_eq!(
        super::aggregate(wayne(), &rows, &workplaces()),
        Err(ObserverEconomyError::InvalidProjection)
    );
}

#[test]
fn an_owner_with_money_alone_is_no_anchor() {
    let rows = stored();
    let owner = &rows.owners[0].members[1];
    assert!(owner.values.is_empty() && !owner.money.is_empty());
    super::aggregate(wayne(), &rows, &workplaces()).expect("one anchor in each relation");
}

#[test]
fn an_amount_that_is_not_a_nonnegative_integer_refuses_the_reading() {
    for bad in [
        0.5,
        -1.0,
        f64::NAN,
        f64::INFINITY,
        f64::MIN_POSITIVE / 2.0,
        2.0_f64.powi(64),
    ] {
        let mut rows = stored();
        rows.workforces[0].members[1]
            .values
            .insert("workforce/hours".to_owned(), bad.to_bits());
        assert_eq!(
            super::aggregate(wayne(), &rows, &workplaces()),
            Err(ObserverEconomyError::InvalidProjection),
            "{bad} is refused"
        );
    }
}

#[test]
fn a_workforce_cannot_leave_out_more_people_than_it_employs() {
    let mut rows = stored();
    rows.workforces[0].members[1]
        .values
        .insert("workforce/left-out".to_owned(), 9.0_f64.to_bits());
    assert_eq!(
        super::aggregate(wayne(), &rows, &workplaces()),
        Err(ObserverEconomyError::InvalidProjection)
    );
    assert_eq!(
        super::aggregate_public(wayne(), &rows, &workplaces()),
        Err(ObserverEconomyError::InvalidProjection)
    );
}

#[test]
fn a_sum_past_its_range_refuses_the_reading() {
    let mut rows = stored();
    for home in [0, 1] {
        rows.classes[0].members[home]
            .money
            .insert("class/income".to_owned(), 1 << 63);
    }
    assert_eq!(
        super::aggregate(wayne(), &rows, &workplaces()),
        Err(ObserverEconomyError::InvalidProjection)
    );
}

#[test]
fn a_class_hyperedge_of_another_shape_refuses_the_reading() {
    let mut missing = stored();
    missing.classes.pop();
    let mut swapped = stored();
    swapped.classes[1]
        .values
        .insert("class/relation".to_owned(), 0.0_f64.to_bits());
    let mut elsewhere = stored();
    elsewhere.classes[2]
        .values
        .insert("class/county-fips".to_owned(), 26161.0_f64.to_bits());
    let mut fieldless = stored();
    fieldless.classes[0].members[2].values.remove("class/hours");
    let mut unbanded = stored();
    unbanded.classes[3].values.remove("class/banded");
    let mut anchorless = stored();
    anchorless.workforces[1].members.remove(0);
    for rows in [missing, swapped, elsewhere, fieldless, unbanded, anchorless] {
        assert_eq!(
            super::aggregate(wayne(), &rows, &workplaces()),
            Err(ObserverEconomyError::InvalidProjection)
        );
    }
}

#[test]
fn a_county_without_households_reads_empty() {
    let graph = super::aggregate(wayne(), &StoredClassGraph::default(), &workplaces())
        .expect("no household is no fault");
    assert_eq!(graph.households, 0);
    assert!(graph
        .classes
        .iter()
        .all(|node| node.households == 0 && node.persons == 0 && node.banded.is_none()));
    assert_eq!(graph.workforces, []);
    assert_eq!(graph.owners, []);
    assert_eq!(graph.links, []);
    assert_eq!(graph.other_owners, None);
}

/// The stable graph state stores a hyperedge's members in name order, so a workplace or a
/// company stands wherever its name sorts among the households.
#[test]
fn an_anchor_is_found_wherever_its_name_sorts_among_the_households() {
    let mut rows = stored();
    for edge in rows.workforces.iter_mut().chain(&mut rows.owners) {
        edge.members.rotate_left(1);
    }
    assert_eq!(
        super::aggregate(wayne(), &rows, &workplaces()),
        Ok(read()),
        "the anchor last reads as the anchor first"
    );
    let mut middle = stored();
    middle.workforces[0].members.swap(0, 2);
    assert_eq!(
        super::aggregate(wayne(), &middle, &workplaces()),
        Ok(read())
    );
}

#[test]
fn a_relation_with_two_members_without_amounts_refuses_the_reading() {
    let mut rows = stored();
    rows.workforces[0].members.push(anchor("annex"));
    assert_eq!(
        super::aggregate(wayne(), &rows, &workplaces()),
        Err(ObserverEconomyError::InvalidProjection)
    );
}

#[test]
fn a_named_owner_takes_the_label_of_its_company_in_the_roster() {
    use crate::national_economy::companies::{CensusDivision, CompanyBand, CompanyKey};
    use babylon_kernel::economic_identity::EconomicFunction;
    use babylon_tick::company_graph;

    let scope = "economy/national-world";
    let making = CompanyKey {
        function: EconomicFunction::Manufacturing,
        band: CompanyBand::FirstNational,
        experiment_partition: None,
    };
    let care = CompanyKey {
        function: EconomicFunction::HouseholdServices,
        band: CompanyBand::Regional(CensusDivision::EastNorthCentral),
        experiment_partition: None,
    };
    let labels = super::company_labels(scope, [making, care]);
    let node = |key: CompanyKey| match company_graph::company_key(scope, key.id()) {
        babylon_graph::stable_element::StableElementKey::Node { local_name, .. } => local_name,
        other => panic!("a company is a node: {other:?}"),
    };
    assert_eq!(labels.len(), 2);
    assert_eq!(
        labels.get(&node(making)).map(String::as_str),
        Some("Manufacturing · National 1")
    );

    let mut graph = read();
    assert!(graph.owners.iter().all(|owner| owner.label.is_none()));
    graph.owners[0].company = node(care);
    super::label_owners(&mut graph, &labels);
    assert_eq!(
        graph.owners[0].label.as_deref(),
        Some("Household services · East North Central")
    );
    assert!(
        graph.owners[1..].iter().all(|owner| owner.label.is_none()),
        "a company the roster does not hold keeps its graph name alone"
    );
}

/// Stored hours of each class body of Wayne.
fn rents(amounts: [f64; 6]) -> BTreeMap<String, u64> {
    ClassRelation::ALL
        .into_iter()
        .zip(amounts)
        .map(|(relation, rent)| {
            (
                format!("class-body-26163-{}", relation.tag()),
                rent.to_bits(),
            )
        })
        .collect()
}

#[test]
fn a_class_node_reads_the_imperial_rent_and_the_hours_given_of_its_body() {
    let mut rows = stored();
    rows.rents = rents([0.0, 7.0, 0.0, 0.0, 0.0, 0.0]);
    rows.given = rents([5.0, 9.0, 0.0, 0.0, 0.0, 0.0]);
    let graph = super::aggregate(wayne(), &rows, &workplaces()).expect("the stored rows are whole");
    assert_eq!(
        graph.classes.map(|node| node.imperial_rent_micros),
        [Some(0), Some(7_000_000), Some(0), Some(0), Some(0), Some(0)]
    );
    assert_eq!(
        graph.classes.map(|node| node.hours_given_micros),
        [
            Some(5_000_000),
            Some(9_000_000),
            Some(0),
            Some(0),
            Some(0),
            Some(0)
        ]
    );
}

/// The county's figures as public statistics show them: no company named, no figure of one
/// company or one household.
fn public() -> PublicClassGraph {
    super::aggregate_public(wayne(), &stored(), &workplaces()).expect("the stored rows are whole")
}

#[test]
fn the_public_reading_keeps_the_class_totals_of_two_households_or_more() {
    let graph = public();
    let full = read();
    assert_eq!(graph.county, wayne());
    assert_eq!(graph.households, 3);
    // The proletariat stands on two households, and its totals are the full reading's, but for
    // where its persons survive, which no public statistic counts.
    assert_eq!(
        graph.classes[0],
        ClassNode {
            orientation: ClassOrientation::default(),
            ..full.classes[0]
        }
    );
    // A class no household stands in is an empty total, as in the full reading.
    let relations: Vec<_> = graph.classes.iter().map(|class| class.relation).collect();
    assert_eq!(
        relations,
        [
            ClassRelation::Proletariat,
            ClassRelation::LabourReserve,
            ClassRelation::PublicRevenue
        ]
    );
    // One household's figures are that household's own: they are withheld, never zero.
    assert_eq!(
        graph.withheld_classes,
        [
            ClassRelation::LabourAristocracy,
            ClassRelation::Lumpen,
            ClassRelation::Ownership
        ]
    );
}

#[test]
fn a_period_before_the_class_bodies_reads_no_rent() {
    assert!(read()
        .classes
        .iter()
        .all(|node| node.imperial_rent_micros.is_none()));
}

#[test]
fn a_missing_or_inexact_body_rent_refuses_the_reading() {
    let mut rows = stored();
    rows.rents = rents([0.0; 6]);
    rows.rents.remove("class-body-26163-lumpen");
    assert_eq!(
        super::aggregate(wayne(), &rows, &workplaces()),
        Err(ObserverEconomyError::InvalidProjection)
    );
    rows.rents = rents([0.5, 0.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(
        super::aggregate(wayne(), &rows, &workplaces()),
        Err(ObserverEconomyError::InvalidProjection)
    );
}

#[test]
fn the_public_reading_shows_a_workforce_group_only_over_two_workplaces_and_two_households() {
    let graph = public();
    let manufacturing = group(
        Some(EconomicFunction::Manufacturing),
        WorkplacePlacement::InCounty,
    );
    let full = read();
    let whole = full
        .workforces
        .iter()
        .find(|group| group.key == manufacturing)
        .expect("the full reading's group");
    assert_eq!(graph.workforces, vec![*whole]);
    // The unknown site and the office each stand for one workplace: one company's figures.
    assert_eq!(graph.withheld_groups, 2);
}

#[test]
fn the_public_reading_shows_every_owner_as_one_node_and_names_none() {
    let graph = public();
    assert_eq!(
        graph.owners,
        Some(OwnersAggregate {
            companies: 10,
            households: 2,
            distributions_micros: 55_000_000,
        })
    );
    assert_eq!(graph.withheld_owners, 0);

    // One company alone is that company's figures, and is withheld.
    let mut rows = stored();
    rows.owners = vec![owners("only", &[("h1", MILLION), ("h3", MILLION)])];
    let alone = super::aggregate_public(wayne(), &rows, &workplaces()).expect("whole rows");
    assert_eq!(alone.owners, None);
    assert_eq!(alone.withheld_owners, 1);
    assert!(alone
        .links
        .iter()
        .all(|link| link.target != PublicLinkTarget::Owners));

    // No company with a claimant here: nothing to withhold.
    rows.owners.clear();
    let none = super::aggregate_public(wayne(), &rows, &workplaces()).expect("whole rows");
    assert_eq!((none.owners, none.withheld_owners), (None, 0));
}

#[test]
fn the_public_reading_links_only_what_it_shows() {
    let graph = public();
    let manufacturing = group(
        Some(EconomicFunction::Manufacturing),
        WorkplacePlacement::InCounty,
    );
    assert_eq!(
        graph.links,
        vec![
            PublicClassLink {
                class: ClassRelation::Proletariat,
                target: PublicLinkTarget::Workforce(manufacturing),
                households: 2,
            },
            PublicClassLink {
                class: ClassRelation::Proletariat,
                target: PublicLinkTarget::Owners,
                households: 1,
            },
        ]
    );
}

#[test]
fn the_public_reading_refuses_what_the_full_reading_refuses() {
    let mut rows = stored();
    rows.workforces[0].members.push(anchor("annex"));
    assert_eq!(
        super::aggregate_public(wayne(), &rows, &workplaces()),
        Err(ObserverEconomyError::InvalidProjection)
    );
}

/// Write how each membership's persons lean, as `[liberal, revolutionary, fascist, stranded]` of its persons.
fn lean(stored: &mut StoredClassGraph, by_household: impl Fn(&str, f64) -> [f64; 4]) {
    for member in stored.classes.iter_mut().flat_map(|edge| &mut edge.members) {
        let persons = f64::from_bits(member.values["class/persons"]);
        for (field, count) in super::LEANINGS
            .into_iter()
            .zip(by_household(&member.name, persons))
        {
            member.values.insert(field.to_owned(), count.to_bits());
        }
    }
}

#[test]
fn the_public_reading_withholds_where_persons_survive() {
    let mut stored = stored();
    lean(&mut stored, |_, persons| [persons, 0.0, 0.0, 0.0]);
    let full =
        super::aggregate(wayne(), &stored, &workplaces()).expect("the stored rows are whole");
    assert!(
        full.classes[0].orientation.liberal > 0,
        "the full reading counts how they lean"
    );
    let public = super::aggregate_public(wayne(), &stored, &workplaces())
        .expect("the stored rows are whole");
    assert!(public
        .classes
        .iter()
        .all(|class| class.orientation == ClassOrientation::default()));
}

#[test]
fn a_class_node_counts_its_persons_by_how_they_survive() {
    let mut stored = stored();
    // One of h1's persons stands with the movement and two are stranded; h2's four all went without.
    lean(&mut stored, |household, persons| match household {
        "h1" if persons >= 3.0 => [persons - 3.0, 1.0, 0.0, 2.0],
        "h1" => [persons, 0.0, 0.0, 0.0],
        "h2" => [0.0, 0.0, 0.0, persons],
        _ => [0.0, 0.0, persons, 0.0],
    });
    let graph =
        super::aggregate(wayne(), &stored, &workplaces()).expect("the stored rows are whole");
    assert_eq!(
        graph.classes[0].orientation,
        ClassOrientation {
            unread: 0,
            liberal: 7,
            revolutionary: 1,
            fascist: 0,
            stranded: 6,
        }
    );
    assert_eq!(graph.classes[0].orientation.order_holds(), 7);
    assert_eq!(graph.classes[1].orientation.fascist, 2);
    assert_eq!(graph.classes[1].orientation.order_holds(), 2);
    // The county's second household has four workers and one person in the lumpen class.
    assert_eq!(
        graph.groups[1].orientation,
        ClassOrientation {
            stranded: 5,
            ..ClassOrientation::default()
        }
    );
    assert_eq!(graph.groups[0].orientation.revolutionary, 1);
    assert_eq!(graph.groups[0].orientation.stranded, 2);
    assert_eq!(graph.groups[0].orientation.liberal, 7);
}

#[test]
fn counts_that_do_not_come_to_the_memberships_persons_refuse_the_reading() {
    for by in [-1.0, 1.0] {
        let mut stored = stored();
        lean(&mut stored, |_, persons| {
            [(persons + by).max(0.0), 0.0, 0.0, 0.0]
        });
        assert!(super::aggregate(wayne(), &stored, &workplaces()).is_err());
    }
}

/// One class body as the orientation stores it: what its households weighed this period, from
/// `base` up, the movement's code and hours, and the period before's figures where `before`.
fn weighed_body(base: i128, movement: f64, before: bool) -> StoredBody {
    let mut money: BTreeMap<String, i128> = [
        ("class-body/rent-share", base),
        ("class-body/social-wage", base + 1),
        ("class-body/won-raise", base + 2),
        ("class-body/won-raise-in-rent", base + 3),
        ("class-body/comforts", base + 4),
        ("class-body/strike-pay", base + 5),
    ]
    .into_iter()
    .map(|(field, amount)| (field.to_owned(), amount))
    .collect();
    let mut values = values(&[
        ("class-body/movement", movement),
        ("class-body/movement-hours", 30.0),
        ("class-body/repression-hours", 40.0),
    ]);
    if before {
        for (field, amount) in [
            ("class-body/rent-share-before", base - 10),
            ("class-body/social-wage-before", base - 9),
            ("class-body/won-raise-before", base - 8),
            ("class-body/comforts-before", base - 6),
            ("class-body/strike-pay-before", base - 5),
        ] {
            money.insert(field.to_owned(), amount);
        }
        values.insert(
            "class-body/movement-hours-before".to_owned(),
            20.0_f64.to_bits(),
        );
        values.insert(
            "class-body/repression-hours-before".to_owned(),
            50.0_f64.to_bits(),
        );
    }
    StoredBody { values, money }
}

/// Every class body of Wayne, the labour aristocracy's with no period before.
fn weighed_bodies() -> BTreeMap<String, StoredBody> {
    ClassRelation::ALL
        .into_iter()
        .map(|relation| {
            let first = relation != ClassRelation::LabourAristocracy;
            (
                format!("class-body-26163-{}", relation.tag()),
                weighed_body(100, 2.0, first),
            )
        })
        .collect()
}

#[test]
fn a_class_node_reads_what_its_households_weighed_from_its_body() {
    let mut rows = stored();
    rows.bodies = weighed_bodies();
    let graph = super::aggregate(wayne(), &rows, &workplaces()).expect("the stored rows are whole");
    let weighing = |base: u64, organization: u64, repression: u64| SurvivalWeighing {
        rent_share_micros: base,
        social_wage_micros: base + 1,
        won_raise_micros: base + 2,
        comforts_micros: base + 4,
        strike_pay_micros: base + 5,
        organization_hours: organization,
        repression_hours: repression,
    };
    assert_eq!(
        graph.classes[0].survival,
        Some(ClassSurvival {
            now: weighing(100, 30, 40),
            won_raise_in_rent_micros: 103,
            breakup: None,
            movement: MovementStanding::Proven,
            before: Some(SurvivalWeighing {
                comforts_micros: 94,
                strike_pay_micros: 95,
                ..weighing(90, 20, 50)
            }),
        })
    );
    assert_eq!(
        graph.classes[1].survival.map(|survival| survival.before),
        Some(None),
        "a body the period before left nothing on has no period before"
    );
}

#[test]
fn a_class_node_reads_what_its_class_lost_from_its_body() {
    let read = |fields: &[(&str, f64)]| {
        let mut rows = stored();
        rows.bodies = weighed_bodies();
        let body = rows
            .bodies
            .get_mut("class-body-26163-proletariat")
            .expect("the fixture holds it");
        for (field, value) in fields {
            body.values.insert((*field).into(), value.to_bits());
        }
        super::aggregate(wayne(), &rows, &workplaces())
            .map(|graph| graph.classes[0].survival.expect("weighed").breakup)
    };
    let both = [
        ("class-body/fell-out", 300.0),
        ("class-body/imperial-rent-lost", 3_500.0),
    ];
    assert_eq!(
        read(&both).expect("the stored rows are whole"),
        Some(super::ClassBreakup {
            fell_out: 300,
            imperial_rent_lost_micros: 3_500,
        })
    );
    assert_eq!(read(&[]).expect("nothing was lost or read"), None);
    assert!(read(&both[..1]).is_err(), "half a reading is no reading");
}

#[test]
fn a_period_before_the_orientation_weighed_reads_no_survival() {
    assert!(read().classes.iter().all(|node| node.survival.is_none()));
}

/// The stored bodies of a county, by node name.
type Bodies = BTreeMap<String, StoredBody>;

#[test]
fn a_missing_negative_or_unknown_weighing_refuses_the_reading() {
    let refused = |change: &dyn Fn(&mut BTreeMap<String, StoredBody>)| {
        let mut rows = stored();
        rows.bodies = weighed_bodies();
        change(&mut rows.bodies);
        super::aggregate(wayne(), &rows, &workplaces())
    };
    let body = |bodies: &mut BTreeMap<String, StoredBody>| -> StoredBody {
        bodies
            .remove("class-body-26163-proletariat")
            .expect("the fixture holds it")
    };
    let cases: [&dyn Fn(&mut Bodies); 4] = [
        &|bodies| {
            body(bodies);
        },
        &|bodies| {
            let mut stored = body(bodies);
            stored.money.remove("class-body/comforts");
            bodies.insert("class-body-26163-proletariat".into(), stored);
        },
        &|bodies| {
            let mut stored = body(bodies);
            stored.money.insert("class-body/strike-pay".into(), -1);
            bodies.insert("class-body-26163-proletariat".into(), stored);
        },
        &|bodies| {
            bodies.insert(
                "class-body-26163-proletariat".into(),
                weighed_body(100, 3.0, true),
            );
        },
    ];
    for case in cases {
        assert_eq!(refused(case), Err(ObserverEconomyError::InvalidProjection));
    }
}

#[test]
fn the_public_reading_withholds_what_the_households_weighed() {
    let mut rows = stored();
    rows.bodies = weighed_bodies();
    let public =
        super::aggregate_public(wayne(), &rows, &workplaces()).expect("the stored rows are whole");
    assert!(public.classes.iter().all(|class| class.survival.is_none()));
}

/// Every membership of `name` takes this rent share, as the orientation writes it.
fn with_rent_shares(mut stored: StoredClassGraph, shares: &[(&str, i128)]) -> StoredClassGraph {
    for edge in &mut stored.classes {
        for member in &mut edge.members {
            if let Some((_, share)) = shares.iter().find(|(name, _)| *name == member.name) {
                member.money.insert("class/rent-share".to_owned(), *share);
            }
        }
    }
    stored
}

#[test]
fn a_household_group_gathers_what_it_shows_in_every_class() {
    let graph = read();
    assert_eq!(
        graph.groups,
        vec![
            HouseholdGroup {
                name: "h1".to_owned(),
                budget: None,
                classes: vec![(ClassRelation::Proletariat, 10)],
                orientation: ClassOrientation {
                    unread: 10,
                    ..ClassOrientation::default()
                },
                hours: 400,
                wages_micros: 5_000_000,
                hours_commanded_micros: 3_000_000,
                rent_share_micros: None,
                transfers_micros: 0,
            },
            HouseholdGroup {
                name: "h2".to_owned(),
                budget: None,
                classes: vec![(ClassRelation::Proletariat, 4), (ClassRelation::Lumpen, 1)],
                orientation: ClassOrientation {
                    unread: 5,
                    ..ClassOrientation::default()
                },
                hours: 100,
                wages_micros: 2_000_000,
                hours_commanded_micros: 0,
                rent_share_micros: None,
                transfers_micros: 0,
            },
            HouseholdGroup {
                name: "h3".to_owned(),
                budget: None,
                classes: vec![(ClassRelation::LabourAristocracy, 2)],
                orientation: ClassOrientation {
                    unread: 2,
                    ..ClassOrientation::default()
                },
                hours: 80,
                wages_micros: 9_000_000,
                hours_commanded_micros: 90_000_000,
                rent_share_micros: None,
                transfers_micros: 0,
            },
        ],
        "in name order; what an owner is paid is no wage"
    );
}

#[test]
fn the_groups_persons_and_hours_add_up_to_the_classes() {
    let graph = read();
    let persons: u64 = graph
        .groups
        .iter()
        .flat_map(|group| group.classes.iter().map(|(_, persons)| persons))
        .sum();
    let hours: u64 = graph.groups.iter().map(|group| group.hours).sum();
    assert_eq!(
        persons,
        graph.classes.iter().map(|class| class.persons).sum::<u64>()
    );
    assert_eq!(
        hours,
        graph.classes.iter().map(|class| class.hours).sum::<u64>()
    );
}

#[test]
fn a_household_group_reads_its_one_rent_share_and_its_public_transfers() {
    let mut stored = with_rent_shares(stored(), &[("h1", 7), ("h2", 8), ("h3", 9)]);
    let revenue = stored
        .classes
        .iter_mut()
        .find(|edge| edge.local_name.ends_with("public-revenue"))
        .expect("six classes");
    revenue.members[1]
        .money
        .insert("class/income".to_owned(), 11);
    let graph =
        super::aggregate(wayne(), &stored, &workplaces()).expect("the stored rows are whole");
    let shares: Vec<_> = graph
        .groups
        .iter()
        .map(|group| (group.rent_share_micros, group.transfers_micros))
        .collect();
    assert_eq!(shares, [(Some(7), 0), (Some(8), 11), (Some(9), 0)]);
}

#[test]
fn a_household_group_with_two_rent_shares_refuses_the_reading() {
    let mut stored = with_rent_shares(stored(), &[("h1", 7), ("h2", 8), ("h3", 9)]);
    stored.classes[2].members[0]
        .money
        .insert("class/rent-share".to_owned(), 6);
    assert!(super::aggregate(wayne(), &stored, &workplaces()).is_err());
}

#[test]
fn two_groups_are_tied_by_the_workplaces_where_both_work() {
    assert_eq!(
        read().ties,
        vec![HouseholdTie {
            first: "h1".to_owned(),
            second: "h2".to_owned(),
            workplaces: 1,
            workers: (8, 2),
        }],
        "h2 alone is at the ghost, and nobody at the idle place works"
    );
}
