use std::sync::OnceLock;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::stable_state::StableGraphStateRowsInput;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::replay_session::ReplayCommitDisposition;

use super::super::ProductionProjectionError;
use super::members::StaffingGraph;
use super::projection;
use super::projection::{MemberChanges, Result, Stocks, INTEGER_FIELDS};
use crate::michigan_content::MichiganContentPreset;
use crate::michigan_economy;
use crate::production_observation::{CompletedProductionStaffing, ProductionStaffingAccount};
use crate::stored_tick::StoredEvent;
use babylon_bsl::identity_codec::StableBslValue;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::stable_state;
use babylon_graph::stable_state::StableGraphState;
use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::StaffingMemberBinding;
use babylon_tick::choice_receipt::ChoiceReceiptRef;
use babylon_tick::material_staffing::StaffingComposition;
use babylon_tick::material_staffing::{
    EMPLOYED_POPULATION, PREVIOUS_UNRETAINED_HOURS, RESERVE_POPULATION,
};
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};
use std::collections::BTreeSet;

#[derive(Clone)]
struct Window {
    opening: Option<StableGraphState>,
    graph: StableGraphState,
    register: MaterialWorldRegister,
    events: Vec<StoredEvent>,
    receipts: Option<MaterialTickReceipts>,
}

impl Window {
    fn project(&self) -> Result<Vec<ProductionStaffingAccount>> {
        projection::project_staffing_accounts(
            &fixture().composition,
            (&self.graph).into(),
            &self.register,
            self.opening.as_ref().map(Into::into),
            &self.events,
            self.receipts.as_ref(),
        )
    }
}

struct PublishedFixture {
    composition: StaffingComposition,
    catalog: MaterialCatalog,
    windows: Vec<Window>,
}

/// Actual engine publications through an in-memory commit sink. Database
/// authentication is a separate live test; these tests begin at its typed seam.
fn fixture() -> &'static PublishedFixture {
    static FIXTURE: OnceLock<PublishedFixture> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let foundation = MichiganContentPreset::FourWeekStandard
            .create_foundation(&crate::test_support::catalog())
            .expect("the authored catalog builds the foundation");
        let composition = foundation.labor().clone();
        let catalog = foundation.material_catalog().clone();
        let mut session = foundation
            .into_session()
            .expect("the fixture opens a session");
        let mut windows = vec![Window {
            opening: None,
            graph: session
                .graph_session()
                .stable_graph_state()
                .expect("the fixture graph has a stable state"),
            register: session.material().clone(),
            events: vec![],
            receipts: None,
        }];
        let mut sink = CollectingSink::default();
        for tick in 1..=8 {
            let opening = session
                .graph_session()
                .stable_graph_state()
                .expect("the fixture graph has a stable state");
            let actions = OrderedPracticeActionBatch::empty(
                session.graph_session().session_identity().clone(),
                tick,
            )
            .expect("the empty authored batch constructs");
            let prepared = session
                .prepare_advance(&actions)
                .expect("the session prepares the authored advance");
            let window = Window {
                opening: Some(opening),
                receipts: Some(
                    babylon_tick::material_world::decode_material_receipts(
                        prepared.material().receipt_bytes(),
                    )
                    .expect("the canonical bytes decode into the declared type"),
                ),
                graph: prepared.graph_report().result_stable_graph().clone(),
                register: prepared.material().register().clone(),
                events: prepared
                    .graph_report()
                    .successful_event_batch()
                    .events()
                    .iter()
                    .map(|event| StoredEvent {
                        emitting_rule: event.emitting_rule().to_owned(),
                        choice_receipt_ordinal: event
                            .choice_receipt()
                            .map(ChoiceReceiptRef::encounter_ordinal),
                        event_type: event.event_type().to_owned(),
                        fields: event.fields().to_vec(),
                    })
                    .collect(),
            };
            session
                .commit_prepared_and_publish(&mut sink, prepared, |_, _| {
                    Ok::<_, ()>(ReplayCommitDisposition::Committed)
                })
                .expect("the prepared period commits");
            assert_eq!(window.register, *session.material());
            assert_eq!(
                window.graph,
                session
                    .graph_session()
                    .stable_graph_state()
                    .expect("the fixture graph has a stable state")
            );
            windows.push(window);
        }
        PublishedFixture {
            composition,
            catalog,
            windows,
        }
    })
}

