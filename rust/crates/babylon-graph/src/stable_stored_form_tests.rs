use crate::allocator_state::AllocatorCursors;
use crate::stable_element::StableIdentityError;
use crate::stable_state::{self, StableGraphState, StableGraphStateRowsInput};

/// One edit of a state's rows.
type Change = fn(&mut StableGraphStateRowsInput);

fn text(value: &str) -> String {
    value.to_owned()
}

/// Two nodes of one type, one edge and one hyperedge, with a value or an amount in every section.
/// Some values are zero, and one amount passes 2^53 micro-units.
fn every_section() -> StableGraphStateRowsInput {
    let member = |name: &str, field: &str| (text("market-a"), text(name), text(field));
    StableGraphStateRowsInput {
        nodes: vec![
            (text("shop"), text("site")),
            (text("clerks"), text("group")),
            (text("cooks"), text("group")),
        ],
        node_f64: vec![
            (text("cooks"), text("group/hours"), 40.0_f64.to_bits()),
            (text("clerks"), text("group/hours"), 0),
            (text("cooks"), text("group/anger"), 0.25_f64.to_bits()),
        ],
        edges: vec![(
            text("works-at"),
            text("cooks"),
            text("shop"),
            1.0_f64.to_bits(),
        )],
        hyperedges: vec![(
            text("market-a"),
            text("MARKET"),
            vec![text("shop"), text("clerks")],
        )],
        edge_f64: vec![(
            text("works-at"),
            text("cooks"),
            text("shop"),
            text("works-at/shift"),
            (-2.5_f64).to_bits(),
        )],
        node_currency: vec![(text("cooks"), text("group/wages"), 319_502_463_680_743_201)],
        hyperedge_f64: vec![(text("market-a"), text("market/reach"), 0.75_f64.to_bits())],
        membership_f64: vec![
            {
                let (edge, name, field) = member("shop", "market/share");
                (edge, name, field, 0)
            },
            {
                let (edge, name, field) = member("clerks", "market/share");
                (edge, name, field, 0.5_f64.to_bits())
            },
        ],
        membership_currency: vec![{
            let (edge, name, field) = member("shop", "market/sales");
            (edge, name, field, -9)
        }],
        cursors: Some(AllocatorCursors {
            next_node: 9,
            next_hyperedge: 4,
        }),
    }
}

fn state() -> StableGraphState {
    stable_state::compose_stable_graph_state_from_rows("test/stored", every_section())
        .expect("the authored rows compose")
}

fn stored_name(value: &str) -> Vec<u8> {
    [number(value.len()).as_slice(), value.as_bytes()].concat()
}

fn number(value: usize) -> [u8; 4] {
    u32::try_from(value).expect("a small number").to_be_bytes()
}

/// The whole stored form, written by hand. Nodes stand in name order: clerks, cooks, shop.
fn pinned() -> Vec<u8> {
    let float = |value: f64| value.to_bits().to_be_bytes();
    [
        b"babylon.stored-stable-graph\0".as_slice(),
        &number(1),
        &stored_name("test/stored"),
        // Node types, then nodes.
        &number(2),
        &stored_name("group"),
        &stored_name("site"),
        &number(3),
        &stored_name("clerks"),
        &number(0),
        &stored_name("cooks"),
        &number(0),
        &stored_name("shop"),
        &number(1),
        // Edge types, then edges.
        &number(1),
        &stored_name("works-at"),
        &number(1),
        &number(0),
        &number(1),
        &number(2),
        &float(1.0),
        // Hyperedge types, then hyperedges.
        &number(1),
        &stored_name("MARKET"),
        &number(1),
        &stored_name("market-a"),
        &number(0),
        &number(2),
        &number(0),
        &number(2),
        // Node f64: two fields, one value and two.
        &number(2),
        &stored_name("group/anger"),
        &stored_name("group/hours"),
        &number(1),
        &number(1),
        &float(0.25),
        &number(2),
        &number(0),
        &float(0.0),
        &number(1),
        &float(40.0),
        // Edge f64.
        &number(1),
        &stored_name("works-at/shift"),
        &number(1),
        &number(0),
        &float(-2.5),
        // Node Currency.
        &number(1),
        &stored_name("group/wages"),
        &number(1),
        &number(1),
        &319_502_463_680_743_201_i128.to_be_bytes(),
        // Hyperedge f64.
        &number(1),
        &stored_name("market/reach"),
        &number(1),
        &number(0),
        &float(0.75),
        // Membership f64: clerks stand before shop.
        &number(1),
        &stored_name("market/share"),
        &number(2),
        &number(0),
        &float(0.5),
        &number(1),
        &float(0.0),
        // Membership Currency.
        &number(1),
        &stored_name("market/sales"),
        &number(1),
        &number(1),
        &(-9_i128).to_be_bytes(),
    ]
    .concat()
}

#[test]
fn the_stored_form_is_pinned_byte_for_byte() {
    // The next node, then the next hyperedge.
    let cursors = [9_u64.to_be_bytes(), 4_u64.to_be_bytes()].concat();
    assert_eq!(state().stored_bytes(), [pinned(), cursors].concat());
}

/// A world that no rule took anything out of keeps the bytes it had before rules could.
#[test]
fn a_state_with_no_cursors_ends_with_its_values() {
    let mut rows = every_section();
    rows.cursors = None;
    let written =
        stable_state::compose_stable_graph_state_from_rows("test/stored", rows).expect("the rows");
    assert_eq!(written.stored_bytes(), pinned());
    assert_eq!(StableGraphState::decode(&pinned()), Ok(written));
}

