use super::{RentHours, RentMarker, RentSample, RentScope};
use crate::identity::CampaignId;
use crate::observer_reader::{ObserverEconomyError, ObserverVisibility};
use babylon_graph::stable_state::{StableGraphNodeF64Row, StableGraphNodeRow};
use babylon_kernel::geography::CountyGeoid;
use babylon_tick::leaning::Part;
use uuid::Uuid;

fn wayne() -> CountyGeoid {
    CountyGeoid::try_from("26163").expect("Wayne")
}

fn marker(period: u64) -> RentMarker {
    let tag = u8::try_from(period).expect("a short test campaign");
    RentMarker {
        scope: RentScope {
            campaign: CampaignId::from_uuid(Uuid::from_u128(21)),
            county: wayne(),
            foundation: [5; 32],
        },
        period,
        tick_hash: [tag; 32],
        envelope: [255 - tag; 32],
    }
}

fn readings(through: u64, transfer: impl Fn(u64) -> u64) -> (Vec<RentMarker>, Vec<RentSample>) {
    let markers: Vec<_> = super::periods(through).into_iter().map(marker).collect();
    let samples = markers
        .iter()
        .map(|&marker| {
            let transfer = transfer(marker.period);
            RentSample {
                marker,
                hours: Some(RentHours {
                    given: 10,
                    commanded: 10 + transfer,
                    transfer,
                }),
            }
        })
        .collect();
    (markers, samples)
}

#[test]
fn the_opening_is_the_first_closed_period_and_is_never_counted_twice() {
    assert_eq!(super::periods(0), [] as [u64; 0]);
    assert_eq!(super::periods(1), vec![1]);
    assert_eq!(super::periods(26), (1..=26).collect::<Vec<_>>());
    assert_eq!(super::periods(27), (1..=27).collect::<Vec<_>>());
    let wanted: Vec<_> = std::iter::once(1).chain(27..=52).collect();
    assert_eq!(super::periods(52), wanted);
    assert_eq!(super::periods(u64::MAX).last(), Some(&u64::MAX));
    assert_eq!(super::history(marker(0), &[], &[]), Ok(None));
}

#[test]
fn an_old_high_opening_sets_brightness_only_and_the_best_year_can_straddle_two_calendar_years() {
    let (markers, samples) = readings(52, |period| match period {
        1 => 10_000,
        33..=45 => 10,
        _ => 0,
    });
    let reading = super::history(marker(52), &markers, &samples)
        .expect("valid")
        .expect("read");
    assert_eq!(reading.opening, 10_000);
    assert_eq!(reading.current.transfer, 0);
    assert_eq!(
        reading.loss,
        Some(Part {
            part: 70,
            whole: 130
        })
    );
}

#[test]
fn the_first_year_needs_thirteen_closes_and_a_paid_year_can_fall_to_zero() {
    for (period, loss) in [
        (12, None),
        (13, Some(Part { part: 0, whole: 13 })),
        (
            26,
            Some(Part {
                part: 13,
                whole: 13,
            }),
        ),
    ] {
        let (markers, samples) = readings(period, |t| u64::from(t <= 13));
        let reading = super::history(marker(period), &markers, &samples)
            .expect("valid")
            .expect("read");
        assert_eq!(reading.loss, loss);
    }
}

#[test]
fn an_opening_is_required_even_after_it_leaves_the_window_and_a_recorded_zero_counts() {
    let (markers, mut samples) = readings(52, |_| 0);
    let reading = super::history(marker(52), &markers, &samples)
        .expect("valid")
        .expect("read");
    assert_eq!(reading.opening, 0);
    assert_eq!(reading.loss, Some(Part::NONE));
    for index in [0, 14, 26] {
        let old = samples[index].hours.take();
        assert_eq!(super::history(marker(52), &markers, &samples), Ok(None));
        samples[index].hours = old;
    }
}

#[test]
fn commitments_bind_the_campaign_county_foundation_period_tick_and_envelope() {
    let (markers, mut samples) = readings(28, |_| 1);
    let kept = samples[3].marker;
    let mut replacements = [kept; 6];
    replacements[0].scope.campaign = CampaignId::from_uuid(Uuid::from_u128(22));
    replacements[1].scope.county = CountyGeoid::try_from("26001").expect("Alcona");
    replacements[2].scope.foundation[0] ^= 1;
    replacements[3].period += 1;
    replacements[4].tick_hash[0] ^= 1;
    replacements[5].envelope[0] ^= 1;
    for changed in replacements {
        samples[3].marker = changed;
        assert!(super::history(marker(28), &markers, &samples).is_err());
    }
}

