//! Labor scopes come from the admitted economic opening, including campaigns without cash postings.
use super::labor_facts::LaborFacts;
use super::JournalFounding;
use crate::economic_content::EconomicContentAdmission;
use crate::michigan_content::MichiganContentPreset;
use crate::michigan_material::MichiganDeliveryPreset;
use crate::recorded_labor::{
    LaborBasis, LaborDisposition, LaborEdge, LaborId, LaborNode, LaborReceiptFamily, ReceiptRef,
    RecordedAsset, RecordedAssetIdentity, RecordedLaborPeriod,
};
use crate::test_support;
use babylon_practice_contract::{OrganizerMemberHours, OrganizerPrisonHours, OrganizerStrikeTerms};
use std::collections::BTreeSet;

#[test]
fn actual_site_geography_and_unlocated_freight_have_distinct_sql_nodes() {
    let built = MichiganContentPreset::new_campaign(MichiganDeliveryPreset::Standard)
        .create_foundation(&test_support::catalog())
        .expect("captured small campaign");
    let foundation =
        EconomicContentAdmission::from_foundation(built).expect("validated economic opening");
    let first = &foundation.view().opening.sites[0];
    let dest = &foundation.view().opening.sites[1];
    let output = &foundation.material_catalog().process_outputs[0];
    let site = LaborId(first.site_id.as_bytes());
    let good = LaborId(output.good_id.as_bytes());
    let unit = LaborId(output.unit_id.as_bytes());
    // Use the same ID bytes in two namespaces. Only the site has a captured operating location.
    let storage = LaborNode::SiteStock { site, good, unit };
    let transit = LaborNode::Freight { lot: site };
    let report = RecordedLaborPeriod {
        period: 1,
        opening_recorded_micro_hours: 0,
        closing_recorded_micro_hours: 0,
        released_micro_hours: 0,
        direct_micro_hours: 0,
        attendance: vec![],
        household_time: vec![],
        opening_positions: vec![],
        closing_positions: vec![],
        edges: vec![LaborEdge {
            source: storage,
            destination: transit,
            quantity: u64::MAX,
            basis: LaborBasis {
                recorded_micro_hours: u128::MAX,
                unknown_opening: true,
            },
            receipt: ReceiptRef {
                family: LaborReceiptFamily::Dispatches,
                ordinal: 2,
            },
        }],
        assets: vec![RecordedAsset {
            node: transit,
            identity: RecordedAssetIdentity::CommercialFreight {
                source_site: site,
                destination_site: LaborId(dest.site_id.as_bytes()),
                order: LaborId([1; 32]),
                route: LaborId([2; 32]),
                good,
                unit,
            },
        }],
    };
    let mut facts = JournalFounding::of(&foundation)
        .and_then(|founding| LaborFacts::from_report(&founding, &report))
        .expect("normalized scope");
    assert_eq!(facts.nodes.len(), 2);
    let movement = &facts.movements[0];
    let source = &facts.nodes[usize::try_from(movement.source_node).expect("site ordinal")];
    let freight = &facts.nodes[usize::try_from(movement.destination_node).expect("lot ordinal")];
    assert_eq!(source.scope_kind, Some("site_cash"));
    assert_eq!(
        source.location_key.as_deref(),
        Some(first.location.to_string().as_str())
    );
    assert_eq!(
        source.industry_key.as_deref(),
        Some(first.function.source_key())
    );
    assert_eq!(freight.entity_id, source.entity_id);
    assert_eq!(freight.origin_id, Some(site));
    assert!(freight.location_key.is_none() && freight.scope_id.is_none());
    let wire = serde_json::to_value(movement).expect("wire");
    assert_eq!(
        wire["quantity"].as_str(),
        Some(u64::MAX.to_string().as_str())
    );
    assert_eq!(
        wire["recorded_micro_hours"].as_str(),
        Some(u128::MAX.to_string().as_str())
    );
    let digest = facts.fingerprint().expect("source digest");
    facts.movements[0].unknown_opening = false;
    assert_ne!(digest, facts.fingerprint().expect("changed provenance"));
}

/// A movement's receipt family reaches the database by its name, and the comparison reads its serialized form.
#[test]
fn a_receipt_family_is_stored_under_its_serialized_name() {
    for family in LaborReceiptFamily::ALL {
        assert_eq!(
            serde_json::to_value(family).expect("a family serializes"),
            family.name()
        );
    }
}

/// The words in quotes between `from` and the first `to` after it.
fn admitted(from: &str, to: &str) -> BTreeSet<&'static str> {
    let schema = include_str!("../../migrations/current_schema.sql");
    let at = schema.find(from).expect("the check stands") + from.len();
    let end = at + schema[at..].find(to).expect("the check ends");
    schema[at..end].split('\'').skip(1).step_by(2).collect()
}

