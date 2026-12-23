//! The capital reading on the national class declarations: two workplaces of the home county, one of another
//! county and one abroad, summed into the four capital bodies.
#![allow(
    clippy::float_cmp,
    reason = "these comparisons pin exact integer amounts carried in f64 slots"
)]

use super::{
    CapitalReadingEffects, CapitalReadingError, CapitalReceipts, SiteCapital, CAPITAL_READING_ID,
};
use crate::material_staffing::{
    StaffingComposition, StaffingEffectContext, StaffingMemberNodeBinding, StaffingNodeBinding,
};
use babylon_bsl::scenario;
use babylon_bsl::typecheck::TypeEnv;
use babylon_bsl::types::EnumRegistry;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    FinalDemandPrincipalId, ProcessId, SiteId, StaffingMemberBinding, StaffingMemberId,
    StaffingMemberReceipt, StaffingPolicy, StaffingPoolBinding, StaffingPoolId, StaffingWorkSource,
    UnitId,
};
use babylon_recorded_labor::MICROS_PER_HOUR;
use std::collections::BTreeMap;
use std::fmt::Write as _;

const SCOPE: &str = "economy/national-world";
const DECLARATIONS: &str =
    include_str!("../../../../content/scenarios/national/structure-companies-class.bscn");
/// Each workplace and the county it stands in, 0 for none.
const WORKPLACES: [(&str, u64); 4] = [
    ("plant", 26163),
    ("mill", 26163),
    ("farm", 6019),
    ("factory-abroad", 0),
];
const BODIES: [(&str, &str, u64); 4] = [
    ("world", "WORLD", 0),
    ("country", "COUNTRY", 0),
    ("abroad", "ABROAD", 0),
    ("county-26163", "COUNTY", 26163),
];

fn site(index: usize) -> SiteId {
    SiteId::from_bytes([u8::try_from(index).expect("four workplaces") + 1; 32])
}

fn node_key(name: &str) -> StableElementKey {
    StableElementKey::Node {
        scenario: SCOPE.to_owned(),
        local_name: name.to_owned(),
    }
}

fn member(index: usize) -> StaffingMemberBinding {
    let byte = u8::try_from(index).expect("four workplaces") + 1;
    StaffingMemberBinding::try_new(
        StaffingMemberId::from_bytes([byte; 32]),
        FinalDemandPrincipalId::from_bytes([byte; 32]),
        "county:26163"
            .parse::<EconomicLocation>()
            .expect("the fixture county parses"),
        10,
    )
    .expect("the fixture member is admitted")
}

fn composition() -> StaffingComposition {
    let bindings = WORKPLACES
        .iter()
        .enumerate()
        .map(|(index, (name, _))| {
            let byte = u8::try_from(index).expect("four workplaces") + 1;
            let pool = StaffingPoolBinding::try_new(
                StaffingPoolId::from_bytes([byte; 32]),
                site(index),
                UnitId::from_bytes([9; 32]),
                10,
                StaffingPolicy::one_period(160).expect("the fixture policy is admitted"),
                vec![StaffingWorkSource::Production(ProcessId::from_bytes(
                    [byte; 32],
                ))],
            )
            .expect("the fixture pool is admitted");
            let cell = StaffingMemberNodeBinding::try_new(
                node_key(&format!("{name}-cell")),
                member(index),
            )
            .expect("the fixture cell is admitted");
            StaffingNodeBinding::try_new(node_key(name), pool, vec![cell])
                .expect("the fixture workplace is admitted")
        })
        .collect();
    StaffingComposition::try_new(bindings).expect("the fixture composition is admitted")
}

struct Fixture {
    graph: HypergraphStore,
    types: TypeEnv,
    enums: EnumRegistry,
    resolver: StableElementResolver,
}

impl Fixture {
    fn new(bodies: &[(&str, &str, u64)]) -> Self {
        let mut source = DECLARATIONS
            .strip_suffix(")\n")
            .expect("the declarations are one form")
            .to_owned();
        for (name, county) in WORKPLACES {
            write!(
                source,
                "\n(node {name} NodeType/BUSINESS (business/county-fips {county}))"
            )
            .expect("writing to a string cannot fail");
        }
        for (tag, scope, county) in bodies {
            write!(
                source,
                "\n(node capital-body-{tag} NodeType/CAPITAL_BODY \
                 (capital-body/scope CapitalScope/{scope}) (capital-body/county-fips {county})"
            )
            .expect("writing to a string cannot fail");
            for (field, _) in super::SUMS {
                write!(source, " ({field} 0)").expect("writing to a string cannot fail");
            }
            source.push(')');
        }
        source.push(')');
        let mut graph = HypergraphStore::new();
        let loaded =
            scenario::load_scenario(&source, &mut graph).expect("the authored scenario compiles");
        let resolver = StableElementResolver::seal(
            &graph,
            &loaded.id,
            &loaded.node_content_ids,
            &loaded.hyperedge_content_ids,
        )
        .expect("the fixture seals");
        Self {
            graph,
            types: TypeEnv {
                membership_fields: loaded.membership_fields,
                fields: loaded.fields,
                exemptions: &[],
            },
            enums: loaded.enums,
            resolver,
        }
    }

