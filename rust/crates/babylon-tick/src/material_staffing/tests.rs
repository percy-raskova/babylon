#![allow(
    clippy::float_cmp,
    reason = "these comparisons pin exact authored f64 values"
)]

use super::read_stock;
use super::MaterialStaffingError;
use super::StaffingComposition;
use super::StaffingEffectContext;
use super::StaffingEffects;
use super::StaffingMemberNodeBinding;
use super::StaffingNodeBinding;
use super::EMPLOYED_POPULATION;
use super::MAX_EXACT_STAFFING_INTEGER;
use super::PREVIOUS_UNRETAINED_HOURS;
use super::RESERVE_POPULATION;
use super::STAFFING_COMPOSITION_ID;
use super::STAFFING_FIELDS;
use crate::company_graph;
use babylon_bsl::causal_contract::{EvidenceClass, RuleRole};
use babylon_bsl::identity_codec;
use babylon_bsl::identity_codec::StableBslValue;
use babylon_bsl::scenario;
use babylon_bsl::typecheck::TypeEnv;
use babylon_bsl::types::{BslType, EnumRegistry, FieldKind};
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::state_hash::CanonicalState;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_graph::working_copy::DetachedCopy;
use babylon_material_circuit::{
    CompanyId, CompanyPayoutPolicy, FinalDemandPrincipalId, HouseholdLifecycleReceipt, ProcessId,
    ResidentAges, RestartAsk, SiteId, StaffingError, StaffingMemberBinding, StaffingMemberId,
    StaffingPlace, StaffingPolicy, StaffingPoolBinding, StaffingPoolId, StaffingWorkRequest,
    StaffingWorkSource, StopHold, UnitId,
};
use std::collections::BTreeMap;

struct Fixture {
    graph: HypergraphStore,
    types: TypeEnv,
    enums: EnumRegistry,
    resolver: StableElementResolver,
}

impl Fixture {
    fn new(reverse: bool) -> Self {
        let workers = [
            "(node a NodeType/SOCIAL_CLASS (social-class/employed-population 3) (social-class/reserve-population 1)) (node a-workplace NodeType/BUSINESS (business/previous-unretained-labor-hours 480))",
            "(node b NodeType/SOCIAL_CLASS (social-class/employed-population 1) (social-class/reserve-population 1)) (node b-workplace NodeType/BUSINESS (business/previous-unretained-labor-hours 160))",
        ];
        let nodes = if reverse {
            [workers[1], workers[0]]
        } else {
            workers
        };
        let source = format!(
            "(scenario staffing/fixture
              (deffield social-class/employed-population int extensive)
              (deffield social-class/reserve-population int extensive)
              (deffield business/previous-unretained-labor-hours int extensive)
              {} {} (node land NodeType/TERRITORY))",
            nodes[0], nodes[1]
        );
        let mut graph = HypergraphStore::new();
        let scenario =
            scenario::load_scenario(&source, &mut graph).expect("the authored scenario compiles");
        let resolver = StableElementResolver::seal(
            &graph,
            &scenario.id,
            &scenario.node_content_ids,
            &scenario.hyperedge_content_ids,
        )
        .expect("the fixture seals the prepared period");
        Self {
            graph,
            types: TypeEnv {
                membership_fields: BTreeMap::new(),
                fields: scenario.fields,
                exemptions: &[],
            },
            enums: scenario.enums,
            resolver,
        }
    }

    fn node(&self, name: &str) -> NodeId {
        self.resolver
            .node_handle_by_local_name(name)
            .expect("the fixture call `node_handle_by_local_name` succeeds for the authored inputs")
    }

    fn apply(
        &mut self,
        composition: &StaffingComposition,
        period: u64,
        requests: &[StaffingWorkRequest],
    ) -> Result<StaffingEffects, MaterialStaffingError> {
        super::apply_material_staffing(
            &mut self.graph,
            StaffingEffectContext {
                types: &self.types,
                enums: &self.enums,
                resolver: &self.resolver,
            },
            composition,
            period,
            requests,
            &[],
        )
    }
}

fn pool(key: u8, force: u64, schedule: u64, processes: &[u8]) -> StaffingPoolBinding {
    StaffingPoolBinding::try_new(
        StaffingPoolId::from_bytes([key; 32]),
        SiteId::from_bytes([key; 32]),
        UnitId::from_bytes([9; 32]),
        force,
        StaffingPolicy::one_period(schedule).expect("the one-period fixture advances"),
        processes
            .iter()
            .map(|key| StaffingWorkSource::Production(ProcessId::from_bytes([*key; 32])))
            .collect(),
    )
    .expect("the authored fixture satisfies the constructor invariants")
}

fn subject(name: &str) -> StableElementKey {
    StableElementKey::Node {
        scenario: "staffing/fixture".to_owned(),
        local_name: name.to_owned(),
    }
}