#[test]
fn reject_gaps_reordered_periods_and_changed_view_even_if_a_reading_is_absent() {
    let (mut markers, mut samples) = readings(28, |_| 1);
    samples[0].hours = None;
    assert!(super::history(marker(28), &markers, &samples[1..]).is_err());
    let mut through = marker(28);
    through.tick_hash[1] ^= 1;
    assert!(super::history(through, &markers, &samples).is_err());
    markers.swap(3, 4);
    samples.swap(3, 4);
    assert!(super::history(marker(28), &markers, &samples).is_err());
    markers.remove(4);
    samples.remove(4);
    assert!(super::history(marker(28), &markers, &samples).is_err());
}

fn bodies() -> (Vec<StableGraphNodeRow>, Vec<StableGraphNodeF64Row>) {
    let mut nodes = Vec::new();
    let mut fields = Vec::new();
    for (index, tag) in [
        "proletariat",
        "labour-aristocracy",
        "labour-reserve",
        "lumpen",
        "ownership",
        "public-revenue",
    ]
    .iter()
    .enumerate()
    {
        let name = format!("class-body-26163-{tag}");
        nodes.push((name.clone(), "CLASS_BODY".into()));
        let (given, commanded, rent) = match index {
            0 => (1_000.0, 800.0, 0.0),
            1 => (500.0, 600.0, 100.0),
            4 => (25.0, 0.0, 0.0),
            _ => (0.0, 0.0, 0.0),
        };
        let relation = f64::from(u32::try_from(index).expect("six relations"));
        for (field, value) in [
            ("relation", relation),
            ("county-fips", 26163.0),
            ("hours-given", given),
            ("hours-commanded", commanded),
            ("imperial-rent", rent),
        ] {
            fields.push((name.clone(), format!("class-body/{field}"), value.to_bits()));
        }
    }
    (nodes, fields)
}

#[test]
fn a_shortfall_cannot_cancel_an_award_and_other_counties_do_not_count() {
    let (mut nodes, mut fields) = bodies();
    let other = "class-body-26001-labour-aristocracy";
    nodes.push((other.into(), "CLASS_BODY".into()));
    fields.push((
        other.into(),
        "class-body/imperial-rent".into(),
        99_999.0_f64.to_bits(),
    ));
    fields.reverse();
    nodes.reverse();
    assert_eq!(
        super::county_hours(wayne(), &nodes, &fields),
        Ok(Some(RentHours {
            given: 1_525,
            commanded: 1_400,
            transfer: 100
        }))
    );
}

#[test]
fn a_period_without_the_countys_classes_is_unknown_and_a_partial_body_is_refused() {
    let (nodes, fields) = bodies();
    assert_eq!(super::county_hours(wayne(), &[], &[]), Ok(None));
    assert!(super::county_hours(wayne(), &nodes[1..], &fields).is_err());
    assert!(super::county_hours(wayne(), &nodes, &fields[1..]).is_err());
    let mut damaged = fields.clone();
    damaged.push(fields[2].clone());
    assert!(super::county_hours(wayne(), &nodes, &damaged).is_err());
    for (index, value) in [
        (0, 2.0_f64),
        (1, 26001.0),
        (2, -1.0),
        (3, 0.5),
        (4, f64::NAN),
    ] {
        let mut damaged = fields.clone();
        damaged[index].2 = value.to_bits();
        assert!(super::county_hours(wayne(), &nodes, &damaged).is_err());
    }
}

#[test]
fn an_overflow_wrong_node_type_or_duplicate_refuses_the_whole_observation() {
    let (mut nodes, mut fields) = bodies();
    nodes.push(nodes[0].clone());
    assert!(super::county_hours(wayne(), &nodes, &fields).is_err());
    nodes.pop();
    nodes[0].1 = "SOCIAL_CLASS".into();
    assert!(super::county_hours(wayne(), &nodes, &fields).is_err());
    nodes[0].1 = "CLASS_BODY".into();
    for (_, field, bits) in &mut fields {
        if field == "class-body/hours-given" {
            *bits = 2.0_f64.powi(63).to_bits();
        }
    }
    assert!(super::county_hours(wayne(), &nodes, &fields).is_err());
}

