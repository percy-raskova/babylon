//! Strike identities survive a real material close, a checkpoint and another period.
use crate::organizer_aid_fixture as fixture;
use crate::support::{self as country, Additions, Session};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_circuit_worlds::{Kind, Place, Workplace};
use babylon_graph::substrate::GraphSubstrate;
use babylon_material_circuit::{PayFightBook, PeriodOrders, WithheldHoursOrder};
use babylon_tick::material_world::{MaterialWorldRegister, PayFightRegister};

const PLANT: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Utility,
};
const EARLIER: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Farm,
};

const FIELDS: &str = "
    (defenum StrikeEnd (STANDING WON CALLED_OFF WENT_BACK))
    (deffield strike/began int extensive)
    (deffield strike/called int extensive)
    (deffield strike/turns int extensive)
    (deffield strike/end enum StrikeEnd)
    (deffield strike/hours int extensive :member NodeType/HOUSEHOLD)
    (deffield strike/turns-out int extensive :member NodeType/HOUSEHOLD)
    (deffield strike/helped int extensive :member NodeType/HOUSEHOLD)
    (deffield strike/through int extensive :member NodeType/HOUSEHOLD)";

/// These hours are on the opening order. The material close must turn them
/// into withholding receipts before the strike reader can see them.
fn session(already_out: bool) -> Session {
    open(
        already_out.then_some(EARLIER),
        &[PLANT],
        Additions {
            hyperedge_types: "STRIKE",
            fields:
                "(manifest strike-room (ceiling HyperedgeType/STRIKE :ceiling 4 :max-members 3))",
            ..Additions::default()
        },
    )
}

fn open(earlier: Option<Workplace>, places: &[Workplace], added: Additions<'_>) -> Session {
    let mut orders = PeriodOrders::none(1);
    for place in places {
        orders.withheld_hours.push(WithheldHoursOrder {
            member_id: place.member_id(),
            hours: 2,
        });
    }
    let payment = PayFightRegister::try_new(PayFightBook::default(), Some(orders))
        .expect("a withholding order for the first period");
    let previous = if let Some(home) = earlier {
        format!(
            "(hyperedge walkout HyperedgeType/STRIKE (members {}
          (member NodeType/HOUSEHOLD {} (strike/hours 4) (strike/turns-out 1) (strike/helped 0) (strike/through 0))))
          (hyperedge-attr walkout strike/began 0)
          (hyperedge-attr walkout strike/called 0)
          (hyperedge-attr walkout strike/turns 1)
          (hyperedge-attr walkout strike/end StrikeEnd/STANDING)",
            country::workplace_name(PLANT),
            country::household_name(home.workers())
        )
    } else {
        String::new()
    };
    country::open_with_pay_fight(
        &Additions {
            fields: &format!("{}\n{FIELDS}", added.fields),
            elements: &format!("{}\n{previous}", added.elements),
            ..added
        },
        country::organizer(),
        Some(payment),
    )
}

fn read(session: &Session, already_out: bool) -> String {
    let graph = session.graph_session().graph();
    let resolver = session.graph_session().stable_resolver();
    let [strike] = graph.hyperedges("STRIKE")[..] else {
        panic!("the workplace has one strike");
    };
    let name = format!("strike-m{}", strike.0);
    assert_eq!(resolver.hyperedge_handle_by_local_name(&name), Ok(strike));
    assert!(resolver.hyperedge_handle_by_local_name("walkout").is_err());
    let node = |key: String| {
        resolver
            .node_handle_by_local_name(&key)
            .expect("named node")
    };
    let joiner = node(country::household_name(PLANT.workers()));
    let mut members = vec![node(country::workplace_name(PLANT)), joiner];
    if already_out {
        let home = node(country::household_name(EARLIER.workers()));
        members.push(home);
        assert_eq!(
            graph.membership_attribute(strike, home, "strike/hours"),
            Ok(4.0)
        );
        assert_eq!(
            graph.membership_attribute(strike, home, "strike/turns-out"),
            Ok(1.0)
        );
    }
    members.sort_unstable();
    assert_eq!(graph.members_of(strike), Ok(members));
    assert_eq!(
        graph.membership_attribute(strike, joiner, "strike/hours"),
        Ok(2.0)
    );
    assert_eq!(
        graph.membership_attribute(strike, joiner, "strike/turns-out"),
        Ok(1.0)
    );
    assert_eq!(
        graph.hyperedge_attribute(strike, "strike/began"),
        Ok(if already_out { 0.0 } else { 1.0 })
    );
    assert_eq!(
        graph.hyperedge_attribute(strike, "strike/turns"),
        Ok(if already_out { 2.0 } else { 1.0 })
    );
    assert_eq!(graph.hyperedge_attribute(strike, "strike/end"), Ok(0.0));
    name
}

fn check_strike_checkpoint(already_out: bool) {
    let mut live = session(already_out);
    let mut restored = session(already_out);
    let opening = live
        .graph_session()
        .stable_resolver()
        .hyperedge_handle_by_local_name("walkout")
        .ok();
    assert_eq!(opening.is_some(), already_out);
    let candidate = fixture::prepare(&live, None);
    restored
        .restore_full_checkpoint(
            candidate.graph_report().result_stable_graph(),
            candidate.graph_report().material_state_rows(),
            candidate
                .graph_report()
                .result_registers()
                .canonical_bytes(),
            MaterialWorldRegister::decode_external(
                live.catalog(),
                candidate.material().register().canonical_bytes().to_vec(),
            )
            .expect("the stored country reads back"),
        )
        .expect("the strike checkpoint restores");
    fixture::commit(&mut live, &mut CollectingSink::default(), candidate);
    let name = read(&live, already_out);
    if let Some(previous) = opening {
        let minted = live
            .graph_session()
            .stable_resolver()
            .hyperedge_handle_by_local_name(&name)
            .expect("the replacement strike");
        assert!(
            minted.0 > previous.0,
            "a replacement gets a fresh allocator identity"
        );
    }
    assert_eq!(read(&restored, already_out), name);
    assert_eq!(
        live.current_world_hash().expect("live hash"),
        restored.current_world_hash().expect("restored hash")
    );
    assert_eq!(
        fixture::prepare(&live, None).identity(),
        fixture::prepare(&restored, None).identity()
    );
}

#[test]
fn withheld_hours_mint_a_stable_strike_that_survives_a_checkpoint() {
    check_strike_checkpoint(false);
}

#[test]
fn another_household_joins_by_replacing_the_strike_and_preserving_its_history() {
    check_strike_checkpoint(true);
}

#[path = "strike_groups.rs"]
mod groups;