fn committed() -> Window {
    fixture().windows[1].clone()
}

fn field_mut<'a>(event: &'a mut StoredEvent, name: &str) -> &'a mut StableBslValue {
    &mut event
        .fields
        .iter_mut()
        .find(|(key, _)| key == name)
        .expect("the fixture holds the searched element")
        .1
}

fn event_integer(event: &StoredEvent, name: &str) -> u64 {
    let value = &event
        .fields
        .iter()
        .find(|(key, _)| key == name)
        .expect("the fixture holds the searched element")
        .1;
    let StableBslValue::Int(value) = value else {
        panic!("integer event fixture");
    };
    u64::try_from(*value).expect("the fixture value fits the target range")
}

fn local_name() -> &'static str {
    let StableElementKey::Node { local_name, .. } = fixture().composition.bindings()[0].subject()
    else {
        panic!("node binding");
    };
    local_name
}

fn stock_subject(field: &str) -> &'static str {
    if field == PREVIOUS_UNRETAINED_HOURS {
        return local_name();
    }
    let StableElementKey::Node { local_name, .. } =
        fixture().composition.bindings()[0].members()[0].subject()
    else {
        panic!("member node")
    };
    local_name
}

fn graph_rows(graph: &StableGraphState) -> StableGraphStateRowsInput {
    let rows = graph.rows();
    StableGraphStateRowsInput {
        nodes: rows.nodes().to_vec(),
        node_f64: rows.node_f64().to_vec(),
        edges: rows.edges().to_vec(),
        hyperedges: rows.hyperedges().to_vec(),
        edge_f64: rows.edge_f64().to_vec(),
        node_currency: rows.node_currency().to_vec(),
        hyperedge_f64: rows.hyperedge_f64().to_vec(),
        membership_f64: rows.membership_f64().to_vec(),
        membership_currency: rows.membership_currency().to_vec(),
        cursors: None,
    }
}

fn change_graph(
    graph: &StableGraphState,
    edit: impl FnOnce(&mut StableGraphStateRowsInput),
) -> StableGraphState {
    let mut rows = graph_rows(graph);
    edit(&mut rows);
    stable_state::compose_stable_graph_state_from_rows(graph.scenario_scope(), rows)
        .expect("the authored rows compose a stable graph state")
}

fn set_graph_number(graph: &StableGraphState, field: &str, value: f64) -> StableGraphState {
    change_graph(graph, |rows| {
        rows.node_f64
            .iter_mut()
            .find(|(node, key, _)| node == stock_subject(field) && key == field)
            .expect("the fixture holds the searched element")
            .2 = value.to_bits();
    })
}