/// The names the save gives a node's kind, and whether it stands for a good and for a unit. A new kind of node has no
/// answer here until it gets one, and then the lists of the save have to name it.
const fn stored(node: LaborNode) -> (&'static [&'static str], bool, bool) {
    match node {
        LaborNode::SiteStock { .. } => (&["site_stock"], true, true),
        LaborNode::HouseholdStock { .. } => (&["household_stock"], true, true),
        LaborNode::Freight { .. } => (&["commercial_freight", "aid_freight"], true, true),
        LaborNode::Equipment { .. } => (&["equipment"], true, true),
        LaborNode::Installation { .. } => (&["installation"], true, true),
        LaborNode::CommonLand { .. } => (&["common_land"], true, true),
        LaborNode::Work { .. } => (&["work"], false, true),
        LaborNode::HouseholdWork { .. } => (&["household_work"], false, true),
        LaborNode::Process { .. } => (&["process"], false, false),
        LaborNode::Maintenance { .. } => (&["maintenance"], false, false),
        LaborNode::Sink { .. } => (&["sink"], false, false),
    }
}

/// The save admits every kind of node, every family of receipts and every end that the labor record can name. The
/// members' work at care and on common land was in none of its lists: after a period with such work the market and the
/// full view waited for a record that the save had refused.
#[test]
fn the_save_admits_every_name_of_the_labor_record() {
    let id = LaborId([1; 32]);
    let (site, household, good, unit) = (id, id, id, id);
    let nodes = [
        LaborNode::SiteStock { site, good, unit },
        LaborNode::HouseholdStock {
            household,
            good,
            unit,
        },
        LaborNode::Freight { lot: id },
        LaborNode::Equipment { cohort: id },
        LaborNode::Installation { installation: id },
        LaborNode::CommonLand { good, unit },
        LaborNode::Work { site, unit },
        LaborNode::HouseholdWork { household, unit },
        LaborNode::Process { process: id },
        LaborNode::Maintenance { process: id },
        LaborNode::Sink {
            purpose: LaborDisposition::StoresNothing,
        },
    ];
    let named = |keep: fn(bool, bool) -> bool| -> BTreeSet<&str> {
        let kept = nodes.iter().map(|node| stored(*node));
        kept.filter(|(_, good, unit)| keep(*good, *unit))
            .flat_map(|(names, ..)| names.iter().copied())
            .collect()
    };
    assert_eq!(
        admitted(
            "(octet_length(descriptor_sha256)=32),\n    kind text NOT NULL CHECK(kind IN (",
            "))"
        ),
        named(|_, _| true)
    );
    assert_eq!(
        admitted(
            "BETWEEN -90 AND 90)))),\n    CHECK((kind IN (",
            "))=(product_key IS NOT NULL)"
        ),
        named(|_, unit| unit)
    );
    assert_eq!(
        admitted(
            "NOT IN ('site_cash','household_cash'))\n           OR ((d.kind IN (",
            "))<>(d.good_id IS NOT NULL)"
        ),
        named(|good, _| good)
    );
    assert_eq!(
        admitted("r.receipt_family IN (", ")"),
        LaborReceiptFamily::ALL.map(LaborReceiptFamily::name).into()
    );
    let all: Vec<_> = LaborDisposition::ALL
        .iter()
        .map(|end| serde_json::to_value(end).expect("an end has a name"))
        .collect();
    assert_eq!(
        admitted("purpose text CHECK(purpose IN (", "))"),
        all.iter()
            .map(|end| end.as_str().expect("a word"))
            .collect()
    );
}

/// Where the record of labor keeps the hours of members sent `to`: the node they stand in and the receipts they come
/// by. Hours that make nothing people use are in no such record. A new way to send the members has no answer here until
/// it gets one.
const fn recorded(to: OrganizerMemberHours) -> Option<(&'static str, LaborReceiptFamily)> {
    match to {
        OrganizerMemberHours::Care | OrganizerMemberHours::CommonLand => {
            Some(("common_land", LaborReceiptFamily::CommonHarvests))
        }
        OrganizerMemberHours::Doors
        | OrganizerMemberHours::Workplaces
        | OrganizerMemberHours::Strike(_) => None,
    }
}

/// As [`recorded`], for the members who go to a prison.
const fn recorded_at_a_prison(
    to: OrganizerPrisonHours,
) -> Option<(&'static str, LaborReceiptFamily)> {
    match to {
        OrganizerPrisonHours::Study | OrganizerPrisonHours::Families => None,
    }
}

/// Wherever the members' hours go, the save admits what the record of labor says of them.
#[test]
fn the_save_admits_every_kind_of_hours_a_member_gives() {
    let place = OrganizerStrikeTerms {
        site_id: [1; 32],
        unit_id: [2; 32],
    };
    let nodes = admitted(
        "(octet_length(descriptor_sha256)=32),\n    kind text NOT NULL CHECK(kind IN (",
        "))",
    );
    let receipts = admitted("r.receipt_family IN (", ")");
    let ways = [
        OrganizerMemberHours::Care,
        OrganizerMemberHours::CommonLand,
        OrganizerMemberHours::Doors,
        OrganizerMemberHours::Workplaces,
        OrganizerMemberHours::Strike(place),
    ]
    .map(recorded)
    .into_iter()
    .chain([OrganizerPrisonHours::Study, OrganizerPrisonHours::Families].map(recorded_at_a_prison));
    for (node, family) in ways.flatten() {
        assert!(nodes.contains(node), "{node}");
        assert!(receipts.contains(family.name()), "{family:?}");
    }
}