/// Nothing is lost: the rows, the scope and the identity read back are the ones written, zeros
/// included.
#[test]
fn a_stored_state_reads_back_whole() {
    let written = state();
    let read = StableGraphState::decode(written.stored_bytes()).expect("the stored state reads");
    assert_eq!(read, written);
    assert_eq!(read.digest(), written.digest());
    assert_eq!(read.identity_bytes(), written.identity_bytes());
    assert_eq!(read.rows().node_f64().len(), 3);
    assert_eq!(read.rows().membership_f64()[1].3, 0);
}

#[test]
fn a_state_with_one_node_and_nothing_else_reads_back() {
    let mut rows = every_section();
    rows.nodes.truncate(1);
    rows.node_f64.clear();
    rows.edges.clear();
    rows.hyperedges.clear();
    rows.edge_f64.clear();
    rows.node_currency.clear();
    rows.hyperedge_f64.clear();
    rows.membership_f64.clear();
    rows.membership_currency.clear();
    let written =
        stable_state::compose_stable_graph_state_from_rows("test/stored", rows).expect("one node");
    assert_eq!(
        StableGraphState::decode(written.stored_bytes()),
        Ok(written.clone())
    );
}

/// Changing any one value, name or link changes the stored bytes and the identity.
#[test]
fn a_changed_row_changes_the_stored_bytes_and_the_identity() {
    let base = state();
    let changes: [Change; 7] = [
        |rows| rows.nodes[1].1 = text("site"),
        |rows| rows.node_f64[1].2 = 1.0_f64.to_bits(),
        |rows| rows.edges[0].2 = text("clerks"),
        |rows| rows.hyperedges[0].2.push(text("cooks")),
        |rows| rows.node_currency[0].2 += 1,
        |rows| rows.membership_f64[0].2 = text("market/part"),
        |rows| rows.membership_currency[0].3 = 0,
    ];
    for (place, change) in changes.into_iter().enumerate() {
        let mut rows = every_section();
        change(&mut rows);
        if place == 2 {
            rows.edge_f64[0].2 = text("clerks");
        }
        let altered = stable_state::compose_stable_graph_state_from_rows("test/stored", rows)
            .expect("the rows compose");
        assert_ne!(
            altered.stored_bytes(),
            base.stored_bytes(),
            "change {place}"
        );
        assert_ne!(altered.digest(), base.digest(), "change {place}");
    }
}

/// A row that names an owner the state does not hold has no place to point at.
#[test]
fn a_row_with_no_owner_is_refused() {
    let changes: [(Change, &str); 5] = [
        (
            |rows| rows.node_f64[0].0 = text("ghosts"),
            "stored graph owner",
        ),
        (
            |rows| rows.node_currency[0].0 = text("zebras"),
            "stored graph owner",
        ),
        (
            |rows| rows.edge_f64[0].1 = text("shop"),
            "stored graph owner",
        ),
        (|rows| rows.edges[0].1 = text("ghosts"), "stored graph node"),
        (
            |rows| rows.hyperedge_f64[0].0 = text("market-b"),
            "stored graph owner",
        ),
    ];
    for (change, field) in changes {
        let mut rows = every_section();
        change(&mut rows);
        assert_eq!(
            stable_state::compose_stable_graph_state_from_rows("test/stored", rows),
            Err(StableIdentityError::CanonicalBytes { field })
        );
    }
}

/// Every cut, every extra byte and every changed byte is refused, or reads as another state whose
/// own stored bytes are those bytes. None reads as the state that was written.
#[test]
fn altered_bytes_never_read_as_the_state_that_was_written() {
    let written = state();
    let bytes = written.stored_bytes();
    // The one cut that reads takes both cursors off, and leaves the state that never had them.
    let whole_without_cursors = bytes.len() - 16;
    for cut in 0..bytes.len() {
        let read = StableGraphState::decode(&bytes[..cut]);
        assert_eq!(read.is_ok(), cut == whole_without_cursors, "cut {cut}");
        assert_ne!(read, Ok(written.clone()), "cut {cut}");
    }
    let mut longer = bytes.to_vec();
    longer.push(0);
    assert_eq!(
        StableGraphState::decode(&longer),
        Err(StableIdentityError::CanonicalBytes {
            field: "stored graph trailing bytes"
        })
    );
    for at in 0..bytes.len() {
        for flip in [0x01, 0x80] {
            let mut changed = bytes.to_vec();
            changed[at] ^= flip;
            if let Ok(read) = StableGraphState::decode(&changed) {
                assert_eq!(read.stored_bytes(), changed, "byte {at}");
                assert_ne!(read, written, "byte {at}");
            }
        }
    }
}

#[test]
fn another_domain_version_or_order_is_refused() {
    let written = state();
    let bytes = written.stored_bytes();
    let refused = |bytes: &[u8]| StableGraphState::decode(bytes).expect_err("refused");
    let field = |field| StableIdentityError::CanonicalBytes { field };
    // The identity's own bytes are not a stored form.
    let identity = written.identity_bytes().expect("the identity");
    assert_eq!(refused(&identity), field("stored graph domain"));
    let mut version = bytes.to_vec();
    version[31] = 2;
    assert_eq!(refused(&version), field("stored graph layout version"));
    // The two values of one field, the other way round.
    let mut order = bytes.to_vec();
    let clerks = [&number(0)[..], &0.5_f64.to_bits().to_be_bytes()].concat();
    let shop = [&number(1)[..], &0_u64.to_be_bytes()].concat();
    let pair = [clerks.clone(), shop.clone()].concat();
    let at = order
        .windows(pair.len())
        .position(|window| window == pair)
        .expect("the two shares stand together");
    order[at..at + pair.len()].copy_from_slice(&[shop, clerks].concat());
    assert_eq!(refused(&order), field("stored graph canonical order"));
}