#[test]
fn foundation_reports_modeled_people_without_a_completed_staffing_event() {
    let foundation = &fixture().windows[0];
    let accounts = foundation
        .project()
        .expect("the fixture projection accepts the authored state");
    assert_eq!(accounts.len(), 5);
    assert_eq!(accounts.iter().map(|row| row.employed).sum::<u64>(), 31);
    assert!(accounts
        .iter()
        .all(|row| row.reserve == 0 && row.completed.is_none()));
    let pools: BTreeSet<_> = accounts.iter().map(|row| &row.pool_id).collect();
    assert_eq!(pools.len(), 5);
    for binding in fixture().composition.bindings() {
        let pool = binding.pool();
        let account = accounts
            .iter()
            .find(|row| row.pool_id == michigan_economy::digest_hex(&pool.pool_id().as_bytes()))
            .expect("the fixture holds the searched element");
        assert_eq!(
            account.site_id,
            michigan_economy::digest_hex(&pool.site_id().as_bytes())
        );
        assert_eq!(
            account.unit_id,
            michigan_economy::digest_hex(&pool.unit_id().as_bytes())
        );
        assert_eq!(account.labor_force, pool.labor_force());
    }
    for account in accounts {
        assert_eq!(account.hours_per_person, 160);
        assert_eq!(account.next_opening_period, 1);
        assert_eq!(account.next_opening_hours, account.employed * 160);
        assert_eq!(account.labor_force, account.employed + account.reserve);
    }
    let mut invented = foundation.clone();
    invented.events = committed().events;
    assert_eq!(invented.project(), Err(ProductionProjectionError::History));
    invented.events.clear();
    invented.opening = Some(invented.graph.clone());
    assert_eq!(invented.project(), Err(ProductionProjectionError::History));
}

#[test]
fn published_windows_keep_all_pools_exact_and_disclose_retention_release_and_rehire() {
    let mut saw_retention = false;
    let mut saw_release = false;
    let mut saw_rehire = false;
    let mut saw_quiet = false;
    for window in &fixture().windows[1..] {
        let accounts = window
            .project()
            .expect("the fixture projection accepts the authored state");
        assert_eq!(accounts.len(), 5);
        for account in accounts {
            assert_eq!(account.hours_per_person, 160);
            assert_eq!(account.employed + account.reserve, account.labor_force);
            assert_eq!(
                account.next_opening_period,
                window.register.completed_tick() + 1
            );
            assert_eq!(account.next_opening_hours, account.employed * 160);
            let completed = account
                .completed
                .expect("the fixture account carries its completed state");
            assert_eq!(completed.period, window.register.completed_tick());
            assert_eq!(
                account.previous_unretained_hours,
                completed.current_unretained_hours
            );
            let event = window.events.iter().find(|event| {
                matches!(event.fields.iter().find(|(name, _)| name == "subject"),
                    Some((_, StableBslValue::Node(StableElementKey::Node { scenario, local_name })))
                        if *scenario == account.subject.scenario && *local_name == account.subject.local_name)
            }).expect("the fixture holds the searched element");
            assert_eq!(
                completed.retained_hours,
                event_integer(event, "retained-hours")
            );
            assert_eq!(completed.hires, event_integer(event, "hires"));
            assert_eq!(completed.separations, event_integer(event, "separations"));
            saw_retention |= completed.retained_hours > completed.current_unretained_hours;
            saw_release |= completed.separations > 0;
            saw_rehire |= completed.hires > 0;
            saw_quiet |= completed.hires == 0 && completed.separations == 0;
        }
    }
    assert!(
        saw_retention,
        "published windows include a retained work request"
    );
    assert!(saw_release, "published windows include separations");
    assert!(
        saw_rehire,
        "published windows include hires from the closed reserve"
    );
    assert!(
        saw_quiet,
        "completed zero movement remains a present account"
    );
}

#[test]
fn receipt_order_is_irrelevant_but_missing_duplicate_and_extra_subjects_refuse() {
    let original = committed();
    let expected = original
        .project()
        .expect("the fixture projection accepts the authored state");
    let mut reordered = original.clone();
    reordered.events.reverse();
    assert_eq!(
        reordered
            .project()
            .expect("the fixture projection accepts the authored state"),
        expected
    );
    let mut missing = original.clone();
    missing.events.remove(0);
    assert_eq!(missing.project(), Err(ProductionProjectionError::History));
    let mut duplicate = original.clone();
    duplicate.events.push(duplicate.events[0].clone());
    assert_eq!(duplicate.project(), Err(ProductionProjectionError::History));
    let mut extra = original.clone();
    let mut event = extra.events[0].clone();
    let StableBslValue::Node(StableElementKey::Node { local_name, .. }) =
        field_mut(&mut event, "subject")
    else {
        panic!("node subject");
    };
    local_name.push_str("-foreign");
    extra.events.push(event);
    assert_eq!(extra.project(), Err(ProductionProjectionError::History));
    let mut no_opening = original;
    no_opening.opening = None;
    assert_eq!(
        no_opening.project(),
        Err(ProductionProjectionError::History)
    );
}

