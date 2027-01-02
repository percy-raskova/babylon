use super::{NationPolicyError, WayneNationLedger, WayneNationPolicy, GROUPS};
use crate::economic_catalog::{EconomicHouseholdSeed, HouseholdTemplateId};
use crate::national_household_allocation::HouseholdBudgetKey;
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    FinalDemandPrincipalId, HouseholdKind, HouseholdLifecycleReceipt, ResidentAges,
};
use std::collections::BTreeMap;
use std::fmt::Write;

// Distinct shares and reversed row order make positional joins visible.
fn table() -> String {
    let mut text = String::from(
        "evidence_class = 'Designed'\ncounty = '26163'\nstep_bps = 1000\ngroups_source = 'groups'\n",
    );
    for (key, bps) in [
        ("migrants", 2_000),
        ("arab", 500),
        ("indigenous", 100),
        ("chicano", 400),
        ("black", 4_000),
        ("settler", 3_000),
    ] {
        let settler = key == "settler";
        let overlap = if key == "migrants" { 5_000 } else { 0 };
        writeln!(text, "[[nation]]\nkey = '{key}'\nsource = 'source'\nsettler = {settler}\noppressed = {}\nalso_counted_bps = {overlap}\n[nation.persons_bps]", !settler)
            .expect("table");
        for group in GROUPS {
            writeln!(text, "{} = {bps}", group.label()).expect("group");
        }
    }
    text
}

type Keys = BTreeMap<FinalDemandPrincipalId, HouseholdBudgetKey>;

fn households() -> (Vec<EconomicHouseholdSeed>, Keys) {
    let mut keys = BTreeMap::new();
    let mut households = Vec::new();
    for (group, id) in GROUPS.into_iter().zip(1_u8..) {
        let principal_id = FinalDemandPrincipalId::from_bytes([id; 32]);
        keys.insert(principal_id, group);
        households.push(EconomicHouseholdSeed {
            kind: if group.collective() {
                HouseholdKind::CollectiveResidence
            } else {
                HouseholdKind::Ordinary
            },
            principal_id,
            subject: StableElementKey::Node {
                scenario: "test/wayne".into(),
                local_name: format!("group-{id}"),
            },
            location: "county:26163".parse().expect("Wayne"),
            persons: 100,
            households: u64::from(!group.collective()),
            template: HouseholdTemplateId(1),
            opening_stock: vec![],
            opening_cash: Currency::from_micro_units(0),
        });
    }
    (households, keys)
}

#[test]
fn the_opening_preserves_separate_principals_and_counts_only_wayne() {
    let input = table().replacen("earning-owner = 2000", "earning-owner = 1000", 1);
    let policy: WayneNationPolicy = toml::from_str(&input).expect("standalone selection");
    assert_eq!(policy.step_bps(), 1_000);
    let (mut households, mut keys) = households();
    let mut child = households[0].clone();
    child.principal_id = FinalDemandPrincipalId::from_bytes([9; 32]);
    child.subject = StableElementKey::Node {
        scenario: "test/wayne".into(),
        local_name: "child".into(),
    };
    child.persons = 4;
    keys.insert(child.principal_id, GROUPS[0]);
    households[0].persons -= 4;
    households.push(child.clone());
    let mut elsewhere = child.clone();
    elsewhere.principal_id = FinalDemandPrincipalId::from_bytes([10; 32]);
    elsewhere.location = "county:26125".parse().expect("Oakland");
    households.push(elsewhere.clone());
    let result = policy.bind(&households, &keys).expect("all groups");
    assert_eq!(result.len(), 7);
    assert_eq!(result[&child.principal_id].black, 2);
    assert!(!result.contains_key(&elsewhere.principal_id));
    let ordinary = result[&households[1].principal_id];
    assert_eq!(
        (
            ordinary.settler,
            ordinary.black,
            ordinary.chicano,
            ordinary.indigenous,
            ordinary.arab
        ),
        (30, 40, 4, 1, 5)
    );
    assert_eq!(
        (
            ordinary.migrants,
            ordinary.migrants_also_black,
            ordinary.unnamed
        ),
        (20, 10, 10)
    );
    let owner = result[&households[3].principal_id];
    assert_eq!(
        (owner.migrants, owner.migrants_also_black, owner.unnamed),
        (10, 5, 15)
    );
    households.reverse();
    assert_eq!(policy.bind(&households, &keys), Ok(result));
}

