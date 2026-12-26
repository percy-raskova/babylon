//! The table comes from #1471 b414cd60, [street.record] only. Its original
//! group percentages are an independent comparison with the ADR480 ledger.

use super::super::{NationPolicyError, WayneNationPolicy, GROUPS};
use super::WayneRecordPolicy;
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use crate::national_household_allocation::HouseholdBudgetKey;
use babylon_kernel::content_digest;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::ResidentAges;
use babylon_practice_contract::WayneNationCounts;
use serde::Deserialize;
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Deserialize)]
struct Street {
    record: WayneRecordPolicy,
}
#[derive(Deserialize)]
struct Fixture {
    street: Street,
}
#[derive(Deserialize)]
struct NationFixture {
    nations: WayneNationPolicy,
}

const TABLE: &str = include_str!("nations_records.toml");

fn records() -> WayneRecordPolicy {
    toml::from_str::<Fixture>(TABLE)
        .expect("ADR495")
        .street
        .record
}

#[test]
fn a_missing_source_or_inconsistent_rate_is_refused() {
    for (sound, broken) in [
        ("black_bps = 2342", "black_bps = 10001"),
        ("other_bps = 592", "other_bps = 10001"),
        ("earning-owner = 1466", "earning-owner = 10001"),
        ("earning-owner = 1466", "typo = 1466"),
        ("source = \"Observed", "bad_source = \"Observed"),
    ] {
        assert!(
            toml::from_str::<Fixture>(&TABLE.replace(sound, broken)).is_err(),
            "{sound}"
        );
    }
    for key in ["source", "black_share_source"] {
        let line = TABLE
            .lines()
            .find(|row| row.starts_with(key))
            .expect("source");
        let broken = TABLE.replace(line, &format!("{key} = '  '"));
        assert!(toml::from_str::<Fixture>(&broken).is_err(), "{key}");
    }
}

#[test]
fn age_bands_and_shared_memberships_count_once() {
    let policy = records();
    let mut counts = WayneNationCounts {
        settler: 0,
        black: 4000,
        chicano: 0,
        indigenous: 0,
        arab: 0,
        migrants: 2000,
        unnamed: 5000,
        migrants_also_black: 1000,
    };
    let ages = ResidentAges {
        under_16: 1500,
        age_16_17: 500,
        age_18_64: 7000,
        age_65_plus: 1000,
    };
    let group = policy.estimate(counts, ages).expect("valid group");
    assert_eq!(
        (group.adults, group.rate_bps, group.records),
        (8000, 1292, 1033)
    );
    assert_eq!(
        policy.estimate(counts, ResidentAges::default()),
        Err(NationPolicyError::Population)
    );
    counts.migrants_also_black = 2001;
    assert!(matches!(
        policy.estimate(counts, ages),
        Err(NationPolicyError::Count(_))
    ));
}

#[test]
fn rounding_uses_the_exact_fraction_before_flooring_adults() {
    let policy = records();
    let empty = WayneNationCounts {
        settler: 0,
        black: 0,
        chicano: 0,
        indigenous: 0,
        arab: 0,
        migrants: 0,
        unnamed: 0,
        migrants_also_black: 0,
    };
    // One of four hundred residents. The exact weighted rate is 596.375 bps.
    let counts = WayneNationCounts {
        black: 1,
        unnamed: 399,
        ..empty
    };
    let ages = ResidentAges {
        age_18_64: 400,
        ..ResidentAges::default()
    };
    assert_eq!(policy.estimate(counts, ages).expect("rate").rate_bps, 596);
    let counts = WayneNationCounts {
        black: 1,
        unnamed: 99,
        ..empty
    };
    let ages = ResidentAges {
        age_18_64: 100,
        ..ResidentAges::default()
    };
    let row = policy.estimate(counts, ages).expect("tie");
    assert_eq!((row.rate_bps, row.records), (610, 6));
    let counts = WayneNationCounts {
        black: u64::MAX,
        ..empty
    };
    let ages = ResidentAges {
        age_65_plus: u64::MAX,
        ..ResidentAges::default()
    };
    let group = policy.estimate(counts, ages).expect("wide products");
    assert_eq!(
        u128::from(group.records),
        u128::from(u64::MAX) * 2342 / 10_000
    );
}

#[derive(Deserialize)]
struct Historical {
    street: Original,
}

#[derive(Deserialize)]
struct Original {
    record: Shares,
}

#[derive(Deserialize)]
struct Shares {
    black_share_bps: BTreeMap<HouseholdBudgetKey, u64>,
}

#[test]
#[ignore = "capture the national campaign and verify opening estimates"]
fn national_street_record_opening() {
    let old = toml::from_str::<Historical>(TABLE)
        .expect("source")
        .street
        .record
        .black_share_bps;
    let policy = toml::from_str::<NationFixture>(include_str!("nations_wayne.toml"))
        .expect("Wayne")
        .nations;
    let game = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("national capture")
    .create_foundation(
        ReplaySessionId::try_from("adjusted/national-street").expect("session"),
        ReplaySeed::new(319),
    )
    .expect("foundation");
    let frame = game.initial_register();
    let before = content_digest::sha256_of(frame.canonical_bytes());
    let classes = frame.class_hours().expect("class ledger").clone();
    let catalog = game
        .graph_foundation()
        .content_bundle()
        .economic_catalog()
        .expect("catalog");
    let ledger = policy.capture(catalog).expect("budget identities");
    let reading = records().opening(&game, &policy).expect("opening");
    assert_eq!(reading.len(), GROUPS.len());
    let (mut residents, mut adults, mut excluded, mut total) = (0, 0, 0, 0);
    for (&principal, group) in ledger.groups() {
        let persons = group.counts.persons().expect("unique");
        let Some(row) = reading.get(&principal) else {
            excluded += persons;
            continue;
        };
        let key = catalog
            .national_household_budget(principal)
            .expect("budget");
        let share = old[&key];
        let rate = (share * 2342 + (10_000 - share) * 592 + 5000) / 10_000;
        assert_eq!(row.rate_bps, rate);
        assert_eq!(row.records, row.adults * rate / 10_000);
        residents += persons;
        adults += row.adults;
        total += row.records;
        eprintln!("ADR495 {} persons={persons} {row:?}", key.label());
    }
    assert_eq!((residents, excluded), (1_772_245, 14));
    assert!((130_000..200_000).contains(&total));
    let delta = i128::from(total) - 163_106;
    eprintln!("ADR495 street={residents} outside={excluded} adults={adults} records={total} historical_delta={delta:+}");
    assert_eq!(before, content_digest::sha256_of(frame.canonical_bytes()));
    let live = game.into_session().expect("game");
    assert_eq!(live.material().class_hours(), Some(&classes));
    assert_eq!(
        before,
        content_digest::sha256_of(live.material().canonical_bytes())
    );
}