#[test]
fn staffing_emitter_choice_and_subject_contracts_are_closed() {
    type Edit = fn(&mut StoredEvent);
    let edits: [(&str, Edit); 5] = [
        ("foreign emitter", |event| {
            event.emitting_rule = "foreign-rule".into();
        }),
        ("wrong event type", |event| {
            event.event_type = "OTHER_EVENT".into();
        }),
        ("choice evidence", |event| {
            event.choice_receipt_ordinal = Some(0);
        }),
        ("non-node subject", |event| {
            *field_mut(event, "subject") = StableBslValue::Int(1);
        }),
        ("foreign subject", |event| {
            let StableBslValue::Node(StableElementKey::Node { scenario, .. }) =
                field_mut(event, "subject")
            else {
                panic!("node subject");
            };
            *scenario = "foreign-scenario".into();
        }),
    ];
    for (label, edit) in edits {
        let mut window = committed();
        edit(&mut window.events[0]);
        assert_eq!(
            window.project(),
            Err(ProductionProjectionError::History),
            "{label}"
        );
    }
    let mut window = committed();
    let expected = window
        .project()
        .expect("the fixture projection accepts the authored state");
    let mut unrelated = window.events[0].clone();
    unrelated.emitting_rule = "unrelated-rule".into();
    unrelated.event_type = "UNRELATED_EVENT".into();
    window.events.push(unrelated);
    assert_eq!(
        window
            .project()
            .expect("the fixture projection accepts the authored state"),
        expected
    );
}

#[test]
fn event_fields_reject_missing_unknown_duplicate_and_noninteger_values() {
    type Edit = fn(&mut StoredEvent);
    let edits: [(&str, Edit); 4] = [
        ("missing", |event| {
            event.fields.pop();
        }),
        ("extra", |event| {
            event
                .fields
                .push(("unexpected".into(), StableBslValue::Int(1)));
        }),
        ("unknown", |event| event.fields[0].0 = "unexpected".into()),
        ("duplicate", |event| {
            event.fields[0] = event.fields[1].clone();
        }),
    ];
    for (label, edit) in edits {
        let mut window = committed();
        edit(&mut window.events[0]);
        assert_eq!(
            window.project(),
            Err(ProductionProjectionError::History),
            "{label}"
        );
    }
    for value in [
        StableBslValue::Int(-1),
        StableBslValue::RealBits(40.0_f64.to_bits()),
        StableBslValue::CurrencyMicroUnits(40),
        StableBslValue::Bool(true),
    ] {
        let mut window = committed();
        *field_mut(&mut window.events[0], "current-unretained-hours") = value;
        assert_eq!(window.project(), Err(ProductionProjectionError::State));
    }
}

#[test]
fn all_receipt_endpoints_and_flow_counts_must_agree_with_the_graph_window() {
    for field in INTEGER_FIELDS
        .into_iter()
        .filter(|field| *field != "retained-hours")
    {
        let mut window = committed();
        let value = field_mut(&mut window.events[0], field);
        let StableBslValue::Int(number) = value else {
            panic!("integer");
        };
        *number += 1;
        assert_eq!(
            window.project(),
            Err(ProductionProjectionError::History),
            "{field}"
        );
    }
}