#[test]
fn the_table_refuses_unknown_missing_duplicate_and_misclassified_memberships() {
    for (valid, invalid) in [
        ("26163", "26125"),
        ("Designed", "Observed"),
        ("groups_source = 'groups'", "groups_source = ' '"),
        ("source = 'source'", "source = ''"),
        ("step_bps = 1000", "step_bps = 0"),
        ("step_bps = 1000", "step_bps = 10001"),
        ("'chicano'", "'black'"),
        ("'arab'", "'unnamed'"),
        ("'migrants'", "'outside'"),
        ("settler = false", "settler = true"),
        ("oppressed = true", "oppressed = false"),
        ("also_counted_bps = 0", "also_counted_bps = 5"),
        ("also_counted_bps = 5000", "also_counted_bps = 10000"),
        ("earning-owner = 2000", "earning-owner = 10001"),
        ("earning-owner = 2000", "earning-owner = 5000"),
        ("earning-owner = 4000", "earning-owner = 200"),
        ("earning-owner = 2000", "pooled-external = 2000"),
        ("earning-owner = 2000", ""),
        (
            "earning-owner = 2000",
            "earning-owner = 2000\nearning-owner = 2000",
        ),
        ("[[nation]]", "unknown = 1\n[[nation]]"),
    ] {
        let raw = table();
        assert!(raw.contains(valid));
        assert!(
            toml::from_str::<WayneNationPolicy>(&raw.replacen(valid, invalid, 1)).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn a_partial_or_inconsistent_opening_yields_no_map() {
    let policy: WayneNationPolicy = toml::from_str(&table()).expect("standalone selection");
    let (mut rows, mut keys) = households();
    assert_eq!(
        policy.bind(&rows[1..], &keys),
        Err(NationPolicyError::Budget)
    );
    let principal = rows[0].principal_id;
    keys.remove(&principal);
    assert_eq!(policy.bind(&rows, &keys), Err(NationPolicyError::Principal));
    keys.insert(principal, HouseholdBudgetKey::EarningNonowner);
    assert_eq!(policy.bind(&rows, &keys), Err(NationPolicyError::Budget));
    keys.insert(principal, GROUPS[0]);
    rows[0].households = 0;
    assert_eq!(
        policy.bind(&rows, &keys),
        Err(NationPolicyError::Population)
    );
    rows[0].households = 1;
    rows[0].kind = HouseholdKind::CollectiveResidence;
    assert_eq!(
        policy.bind(&rows, &keys),
        Err(NationPolicyError::Population)
    );
    rows[0].kind = HouseholdKind::Ordinary;
    rows.push(rows[0].clone());
    assert_eq!(policy.bind(&rows, &keys), Err(NationPolicyError::Principal));
}

fn births() -> (WayneNationLedger, Vec<HouseholdLifecycleReceipt>) {
    let policy: WayneNationPolicy = toml::from_str(&table()).expect("table");
    let (rows, keys) = households();
    assert_eq!(
        policy.seed(&rows, |_| None),
        Err(NationPolicyError::Principal)
    );
    let ledger = policy
        .seed(&rows, |id| keys.get(&id).copied())
        .expect("opening");
    let receipts = rows
        .into_iter()
        .map(|row| HouseholdLifecycleReceipt {
            principal_id: row.principal_id,
            period: 1,
            opening: ResidentAges {
                age_18_64: 100,
                ..ResidentAges::default()
            },
            closing: ResidentAges {
                under_16: 3,
                age_18_64: 99,
                ..ResidentAges::default()
            },
            births: 3,
            deaths: ResidentAges {
                age_18_64: 1,
                ..ResidentAges::default()
            },
            reached_16: 0,
            reached_18: 0,
            reached_65: 0,
            from_jail: 0,
            workforce_left: 0,
            workforce_joined: 0,
            opening_households: row.households,
            closing_households: row.households,
        })
        .collect();
    (ledger, receipts)
}

#[test]
fn two_closes_keep_ages_and_collective_residence_balanced() {
    let (opening, mut flow) = births();
    let first = opening.advance(1, &flow).expect("births");
    let mut oakland = flow[0].clone();
    oakland.principal_id = FinalDemandPrincipalId::from_bytes([99; 32]);
    flow.push(oakland);
    flow.reverse();
    assert_eq!(opening.advance(1, &flow), Ok(first.clone()));
    for receipt in &mut flow {
        receipt.period = 2;
        receipt.opening = receipt.closing;
        receipt.closing.age_18_64 -= 2;
        receipt.births = 0;
        receipt.deaths.age_18_64 = 2;
    }
    let second = first.advance(2, &flow).expect("deaths");
    assert_eq!(second.completed(), 2);
    assert_eq!(second.groups().len(), 6);
    for (id, group) in second.groups() {
        assert_eq!(group.counts.persons(), Ok(100));
        assert_eq!(group.households, opening.groups()[id].households);
        assert_eq!(group.ages.expect("closing").under_16, 3);
    }
    let changed = &mut flow[1];
    changed.opening.age_18_64 -= 1;
    changed.closing.age_18_64 -= 1;
    changed.opening.age_65_plus += 1;
    changed.closing.age_65_plus += 1;
    changed.validate().expect("balanced but wrong ages");
    assert_eq!(first.advance(2, &flow), Err(NationPolicyError::Population));
}

#[test]
fn gaps_repeats_and_corrupt_flows_leave_the_last_close_intact() {
    use NationPolicyError::{Period, Population, Principal, Receipt};
    let (opening, mut flow) = births();
    let first = opening.advance(1, &flow).expect("births");
    assert_eq!(opening.advance(2, &flow), Err(Period));
    assert_eq!(first.advance(1, &flow), Err(Period));
    assert_eq!(opening.advance(1, &flow[1..]), Err(Principal));
    flow.push(flow[0].clone());
    assert_eq!(opening.advance(1, &flow), Err(Principal));
    flow.pop();
    let original = flow[0].clone();
    flow[0].period = 2;
    assert_eq!(opening.advance(1, &flow), Err(Period));
    flow[0].period = 1;
    flow[0].births = 0;
    assert_eq!(opening.advance(1, &flow), Err(Receipt));
    flow[0] = original.clone();
    flow[0].opening_households = 2;
    flow[0].closing_households = 2;
    assert_eq!(opening.advance(1, &flow), Err(Population));
    flow[0] = original.clone();
    flow[0].opening.age_18_64 += 1;
    flow[0].closing.age_18_64 += 1;
    assert_eq!(opening.advance(1, &flow), Err(Population));
    flow[0] = original;
    assert_eq!(opening.advance(1, &flow), Ok(first));
}