#[test]
fn six_zero_awards_mean_a_measured_zero() {
    let (nodes, mut fields) = bodies();
    for (_, field, bits) in &mut fields {
        if field == "class-body/imperial-rent" || field == "class-body/hours-commanded" {
            *bits = 0;
        }
    }
    let observed = super::county_hours(wayne(), &nodes, &fields)
        .expect("valid")
        .expect("present");
    assert_eq!(
        observed,
        RentHours {
            given: 1_525,
            commanded: 0,
            transfer: 0
        }
    );
}

#[test]
fn history_never_combines_scopes_even_when_the_cache_matches_its_markers() {
    let (mut markers, mut samples) = readings(30, |_| 20);
    markers[0].scope.county = CountyGeoid::try_from("26001").expect("Alcona");
    samples[0].marker = markers[0];
    assert!(super::history(marker(30), &markers, &samples).is_err());
}

#[test]
fn a_hot_request_uses_no_graph_and_advancing_one_period_only_reads_one_more() {
    let mut cache = super::CountyRentCache::default();
    let mut loaded = Vec::new();
    for through in [52, 52, 53] {
        let (markers, source) = readings(through, |period| period);
        let (value, next) = cache
            .refresh(marker(through), &markers, |missing| {
                loaded.push((missing[0].period, missing[missing.len() - 1].period));
                Ok(source
                    .iter()
                    .copied()
                    .filter(|row| missing.contains(&row.marker))
                    .collect())
            })
            .expect("all queried records were present");
        assert_eq!(value.expect("recorded").current.transfer, through);
        assert_eq!(next.samples.len(), 27);
        cache = next;
    }
    assert_eq!(loaded, [(1, 1), (27, 52), (53, 53)]);
}

#[test]
fn a_changed_historical_envelope_is_read_again_and_a_stale_response_is_refused() {
    let (mut markers, source) = readings(28, |_| 20);
    let base = super::CountyRentCache::default();
    let (_, cache) = base
        .refresh(marker(28), &markers, |missing| {
            Ok(source
                .iter()
                .copied()
                .filter(|row| missing.contains(&row.marker))
                .collect())
        })
        .expect("initial history");
    markers[5].envelope[4] ^= 1;
    let stale = cache.refresh(marker(28), &markers, |missing| {
        assert_eq!(missing, &markers[5..=5]);
        Ok(vec![source[5]])
    });
    assert!(stale.is_err());
    let (_, refreshed) = cache
        .refresh(marker(28), &markers, |missing| {
            assert_eq!(missing, &markers[5..=5]);
            Ok(vec![RentSample {
                marker: missing[0],
                hours: None,
            }])
        })
        .expect("a new marker can have no measurement");
    assert!(refreshed.samples[5].hours.is_none());
    assert!(
        cache.samples[5].hours.is_some(),
        "do not publish a provisional result"
    );
}

#[test]
fn a_changed_campaign_discards_every_cached_point() {
    let (mut markers, source) = readings(11, |_| 30);
    let (_, cache) = super::CountyRentCache::default()
        .refresh(marker(11), &markers, |_| Ok(source.clone()))
        .expect("first campaign");
    for point in &mut markers {
        point.scope.campaign = CampaignId::from_uuid(Uuid::from_u128(9));
    }
    let (result, replaced) = cache
        .refresh(markers[10], &markers, |missing| {
            assert_eq!(missing, markers);
            Ok(missing
                .iter()
                .map(|&marker| RentSample {
                    marker,
                    hours: None,
                })
                .collect())
        })
        .expect("second campaign with no county reading");
    assert_eq!(replaced.samples.len(), 11);
    assert_eq!(result, None);
}

#[test]
fn a_switch_to_known_only_forgets_full_observer_figures_before_testing_the_tick() {
    let (markers, samples) = readings(11, |_| 10);
    let (_, mut cache) = super::CountyRentCache::default()
        .refresh(marker(11), &markers, |_| Ok(samples.clone()))
        .expect("initial reading");
    assert_eq!(cache.begin(ObserverVisibility::FullObserver, 11), Ok(()));
    assert_eq!(cache.samples.len(), 11);
    for tick in [0, 11, u64::MAX] {
        assert_eq!(
            cache.begin(ObserverVisibility::KnownPreview, tick),
            Err(ObserverEconomyError::Authority)
        );
        assert_eq!(cache.samples, [] as [RentSample; 0]);
    }
    assert_eq!(
        cache.begin(ObserverVisibility::FullObserver, 0),
        Err(ObserverEconomyError::TickAbsent)
    );
}