#[test]
fn opening_and_closing_stocks_memory_owner_and_scope_are_bound() {
    for opening in [false, true] {
        for field in [
            EMPLOYED_POPULATION,
            RESERVE_POPULATION,
            PREVIOUS_UNRETAINED_HOURS,
        ] {
            let mut window = committed();
            let graph = if opening {
                window
                    .opening
                    .as_ref()
                    .expect("the fixture set the optional field before this read")
            } else {
                &window.graph
            };
            let changed = change_graph(graph, |rows| {
                let row = rows
                    .node_f64
                    .iter_mut()
                    .find(|(node, key, _)| node == stock_subject(field) && key == field)
                    .expect("the fixture holds the searched element");
                row.2 = (f64::from_bits(row.2) + 1.0).to_bits();
            });
            if opening {
                window.opening = Some(changed);
            } else {
                window.graph = changed;
            }
            assert!(window.project().is_err(), "opening={opening} {field}");
        }
        let mut window = committed();
        let graph = if opening {
            window
                .opening
                .as_ref()
                .expect("the fixture set the optional field before this read")
        } else {
            &window.graph
        };
        let changed = change_graph(graph, |rows| {
            rows.nodes
                .iter_mut()
                .find(|(node, _)| node == local_name())
                .expect("the fixture holds the searched element")
                .1 = "ORGANIZATION".into();
        });
        if opening {
            window.opening = Some(changed);
        } else {
            window.graph = changed;
        }
        assert_eq!(window.project(), Err(ProductionProjectionError::State));
        let mut window = committed();
        let graph = if opening {
            window
                .opening
                .as_ref()
                .expect("the fixture set the optional field before this read")
        } else {
            &window.graph
        };
        let changed =
            stable_state::compose_stable_graph_state_from_rows("foreign-scope", graph_rows(graph))
                .expect("the authored rows compose a stable graph state");
        if opening {
            window.opening = Some(changed);
        } else {
            window.graph = changed;
        }
        assert_eq!(window.project(), Err(ProductionProjectionError::History));
    }
}

#[test]
fn graph_numeric_lane_and_exact_integer_boundary_are_enforced() {
    let window = committed();
    for value in [-1.0, 0.5, 9_007_199_254_740_994.0] {
        let mut changed = window.clone();
        changed.graph = set_graph_number(&changed.graph, PREVIOUS_UNRETAINED_HOURS, value);
        assert_eq!(changed.project(), Err(ProductionProjectionError::State));
    }
    let exact = set_graph_number(
        &window.graph,
        PREVIOUS_UNRETAINED_HOURS,
        9_007_199_254_740_992.0,
    );
    assert_eq!(
        StaffingGraph::new((&exact).into())
            .expect("the constructor accepts the authored fixture arguments")
            .stocks(&fixture().composition.bindings()[0])
            .expect("the fixture call `stocks` succeeds for the authored inputs")
            .previous,
        1_u64 << 53
    );
    let mut missing = window.clone();
    missing.graph = change_graph(&missing.graph, |rows| {
        rows.node_f64
            .retain(|(node, key, _)| node != local_name() || key != PREVIOUS_UNRETAINED_HOURS);
    });
    assert_eq!(missing.project(), Err(ProductionProjectionError::State));
    let mut wrong_lane = window;
    wrong_lane.graph = change_graph(&wrong_lane.graph, |rows| {
        rows.node_f64
            .retain(|(node, key, _)| node != local_name() || key != PREVIOUS_UNRETAINED_HOURS);
        rows.node_currency
            .push((local_name().into(), PREVIOUS_UNRETAINED_HOURS.into(), 40));
    });
    assert_eq!(wrong_lane.project(), Err(ProductionProjectionError::State));
}