    fn read(
        &mut self,
        sites: &BTreeMap<SiteId, SiteCapital>,
        members: &[StaffingMemberReceipt],
    ) -> Result<CapitalReadingEffects, CapitalReadingError> {
        super::apply_capital_reading(
            &mut self.graph,
            StaffingEffectContext {
                types: &self.types,
                enums: &self.enums,
                resolver: &self.resolver,
            },
            &composition(),
            CapitalReceipts {
                sites,
                staffing_members: members,
                adjustments: &[],
            },
        )
    }

    fn body(&self, tag: &str) -> [f64; 9] {
        let node = self
            .resolver
            .node_handle_by_local_name(&format!("capital-body-{tag}"))
            .expect("the fixture names its bodies");
        super::SUMS.map(|(field, _)| {
            self.graph
                .node_attribute(node, field)
                .expect("a capital body carries its sums")
        })
    }
}

/// One workplace's hours, each a multiple of `scale` with the part of an hour that the body drops.
fn hours(scale: u128) -> SiteCapital {
    let micros = |hours: u128| hours * scale * MICROS_PER_HOUR + MICROS_PER_HOUR / 10;
    SiteCapital {
        worked: micros(10),
        used: micros(5),
        paid: micros(8),
        advanced: micros(40),
        attended: micros(12),
        replaced: micros(2),
        workplaces: 1,
        mechanized: 1,
    }
}

fn receipts() -> Vec<StaffingMemberReceipt> {
    (0..WORKPLACES.len())
        .map(|index| {
            let member = member(index);
            let people = u64::try_from(index).expect("four workplaces") + 1;
            StaffingMemberReceipt {
                pool_id: StaffingPoolId::from_bytes(member.member_id().as_bytes()),
                site_id: site(index),
                period: 1,
                opening_employed: people,
                opening_reserve: 10 - people,
                hires: 0,
                separations: 0,
                unit_id: UnitId::from_bytes([9; 32]),
                hours_per_person: 160,
                next_opening_hours: people * 160,
                closing_employed: people,
                closing_reserve: 10 - people,
                member,
            }
        })
        .collect()
}

#[test]
fn each_body_sums_the_workplaces_of_its_scope() {
    let mut fixture = Fixture::new(&BODIES);
    let sites = [(0, 1), (1, 2), (2, 3), (3, 4)]
        .map(|(index, scale)| (site(index), hours(scale)))
        .into();
    let effects = fixture
        .read(&sites, &receipts())
        .expect("the period reads into the bodies");
    // The people of each scope are 1, 2, 3 and 4 at the four workplaces.
    let expected = |scale: f64, people: f64, workplaces: f64| {
        [
            10.0 * scale,
            5.0 * scale,
            8.0 * scale,
            40.0 * scale,
            12.0 * scale,
            2.0 * scale,
            people,
            workplaces,
            workplaces,
        ]
    };
    assert_eq!(fixture.body("world"), expected(10.0, 10.0, 4.0));
    assert_eq!(fixture.body("country"), expected(6.0, 6.0, 3.0));
    assert_eq!(fixture.body("abroad"), expected(4.0, 4.0, 1.0));
    assert_eq!(fixture.body("county-26163"), expected(3.0, 3.0, 2.0));
    assert_eq!(effects.writes().len(), 4 * super::SUMS.len());
    assert!(effects
        .into_audit_receipts()
        .iter()
        .all(|receipt| receipt.rule_id == CAPITAL_READING_ID));
}

#[test]
fn a_graph_without_capital_bodies_is_left_alone() {
    let mut fixture = Fixture::new(&[]);
    let sites = BTreeMap::from([(site(0), hours(1))]);
    let effects = fixture
        .read(&sites, &receipts())
        .expect("a graph without the bodies reads nothing");
    assert!(effects.writes().is_empty());
    assert!(effects.into_audit_receipts().is_empty());
}

#[test]
fn a_period_with_no_work_reads_zero_over_the_last_one() {
    let mut fixture = Fixture::new(&BODIES);
    let sites = BTreeMap::from([(site(3), hours(1))]);
    fixture
        .read(&sites, &receipts())
        .expect("the first period reads");
    fixture
        .read(&BTreeMap::new(), &[])
        .expect("an idle period reads");
    assert_eq!(fixture.body("world"), [0.0; 9]);
}

#[test]
fn hours_of_a_workplace_no_binding_owns_refuse_the_period() {
    let mut fixture = Fixture::new(&BODIES);
    let stranger = SiteId::from_bytes([77; 32]);
    let sites = BTreeMap::from([(stranger, hours(1))]);
    assert_eq!(
        fixture.read(&sites, &[]).expect_err("nobody owns the site"),
        CapitalReadingError::UnknownWorkplace(stranger)
    );
}

#[test]
fn a_county_body_that_names_no_county_refuses() {
    let mut fixture = Fixture::new(&[("county", "COUNTY", 0)]);
    assert!(matches!(
        fixture.read(&BTreeMap::new(), &[]),
        Err(CapitalReadingError::Scope(_))
    ));
}