fn binding(name: &str, pool: StaffingPoolBinding) -> StaffingNodeBinding {
    let member = member_binding(name, &pool);
    let workplace = if name == "land" {
        name.to_owned()
    } else {
        format!("{name}-workplace")
    };
    StaffingNodeBinding::try_new(subject(&workplace), pool, vec![member])
        .expect("the authored fixture satisfies the constructor invariants")
}

fn member_binding(name: &str, pool: &StaffingPoolBinding) -> StaffingMemberNodeBinding {
    StaffingMemberNodeBinding::try_new(
        subject(name),
        StaffingMemberBinding::try_new(
            StaffingMemberId::from_bytes(pool.pool_id().as_bytes()),
            FinalDemandPrincipalId::from_bytes(pool.pool_id().as_bytes()),
            "county:26163"
                .parse()
                .expect("the authored literal parses as the declared type"),
            pool.labor_force(),
        )
        .expect("the authored fixture satisfies the constructor invariants"),
    )
    .expect("the authored fixture satisfies the constructor invariants")
}

fn composition() -> StaffingComposition {
    StaffingComposition::try_new(vec![binding("a", pool(1, 4, 160, &[1, 2]))])
        .expect("the authored fixture satisfies the constructor invariants")
}

fn request(
    binding: &StaffingNodeBinding,
    period: u64,
    process: u8,
    hours: u64,
) -> StaffingWorkRequest {
    let pool = binding.pool();
    StaffingWorkRequest::new(
        period,
        pool.pool_id(),
        StaffingWorkSource::Production(ProcessId::from_bytes([process; 32])),
        pool.site_id(),
        pool.unit_id(),
        hours,
    )
}

fn requests(
    composition: &StaffingComposition,
    period: u64,
    hours: [u64; 2],
) -> Vec<StaffingWorkRequest> {
    vec![
        request(&composition.bindings()[0], period, 1, hours[0]),
        request(&composition.bindings()[0], period, 2, hours[1]),
    ]
}

#[test]
fn shared_process_work_retains_only_one_period_then_recovers_with_exact_evidence() {
    let mut fixture = Fixture::new(false);
    let composition = composition();
    let a = fixture.node("a");
    let first = fixture
        .apply(&composition, 1, &requests(&composition, 1, [80, 80]))
        .expect("the fixture applies the authored transition");
    assert_eq!(first.staffing_receipts()[0].retained_hours(), 480);
    assert_eq!(first.staffing_receipts()[0].current_unretained_hours(), 160);
    assert_eq!(
        fixture
            .graph
            .node_attribute(fixture.node("a-workplace"), PREVIOUS_UNRETAINED_HOURS)
            .expect("the fixture node carries the authored attribute")
            .to_bits(),
        160.0_f64.to_bits()
    );
    let second = fixture
        .apply(&composition, 2, &requests(&composition, 2, [80, 80]))
        .expect("the fixture applies the authored transition");
    assert_eq!(second.staffing_receipts()[0].closing_employed(), 1);
    assert_eq!(second.staffing_receipts()[0].closing_reserve(), 3);
    assert_eq!(second.staffing_receipts()[0].separations(), 2);
    assert_eq!(second.next_labor()[0].available, 160);
    let third = fixture
        .apply(&composition, 3, &requests(&composition, 3, [80, 81]))
        .expect("the fixture applies the authored transition");
    assert_eq!(third.staffing_receipts()[0].hires(), 1);
    assert_eq!(third.next_labor()[0].available, 320);
    assert_eq!(third.next_labor()[0].period, 4);
    assert_eq!(third.writes().len(), 3);
    assert_eq!(third.audit_receipts().len(), 4);
    for (index, receipt) in third.audit_receipts().iter().enumerate() {
        assert_eq!(
            receipt.ordinal,
            u32::try_from(index).expect("the fixture value fits the target range")
        );
        assert_eq!(receipt.rule_id, STAFFING_COMPOSITION_ID);
        assert_eq!(receipt.role, RuleRole::Mechanic);
        assert_eq!(receipt.evidence, EvidenceClass::Designed);
    }
    assert_eq!(
        fixture
            .graph
            .node_attribute(a, EMPLOYED_POPULATION)
            .expect("the fixture node carries the authored attribute")
            .to_bits(),
        2.0_f64.to_bits()
    );
    assert!(fixture
        .graph
        .node_attribute(a, "social-class/population")
        .is_err());
    assert!(fixture
        .graph
        .node_attribute(a, "social-class/revolutionary")
        .is_err());
}