#[test]
fn next_labor_budget_and_pool_conservation_cannot_be_invented() {
    let original = committed();
    let pool = fixture().composition.bindings()[0].pool();
    let mut changed = original.clone();
    let mut state = changed.register.state().clone();
    state
        .labor
        .iter_mut()
        .find(|row| {
            row.site_id == pool.site_id()
                && row.unit_id == pool.unit_id()
                && row.period == state.period
        })
        .expect("the fixture holds the searched element")
        .available += 1;
    changed.register = MaterialWorldRegister::try_new(
        &fixture().catalog,
        changed.register.completed_tick(),
        state,
    )
    .expect("the authored fixture satisfies the constructor invariants");
    assert_eq!(changed.project(), Err(ProductionProjectionError::State));
    let mut changed = original.clone();
    let mut state = changed.register.state().clone();
    state
        .labor
        .retain(|row| row.site_id != pool.site_id() || row.unit_id != pool.unit_id());
    changed.register = MaterialWorldRegister::try_new(
        &fixture().catalog,
        changed.register.completed_tick(),
        state,
    )
    .expect("the authored fixture satisfies the constructor invariants");
    assert_eq!(changed.project(), Err(ProductionProjectionError::State));
    let mut changed = original;
    let event = &mut changed.events[0];
    *field_mut(event, "hires") = StableBslValue::Int(1);
    *field_mut(event, "separations") = StableBslValue::Int(1);
    assert_eq!(changed.project(), Err(ProductionProjectionError::History));
}

#[test]
fn full_typed_integer_hours_above_graph_precision_survive_the_complete_account_path() {
    let people = 225_179_981_368_525;
    let request = 9_007_199_254_740_992;
    let next_hours = 9_007_199_254_741_000;
    let mut event = committed().events[0].clone();
    let values = [
        1, people, 0, request, request, request, people, 0, 0, people, 0, next_hours,
    ];
    for (field, value) in INTEGER_FIELDS.iter().zip(values) {
        *field_mut(&mut event, field) = StableBslValue::Int(
            i64::try_from(value).expect("the fixture value fits the target range"),
        );
    }
    let (_, values) = projection::event_fields(&event)
        .expect("the fixture call `event_fields` succeeds for the authored inputs");
    assert_eq!(values[11], (1_u64 << 53) + 8);
    let opening = Stocks {
        employed: people,
        reserve: 0,
        previous: request,
    };
    let result =
        projection::completed_account(1, opening, opening, 40, values, MemberChanges::default())
            .expect("the fixture call `completed_account` succeeds for the authored inputs");
    assert_eq!(result.current_unretained_hours, request);
    assert_eq!(result.retained_hours, request);
    assert_eq!(result.target_employed, people);
    assert_eq!(result.hires, 0);
    assert_eq!(result.separations, 0);
}

#[test]
fn member_receipt_omission_duplication_and_residence_forgery_refuse_even_with_valid_pool_totals() {
    let original = committed();
    original
        .project()
        .expect("the fixture projection accepts the authored state");
    let mut missing = original.clone();
    missing
        .receipts
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .staffing_members
        .pop();
    assert_eq!(missing.project(), Err(ProductionProjectionError::History));
    let mut duplicate = original.clone();
    let row = duplicate
        .receipts
        .as_ref()
        .expect("the fixture set the optional field before this read")
        .staffing_members[0]
        .clone();
    duplicate
        .receipts
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .staffing_members
        .push(row);
    assert_eq!(duplicate.project(), Err(ProductionProjectionError::History));
    let mut changed = original;
    let row = &mut changed
        .receipts
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .staffing_members[0];
    row.member = StaffingMemberBinding::try_new(
        row.member.member_id(),
        row.member.household_id(),
        "county:26099"
            .parse()
            .expect("the authored literal parses as the declared type"),
        row.member.labor_force(),
    )
    .expect("the authored fixture satisfies the constructor invariants");
    assert_eq!(changed.project(), Err(ProductionProjectionError::History));
}

