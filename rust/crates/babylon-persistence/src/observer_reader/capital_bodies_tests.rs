//! The decoding of the capital bodies: exact amounts, rates in parts per million, and refusals.
use super::{CapitalRates, StoredCapital};
use crate::observer_reader::ObserverEconomyError;
use std::collections::BTreeMap;

const BODIES: [&str; 4] = ["world", "country", "abroad", "county-26163"];

/// One body after `periods` periods: 1,000 hours worked, 600 paid, 1,000 advanced.
fn body(periods: f64) -> BTreeMap<String, u64> {
    let mut fields: BTreeMap<String, f64> = [
        ("hours-worked", 1_000.0),
        ("hours-used", 300.0),
        ("hours-paid", 600.0),
        ("hours-advanced", 1_000.0),
        ("hours-attended", 1_600.0),
        ("hours-replaced", 330.0),
        ("people", 10.0),
        ("workplaces", 4.0),
        ("workplaces-mechanized", 2.0),
        ("jobs-replaced", 2.0625),
        ("jobs-replaced-before", 1.5),
        ("periods-read", periods),
    ]
    .map(|(field, value)| (field.to_owned(), value))
    .into();
    for (suffix, profit) in [("", 0.25), ("-before", -0.125), ("-first", 0.5)] {
        fields.insert(format!("profit-rate{suffix}"), profit);
        fields.insert(format!("composition{suffix}"), 1_000.0 / 600.0);
        fields.insert(format!("exploitation{suffix}"), 400.0 / 600.0);
    }
    fields
        .into_iter()
        .map(|(field, value)| (field, value.to_bits()))
        .collect()
}

fn stored(periods: f64) -> StoredCapital {
    BODIES
        .map(|name| (name.to_owned(), body(periods)))
        .into_iter()
        .collect()
}

#[test]
fn each_body_reads_its_hours_exactly_and_its_rates_in_parts_per_million() {
    let reading = super::read(&stored(3.0))
        .expect("the stored bodies decode")
        .expect("the period holds the bodies");
    let world = reading.world;
    assert_eq!(world.hours_worked, 1_000);
    assert_eq!(world.hours_replaced, 330);
    assert_eq!(world.workplaces_mechanized, 2);
    assert_eq!(world.jobs_replaced, 2);
    assert!(world.has_rate());
    let rates = |profit_ppm| CapitalRates {
        profit_ppm,
        composition_ppm: 1_666_667,
        exploitation_ppm: 666_667,
    };
    assert_eq!(world.now, rates(250_000));
    assert_eq!(world.before, Some((rates(-125_000), 2)));
    assert_eq!(world.first, rates(500_000));
    assert_eq!(reading.home_county, world);
}

#[test]
fn the_first_period_has_none_before_it() {
    let reading = super::read(&stored(1.0))
        .expect("the stored bodies decode")
        .expect("the period holds the bodies");
    assert_eq!(reading.country.before, None);
}

#[test]
fn a_period_kept_before_the_bodies_has_no_reading() {
    assert_eq!(super::read(&StoredCapital::new()), Ok(None));
}

#[test]
fn a_missing_body_a_missing_field_and_a_value_of_another_shape_refuse() {
    let mut missing = stored(2.0);
    missing.remove("abroad");
    assert_eq!(
        super::read(&missing),
        Err(ObserverEconomyError::InvalidProjection)
    );
    for (field, value) in [
        ("hours-worked", Some(0.5)),
        ("hours-paid", Some(-1.0)),
        ("profit-rate", Some(f64::NAN)),
        ("composition", Some(1.0e10)),
        ("jobs-replaced", Some(-3.0)),
        ("people", None),
    ] {
        let mut stored = stored(2.0);
        let world = stored
            .get_mut("world")
            .expect("the fixture holds the world");
        match value {
            Some(value) => world.insert(field.to_owned(), value.to_bits()),
            None => world.remove(field),
        };
        assert_eq!(
            super::read(&stored),
            Err(ObserverEconomyError::InvalidProjection),
            "{field}"
        );
    }
}