#[test]
fn residents_lost_at_close_leave_membership_and_next_opening_without_staffing_separations() {
    let mut fixture = Fixture::new(false);
    let composition = composition();
    let node = fixture.node("a");
    let adults = ResidentAges {
        age_18_64: 4,
        ..ResidentAges::default()
    };
    let mut row = HouseholdLifecycleReceipt {
        principal_id: FinalDemandPrincipalId::from_bytes([1; 32]),
        period: 1,
        opening: adults,
        closing: ResidentAges::default(),
        births: 0,
        deaths: adults,
        reached_16: 0,
        reached_18: 0,
        reached_65: 0,
        opening_households: 1,
        closing_households: 0,
    };
    for p in 1..=2 {
        let context = StaffingEffectContext {
            types: &fixture.types,
            enums: &fixture.enums,
            resolver: &fixture.resolver,
        };
        let effects = super::apply_material_staffing(
            &mut fixture.graph,
            context,
            &composition,
            p,
            &requests(&composition, p, [480, 320]),
            std::slice::from_ref(&row),
        )
        .expect("employment and reserve follow living membership");
        if p == 1 {
            assert_eq!(effects.attrition.len(), 1);
            assert_eq!(
                (
                    effects.attrition[0].employed_removed,
                    effects.attrition[0].reserve_removed
                ),
                (3, 1)
            );
        } else {
            assert_eq!(effects.attrition.as_slice(), &[]);
        }
        let staffing = &effects.member_receipts()[0];
        assert_eq!(staffing.member.household_id(), row.principal_id);
        assert_eq!(
            (
                staffing.hires,
                staffing.separations,
                staffing.closing_employed,
                staffing.closing_reserve
            ),
            (0, 0, 0, 0)
        );
        assert_eq!(effects.next_member_labor()[0].available_hours, 0);
        assert_eq!(effects.next_labor()[0].available, 0);
        for field in [EMPLOYED_POPULATION, RESERVE_POPULATION] {
            assert_eq!(
                read_stock(&fixture.graph, node, field, &context).expect("exact next opening"),
                0
            );
        }
        row.period = 2;
        row.opening = ResidentAges::default();
        row.deaths = ResidentAges::default();
        row.opening_households = 0;
    }
}

#[test]
fn supplied_schedule_controls_employment_and_next_period_hours() {
    for (hours_per_person, expected_employed, expected_hours) in [(120, 3, 360), (160, 2, 320)] {
        let mut fixture = Fixture::new(false);
        let a = fixture.node("a");
        fixture
            .graph
            .update_node(fixture.node("a-workplace"), PREVIOUS_UNRETAINED_HOURS, 0.0)
            .expect("the fixture node carries the authored attribute");
        let composition =
            StaffingComposition::try_new(vec![binding("a", pool(1, 4, hours_per_person, &[1, 2]))])
                .expect("the authored fixture satisfies the constructor invariants");
        // The same 241-hour work request needs three people at 120 hours each,
        // and two at 160; both policies apply once over the same period.
        let effects = fixture
            .apply(&composition, 1, &requests(&composition, 1, [120, 121]))
            .expect("the fixture applies the authored transition");
        let receipt = &effects.staffing_receipts()[0];
        assert_eq!(receipt.target_employed(), expected_employed);
        assert_eq!(receipt.closing_employed(), expected_employed);
        assert_eq!(receipt.closing_reserve(), 4 - expected_employed);
        assert_eq!(receipt.current_unretained_hours(), 241);
        assert_eq!(effects.next_labor()[0].available, expected_hours);
        assert_eq!(effects.next_labor()[0].period, 2);
        assert_eq!(
            fixture
                .graph
                .node_attribute(a, EMPLOYED_POPULATION)
                .expect("the fixture node carries the authored attribute")
                .to_bits(),
            super::exact_real(expected_employed)
                .expect("the fixture call `exact_real` succeeds for the authored inputs")
                .to_bits()
        );
        assert_eq!(
            fixture
                .graph
                .node_attribute(fixture.node("a-workplace"), PREVIOUS_UNRETAINED_HOURS)
                .expect("the fixture node carries the authored attribute")
                .to_bits(),
            241.0_f64.to_bits()
        );
    }
}