#[test]
fn demographic_loss_and_hiring_reconcile_against_the_same_opening() {
    let opening = Stocks {
        employed: 2,
        reserve: 3,
        previous: 0,
    };
    let closing = Stocks {
        employed: 2,
        reserve: 1,
        previous: 0,
    };
    // One employed resident and one reserve resident die before one funded hire.
    let event = [1, 1, 2, 0, 0, 0, 2, 1, 0, 2, 1, 320];
    let result = projection::completed_account(1, opening, closing, 160, event, removed((1, 1)))
        .expect("verified demographic removals and hiring reconcile");
    assert_eq!(result.opening_employed, 2);
    assert_eq!(result.opening_reserve, 3);
    assert_eq!(result.employed_removed, 1);
    assert_eq!(result.reserve_removed, 1);
    assert_eq!(result.hires, 1);
    assert_eq!(result.separations, 0);
    for forged in [(0, 0), (2, 0), (3, 1)] {
        assert_eq!(
            projection::completed_account(1, opening, closing, 160, event, removed(forged)),
            Err(ProductionProjectionError::History)
        );
    }
}

fn removed(removed: (u64, u64)) -> MemberChanges {
    MemberChanges {
        removed,
        returned: 0,
        moved: (0, 0),
    }
}

/// The event is the decision before any move and the graph closes after the moves: three persons came to
/// work here from another pool of the place and one left the people looking for work here for another.
#[test]
fn a_pool_s_account_closes_after_the_moves_its_event_was_decided_before() {
    let opening = Stocks {
        employed: 4,
        reserve: 5,
        previous: 0,
    };
    let closing = Stocks {
        employed: 8,
        reserve: 3,
        previous: 0,
    };
    // One hire of the pool's own; the event closes with 5 at work and 4 looking, at 40 hours a person.
    let event = [1, 4, 5, 0, 0, 0, 5, 1, 0, 5, 4, 200];
    let moved = MemberChanges {
        removed: (0, 0),
        returned: 0,
        moved: (3, 1),
    };
    assert_eq!(
        projection::completed_account(1, opening, closing, 40, event, MemberChanges::default()),
        Err(ProductionProjectionError::History),
        "without its moves the event does not reach the graph"
    );
    let done = projection::completed_account(1, opening, closing, 40, event, moved)
        .expect("the event and the moves reach the graph");
    assert_eq!((done.hires, done.separations), (1, 0));
    assert_eq!((done.arrived, done.left), (3, 1));
    // A move the receipts do not have is not taken on trust.
    for forged in [(2, 1), (3, 0), (9, 1)] {
        let forged = MemberChanges {
            removed: (0, 0),
            returned: 0,
            moved: forged,
        };
        assert_eq!(
            projection::completed_account(1, opening, closing, 40, event, forged),
            Err(ProductionProjectionError::History)
        );
    }
}

/// A period without moves writes the record it wrote before moves were recorded, and a record that names
/// moves is not read by a reader that does not know them.
#[test]
fn a_record_without_moves_keeps_its_bytes() {
    let opening = Stocks {
        employed: 2,
        reserve: 3,
        previous: 0,
    };
    let closing = Stocks {
        employed: 2,
        reserve: 1,
        previous: 0,
    };
    let event = [1, 1, 2, 0, 0, 0, 2, 1, 0, 2, 1, 320];
    let done = projection::completed_account(1, opening, closing, 160, event, removed((1, 1)))
        .expect("the account");
    let text = serde_json::to_string(&done).expect("the record serializes");
    assert_eq!(
        text,
        r#"{"period":1,"opening_employed":2,"opening_reserve":3,"employed_removed":1,"reserve_removed":1,"previous_unretained_hours":0,"current_unretained_hours":0,"retained_hours":0,"target_employed":2,"hires":1,"separations":0}"#
    );
    let read: CompletedProductionStaffing =
        serde_json::from_str(&text).expect("the record is read back");
    assert_eq!(read, done);
    let mut with = done;
    with.arrived = 3;
    let text = serde_json::to_string(&with).expect("the record serializes");
    assert!(text.ends_with(r#""separations":0,"arrived":3}"#));
}