#[test]
fn evidence_subject_is_stable_across_different_node_allocation_order() {
    let composition = composition();
    let mut first = Fixture::new(false);
    let mut second = Fixture::new(true);
    assert_ne!(first.node("a"), second.node("a"));
    let left = first
        .apply(&composition, 1, &requests(&composition, 1, [0, 0]))
        .expect("the fixture applies the authored transition");
    let right = second
        .apply(&composition, 1, &requests(&composition, 1, [0, 0]))
        .expect("the fixture applies the authored transition");
    let stable_payload = |effects: &StaffingEffects, resolver: &StableElementResolver| {
        effects.committed_events()[0]
            .payload()
            .iter()
            .map(|(name, value)| {
                (
                    name.clone(),
                    identity_codec::project_stable_value(value, resolver)
                        .expect("the fixture projection accepts the authored input"),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        stable_payload(&left, &first.resolver),
        stable_payload(&right, &second.resolver)
    );
    assert_eq!(left.audit_receipts(), right.audit_receipts());
    assert_eq!(left.staffing_receipts(), right.staffing_receipts());
    assert!(stable_payload(&left, &first.resolver)
        .iter()
        .any(|(name, value)| name == "subject"
            && *value == StableBslValue::Node(subject("a-workplace"))));
    assert_eq!(
        left.committed_events()[0].emitting_rule(),
        STAFFING_COMPOSITION_ID
    );
    assert!(left.committed_events()[0].choice_receipt().is_none());
}

#[test]
fn complete_request_roster_and_exact_bindings_are_required_before_writes() {
    let composition = composition();
    let mut fixture = Fixture::new(false);
    let before = fixture
        .graph
        .state_hash()
        .expect("the fixture graph hashes its state");
    let missing = requests(&composition, 1, [0, 0]);
    assert!(matches!(
        fixture.apply(&composition, 1, &missing[..1]),
        Err(MaterialStaffingError::Core(StaffingError::MissingRequest))
    ));
    let wrong = StaffingWorkRequest::new(
        1,
        StaffingPoolId::from_bytes([7; 32]),
        StaffingWorkSource::Production(ProcessId::from_bytes([1; 32])),
        SiteId::from_bytes([1; 32]),
        UnitId::from_bytes([9; 32]),
        0,
    );
    assert!(matches!(
        fixture.apply(&composition, 1, &[wrong, missing[1]]),
        Err(MaterialStaffingError::Core(StaffingError::RequestBinding))
    ));
    assert_eq!(
        fixture
            .graph
            .state_hash()
            .expect("the fixture graph hashes its state"),
        before
    );
}

#[test]
fn malformed_numeric_readings_never_become_workforce_defaults() {
    for invalid in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -1.0,
        0.5,
        9_007_199_254_740_994.0,
    ] {
        let mut fixture = Fixture::new(false);
        let a = fixture.node("a");
        fixture
            .graph
            .update_node(
                fixture.node("a-workplace"),
                PREVIOUS_UNRETAINED_HOURS,
                invalid,
            )
            .expect("the fixture node carries the authored attribute");
        let composition = composition();
        assert!(fixture
            .apply(&composition, 1, &requests(&composition, 1, [0, 0]))
            .is_err());
        assert_eq!(
            fixture
                .graph
                .node_attribute(fixture.node("a-workplace"), PREVIOUS_UNRETAINED_HOURS)
                .expect("the fixture node carries the authored attribute")
                .to_bits(),
            invalid.to_bits()
        );
        assert_eq!(
            fixture
                .graph
                .node_attribute(a, EMPLOYED_POPULATION)
                .expect("the fixture node carries the authored attribute")
                .to_bits(),
            3.0_f64.to_bits()
        );
    }
}

#[test]
fn exact_boundary_and_negative_zero_are_canonical() {
    assert_eq!(
        super::exact_real(MAX_EXACT_STAFFING_INTEGER)
            .expect("the fixture call `exact_real` succeeds for the authored inputs")
            .to_bits(),
        9_007_199_254_740_992.0_f64.to_bits()
    );
    assert!(super::exact_real(MAX_EXACT_STAFFING_INTEGER + 1).is_err());
    let mut fixture = Fixture::new(false);
    let a = fixture.node("a");
    fixture
        .graph
        .update_node(
            fixture.node("a-workplace"),
            PREVIOUS_UNRETAINED_HOURS,
            super::exact_real(MAX_EXACT_STAFFING_INTEGER)
                .expect("the fixture call `exact_real` succeeds for the authored inputs"),
        )
        .expect("the fixture node carries the authored attribute");
    let composition = composition();
    let boundary = fixture
        .apply(&composition, 1, &requests(&composition, 1, [0, 0]))
        .expect("the fixture applies the authored transition");
    assert_eq!(
        boundary.staffing_receipts()[0].previous_unretained_hours(),
        MAX_EXACT_STAFFING_INTEGER
    );
    assert_eq!(boundary.staffing_receipts()[0].closing_employed(), 4);
    fixture
        .graph
        .update_node(fixture.node("a-workplace"), PREVIOUS_UNRETAINED_HOURS, -0.0)
        .expect("the fixture node carries the authored attribute");
    fixture
        .apply(&composition, 1, &requests(&composition, 1, [0, 0]))
        .expect("the fixture applies the authored transition");
    for field in [EMPLOYED_POPULATION, PREVIOUS_UNRETAINED_HOURS] {
        assert_eq!(
            fixture
                .graph
                .node_attribute(
                    if field == PREVIOUS_UNRETAINED_HOURS {
                        fixture.node("a-workplace")
                    } else {
                        a
                    },
                    field
                )
                .expect("the fixture node carries the authored attribute")
                .to_bits(),
            0.0_f64.to_bits()
        );
    }
}

#[test]
fn every_output_conversion_finishes_before_the_first_effect() {
    let mut fixture = Fixture::new(false);
    let composition = StaffingComposition::try_new(vec![
        binding("a", pool(1, 4, 160, &[1])),
        binding("b", pool(2, 2, 160, &[2])),
    ])
    .expect("the authored fixture satisfies the constructor invariants");
    let before = fixture
        .graph
        .state_hash()
        .expect("the fixture graph hashes its state");
    let inputs = [
        request(&composition.bindings()[0], 1, 1, 0),
        request(
            &composition.bindings()[1],
            1,
            2,
            MAX_EXACT_STAFFING_INTEGER + 1,
        ),
    ];
    assert!(matches!(
        fixture.apply(&composition, 1, &inputs),
        Err(MaterialStaffingError::ExactInteger)
    ));
    assert_eq!(
        fixture
            .graph
            .state_hash()
            .expect("the fixture graph hashes its state"),
        before
    );
}

#[test]
fn field_declarations_require_all_three_int_extensive_fields() {
    for field in STAFFING_FIELDS {
        for mutation in 0..3 {
            let mut fixture = Fixture::new(false);
            if mutation == 0 {
                fixture.types.fields.remove(field);
            } else {
                let declaration = fixture
                    .types
                    .fields
                    .get_mut(field)
                    .expect("the fixture holds the addressed entry");
                if mutation == 1 {
                    declaration.ty = BslType::Real;
                } else {
                    declaration.kind = FieldKind::Intensive;
                }
            }
            let composition = composition();
            let before = fixture
                .graph
                .state_hash()
                .expect("the fixture graph hashes its state");
            assert!(matches!(
                fixture.apply(&composition, 1, &requests(&composition, 1, [0, 0])),
                Err(MaterialStaffingError::FieldDeclaration(_))
            ));
            assert_eq!(
                fixture
                    .graph
                    .state_hash()
                    .expect("the fixture graph hashes its state"),
                before
            );
        }
    }
}

#[test]
fn missing_node_fields_wrong_owners_and_foreign_scopes_refuse() {
    let mut fixture = Fixture::new(false);
    let bound = pool(1, 4, 160, &[1]);
    let member = member_binding("a", &bound);
    let land = StaffingComposition::try_new(vec![StaffingNodeBinding::try_new(
        subject("land"),
        bound,
        vec![member],
    )
    .expect("the authored fixture satisfies the constructor invariants")])
    .expect("the authored fixture satisfies the constructor invariants");
    assert!(matches!(
        fixture.apply(&land, 1, &[request(&land.bindings()[0], 1, 1, 0)]),
        Err(MaterialStaffingError::NodeOwner)
    ));
    let mut foreign = subject("a");
    if let StableElementKey::Node { scenario, .. } = &mut foreign {
        *scenario = "other/fixture".to_owned();
    }
    let foreign = StaffingComposition::try_new(vec![StaffingNodeBinding::try_new(
        foreign,
        pool(1, 4, 160, &[1]),
        vec![member_binding("a", &pool(1, 4, 160, &[1]))],
    )
    .expect("the authored fixture satisfies the constructor invariants")])
    .expect("the authored fixture satisfies the constructor invariants");
    assert!(fixture
        .apply(&foreign, 1, &[request(&foreign.bindings()[0], 1, 1, 0)])
        .is_err());
    let empty = fixture
        .graph
        .add_node("SOCIAL_CLASS")
        .expect("the fixture adds a node with a registered kind");
    assert!(read_stock(
        &fixture.graph,
        empty,
        EMPLOYED_POPULATION,
        &StaffingEffectContext {
            types: &fixture.types,
            enums: &fixture.enums,
            resolver: &fixture.resolver
        }
    )
    .is_err());
}

#[test]
fn admitted_composition_refuses_duplicate_principals() {
    let a = binding("a", pool(1, 4, 160, &[1]));
    let same_node = binding("a", pool(2, 2, 160, &[2]));
    assert!(matches!(
        StaffingComposition::try_new(vec![a.clone(), same_node]),
        Err(MaterialStaffingError::DuplicateNode)
    ));
    let same_pool = binding("b", pool(1, 2, 160, &[2]));
    assert!(matches!(
        StaffingComposition::try_new(vec![a.clone(), same_pool]),
        Err(MaterialStaffingError::Core(StaffingError::DuplicatePool))
    ));
    let same_process = binding("b", pool(2, 2, 160, &[1]));
    assert!(matches!(
        StaffingComposition::try_new(vec![a, same_process]),
        Err(MaterialStaffingError::Core(
            StaffingError::DuplicateWorkSource
        ))
    ));
    assert!(StaffingComposition::try_new(vec![]).is_err());
}

#[test]
fn different_pool_ids_cannot_double_count_one_site_unit() {
    let a = binding("a", pool(1, 4, 160, &[1]));
    let b = binding(
        "b",
        StaffingPoolBinding::try_new(
            StaffingPoolId::from_bytes([2; 32]),
            a.pool().site_id(),
            a.pool().unit_id(),
            2,
            StaffingPolicy::one_period(160).expect("the one-period fixture advances"),
            vec![StaffingWorkSource::Production(ProcessId::from_bytes(
                [2; 32],
            ))],
        )
        .expect("the authored fixture satisfies the constructor invariants"),
    );
    assert!(matches!(
        StaffingComposition::try_new(vec![a, b]),
        Err(MaterialStaffingError::Core(
            StaffingError::DuplicateSiteUnit
        ))
    ));
}

#[test]
fn every_node_read_finishes_before_the_first_effect() {
    let mut fixture = Fixture::new(false);
    fixture
        .graph
        .update_node(fixture.node("b-workplace"), PREVIOUS_UNRETAINED_HOURS, 0.5)
        .expect("the fixture node carries the authored attribute");
    let composition = StaffingComposition::try_new(vec![
        binding("a", pool(1, 4, 160, &[1])),
        binding("b", pool(2, 2, 160, &[2])),
    ])
    .expect("the authored fixture satisfies the constructor invariants");
    let inputs = [
        request(&composition.bindings()[0], 1, 1, 0),
        request(&composition.bindings()[1], 1, 2, 0),
    ];
    assert!(fixture.apply(&composition, 1, &inputs).is_err());
    assert_eq!(
        fixture
            .graph
            .node_attribute(fixture.node("a-workplace"), PREVIOUS_UNRETAINED_HOURS)
            .expect("the fixture node carries the authored attribute")
            .to_bits(),
        480.0_f64.to_bits()
    );
}

#[test]
fn binding_and_request_permutations_preserve_effect_and_evidence_order() {
    let a = binding("a", pool(1, 4, 160, &[1]));
    let b = binding("b", pool(2, 2, 160, &[2]));
    let left = StaffingComposition::try_new(vec![a.clone(), b.clone()])
        .expect("the authored fixture satisfies the constructor invariants");
    let right = StaffingComposition::try_new(vec![b.clone(), a.clone()])
        .expect("the authored fixture satisfies the constructor invariants");
    let inputs = [request(&b, 1, 2, 321), request(&a, 1, 1, 0)];
    let mut first = Fixture::new(false);
    let mut second = Fixture::new(false);
    let first_effects = first
        .apply(&left, 1, &inputs)
        .expect("the fixture applies the authored transition");
    let second_effects = second
        .apply(&right, 1, &[inputs[1], inputs[0]])
        .expect("the fixture applies the authored transition");
    assert_eq!(first_effects.writes(), second_effects.writes());
    assert_eq!(
        first_effects.audit_receipts(),
        second_effects.audit_receipts()
    );
    assert_eq!(
        first_effects.committed_events(),
        second_effects.committed_events()
    );
    assert_eq!(first_effects.next_labor(), second_effects.next_labor());
    assert_eq!(
        first
            .graph
            .state_hash()
            .expect("the fixture graph hashes its state"),
        second
            .graph
            .state_hash()
            .expect("the fixture graph hashes its state")
    );
}

#[test]
fn population_and_arithmetic_refusals_precede_effects() {
    assert_eq!(
        StaffingPolicy::one_period(0),
        Err(StaffingError::ZeroSchedule)
    );
    let mut fixture = Fixture::new(false);
    let a = fixture.node("a");
    fixture
        .graph
        .update_node(a, RESERVE_POPULATION, 0.0)
        .expect("the fixture node carries the authored attribute");
    let composition = composition();
    assert!(matches!(
        fixture.apply(&composition, 1, &requests(&composition, 1, [0, 0])),
        Err(MaterialStaffingError::Core(
            StaffingError::PopulationInvariant
        ))
    ));
    fixture
        .graph
        .update_node(a, RESERVE_POPULATION, 1.0)
        .expect("the fixture node carries the authored attribute");
    let before = fixture
        .graph
        .state_hash()
        .expect("the fixture graph hashes its state");
    assert!(matches!(
        fixture.apply(&composition, 1, &requests(&composition, 1, [u64::MAX, 1])),
        Err(MaterialStaffingError::Core(StaffingError::Arithmetic))
    ));
    assert_eq!(
        fixture
            .graph
            .state_hash()
            .expect("the fixture graph hashes its state"),
        before
    );
    let overflowing =
        StaffingComposition::try_new(vec![binding("a", pool(1, 4, u64::MAX, &[1, 2]))])
            .expect("the authored fixture satisfies the constructor invariants");
    assert!(matches!(
        fixture.apply(&overflowing, 1, &requests(&overflowing, 1, [0, 0])),
        Err(MaterialStaffingError::Core(StaffingError::Arithmetic))
    ));
    assert_eq!(
        fixture
            .graph
            .state_hash()
            .expect("the fixture graph hashes its state"),
        before
    );
}

#[test]
fn dropping_a_successful_detached_candidate_does_not_publish_its_writes() {
    let fixture = Fixture::new(false);
    let before = fixture
        .graph
        .state_hash()
        .expect("the fixture graph hashes its state");
    let mut candidate = fixture.graph.detached_copy();
    let composition = composition();
    let effects = super::apply_material_staffing(
        &mut candidate,
        StaffingEffectContext {
            types: &fixture.types,
            enums: &fixture.enums,
            resolver: &fixture.resolver,
        },
        &composition,
        1,
        &requests(&composition, 1, [0, 0]),
        &[],
    )
    .expect("the fixture applies the authored staffing");
    assert_eq!(effects.writes().len(), 3);
    assert_ne!(
        candidate
            .state_hash()
            .expect("the fixture graph hashes its state"),
        before
    );
    drop(candidate);
    assert_eq!(
        fixture
            .graph
            .state_hash()
            .expect("the fixture graph hashes its state"),
        before
    );
}

#[test]
fn one_workplace_updates_two_resident_partitions_and_memory_without_duplicate_people() {
    let mut fixture = Fixture::new(false);
    let combined = pool(1, 6, 160, &[1, 2]);
    let binding = StaffingNodeBinding::try_new(
        subject("a-workplace"),
        combined,
        vec![
            member_binding("a", &pool(1, 4, 160, &[1])),
            member_binding("b", &pool(2, 2, 160, &[2])),
        ],
    )
    .expect("the authored fixture satisfies the constructor invariants");
    let composition = StaffingComposition::try_new(vec![binding])
        .expect("the authored fixture satisfies the constructor invariants");
    let effects = fixture
        .apply(&composition, 1, &requests(&composition, 1, [80, 80]))
        .expect("the fixture applies the authored transition");
    assert_eq!(effects.staffing_receipts()[0].closing_employed(), 3);
    assert_eq!(
        effects
            .member_receipts()
            .iter()
            .map(|r| (r.closing_employed, r.closing_reserve))
            .collect::<Vec<_>>(),
        [(2, 2), (1, 1)]
    );
    assert_eq!(
        effects
            .next_member_labor()
            .iter()
            .map(|r| r.available_hours)
            .collect::<Vec<_>>(),
        [320, 160]
    );
    assert_eq!(
        fixture
            .graph
            .node_attribute(fixture.node("a"), EMPLOYED_POPULATION)
            .expect("the fixture node carries the authored attribute"),
        2.0
    );
    assert_eq!(
        fixture
            .graph
            .node_attribute(fixture.node("b"), EMPLOYED_POPULATION)
            .expect("the fixture node carries the authored attribute"),
        1.0
    );
    assert_eq!(
        fixture
            .graph
            .node_attribute(fixture.node("a-workplace"), PREVIOUS_UNRETAINED_HOURS)
            .expect("the fixture node carries the authored attribute"),
        160.0
    );
    let recovered = fixture
        .apply(&composition, 2, &requests(&composition, 2, [480, 480]))
        .expect("the fixture applies the authored transition");
    assert_eq!(
        recovered
            .member_receipts()
            .iter()
            .map(|r| r.hires)
            .collect::<Vec<_>>(),
        [2, 1]
    );
    assert_eq!(recovered.next_labor()[0].available, 960);
}

/// A fixture whose two workplaces declare what the stop rule remembers (PER-371). Workplace `a` is held, with
/// three periods since it worked and two quiet ones; member `a` holds five people where four were captured.
fn standing_fixture() -> Fixture {
    fixture_from(STANDING_WORLD)
}

const STANDING_WORLD: &str = "(scenario staffing/fixture
          (deffield social-class/employed-population int extensive)
          (deffield social-class/reserve-population int extensive)
          (deffield business/previous-unretained-labor-hours int extensive)
          (deffield business/stop-hold int extensive)
          (deffield business/periods-since-work int extensive)
          (deffield business/quiet-periods int extensive)
          (node a NodeType/SOCIAL_CLASS (social-class/employed-population 3) (social-class/reserve-population 2))
          (node a-workplace NodeType/BUSINESS (business/previous-unretained-labor-hours 480)
            (business/stop-hold 1) (business/periods-since-work 3) (business/quiet-periods 2))
          (node b NodeType/SOCIAL_CLASS (social-class/employed-population 1) (social-class/reserve-population 1))
          (node b-workplace NodeType/BUSINESS (business/previous-unretained-labor-hours 160)
            (business/stop-hold 0) (business/periods-since-work 0) (business/quiet-periods 0))
          (node land NodeType/TERRITORY))";

fn fixture_from(source: &str) -> Fixture {
    let mut graph = HypergraphStore::new();
    let scenario =
        scenario::load_scenario(source, &mut graph).expect("the authored scenario compiles");
    let resolver = StableElementResolver::seal(
        &graph,
        &scenario.id,
        &scenario.node_content_ids,
        &scenario.hyperedge_content_ids,
    )
    .expect("the fixture seals the prepared period");
    Fixture {
        graph,
        types: TypeEnv {
            membership_fields: BTreeMap::new(),
            fields: scenario.fields,
            exemptions: &[],
        },
        enums: scenario.enums,
        resolver,
    }
}

/// Workplaces `a` (pool 1) and `b` (pool 2), one member each.
fn two_pools() -> StaffingComposition {
    StaffingComposition::try_new(vec![
        binding("a", pool(1, 4, 160, &[1])),
        binding("b", pool(2, 2, 160, &[2])),
    ])
    .expect("the authored fixture satisfies the constructor invariants")
}

fn one_place() -> Vec<StaffingPlace> {
    vec![StaffingPlace {
        pools: vec![
            StaffingPoolId::from_bytes([1; 32]),
            StaffingPoolId::from_bytes([2; 32]),
        ],
    }]
}

#[test]
fn places_need_every_pool_exactly_once() {
    let placed = two_pools()
        .with_places(one_place())
        .expect("one place of both pools");
    assert!(placed.seeks_in_place() && !two_pools().seeks_in_place());
    assert_eq!(placed.places(), one_place());
    let half = vec![StaffingPlace {
        pools: vec![StaffingPoolId::from_bytes([1; 32])],
    }];
    assert!(two_pools().with_places(half).is_err());
    let mut twice = one_place();
    twice.push(one_place().remove(0));
    assert_eq!(
        two_pools().with_places(twice).err(),
        Some(MaterialStaffingError::Core(StaffingError::DuplicatePool))
    );
    let foreign = vec![StaffingPlace {
        pools: vec![
            StaffingPoolId::from_bytes([1; 32]),
            StaffingPoolId::from_bytes([7; 32]),
        ],
    }];
    assert!(two_pools().with_places(foreign).is_err());
}

#[test]
fn the_stop_rule_s_memory_is_read_from_the_workplace_nodes() {
    let fixture = standing_fixture();
    let context = StaffingEffectContext {
        types: &fixture.types,
        enums: &fixture.enums,
        resolver: &fixture.resolver,
    };
    let standing = super::read_standing(&fixture.graph, context, &two_pools(), &[])
        .expect("the standing reads");
    let rows = standing.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (
            rows[0].site_id,
            rows[0].hold,
            rows[0].periods_since_work,
            rows[0].quiet_periods
        ),
        (SiteId::from_bytes([1; 32]), StopHold::Held, 3, 2)
    );
    assert_eq!(
        (
            rows[1].hold,
            rows[1].periods_since_work,
            rows[1].quiet_periods
        ),
        (StopHold::Free, 0, 0)
    );
    // A graph that does not declare the fields refuses: the memory is never assumed empty.
    let plain = Fixture::new(false);
    let context = StaffingEffectContext {
        types: &plain.types,
        enums: &plain.enums,
        resolver: &plain.resolver,
    };
    assert_eq!(
        super::read_standing(&plain.graph, context, &two_pools(), &[]).err(),
        Some(MaterialStaffingError::FieldDeclaration(super::STOP_HOLD))
    );
}

#[test]
fn what_stopped_plants_asked_of_a_company_is_read_from_its_node() {
    let company = CompanyId::from_bytes([7; 32]);
    let StableElementKey::Node { local_name, .. } =
        company_graph::company_key("staffing/fixture", company)
    else {
        panic!("a company is a node");
    };
    let quiet = "(deffield business/quiet-periods int extensive)";
    let land = "(node land NodeType/TERRITORY)";
    let world = STANDING_WORLD
        .replace(
            quiet,
            &format!(
                "{quiet} (deffield organization/restart-plants int extensive) (deffield organization/restart-dollars int extensive)"
            ),
        )
        .replace(
            land,
            &format!(
                "(node {local_name} NodeType/ORGANIZATION (organization/restart-plants 2) (organization/restart-dollars 125000000)) {land}"
            ),
        );
    let fixture = fixture_from(&world);
    let context = StaffingEffectContext {
        types: &fixture.types,
        enums: &fixture.enums,
        resolver: &fixture.resolver,
    };
    let payouts = [CompanyPayoutPolicy {
        company,
        earnings_bps: 10_000,
        claims: Vec::new(),
    }];
    let read = |companies: &[CompanyPayoutPolicy]| {
        super::read_standing(&fixture.graph, context, &two_pools(), companies)
            .expect("the standing")
            .restart_asks()
            .clone()
    };
    let asked = RestartAsk {
        plants: 2,
        dollars: 125_000_000,
    };
    assert_eq!(read(&payouts), BTreeMap::from([(company, asked)]));
    // A world whose companies hold nothing back, a game saved before ADR464 too, reads no company.
    assert_eq!(read(&[]), BTreeMap::new());
}

#[test]
fn a_composition_with_places_reads_each_member_s_living_force() {
    let fixture = standing_fixture();
    let context = StaffingEffectContext {
        types: &fixture.types,
        enums: &fixture.enums,
        resolver: &fixture.resolver,
    };
    // Member `a` holds five people on its node; its captured force is four.
    let captured =
        super::composition::read_opening(&fixture.graph, context, &two_pools(), 2, |_| false);
    assert!(matches!(
        captured.err(),
        Some(MaterialStaffingError::Core(
            StaffingError::PopulationInvariant
        ))
    ));
    let placed = two_pools()
        .with_places(one_place())
        .expect("one place of both pools");
    let living = super::composition::read_opening(&fixture.graph, context, &placed, 2, |_| false)
        .expect("a moved person is read");
    let pool = &living.state.pools()[0];
    assert_eq!(
        (
            pool.employed(),
            pool.reserve(),
            pool.binding().labor_force()
        ),
        (3, 2, 5)
    );
    assert_eq!(living.members[0][0].binding().labor_force(), 5);
}
