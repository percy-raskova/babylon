//! Contracts of the mapping from figures to visuals.

use babylon_persistence::observer_reader::{ClassNode, ClassOrientation, ClassRelation};
use bevy::prelude::*;

use super::{
    ClassPulse, FlowScale, BREATH_SECONDS, HOURS_RADIUS, MONEY_RADIUS, MOST_PARTICLES, MOST_SWELL,
    PERIPHERY_REACH, TENDRIL_SEGMENTS, WEB_RADIUS, WON_ROOT_TURN, WRITHE_SHARE,
};
use crate::classes::mapping::{fixture, ClassScene, FlowAmount, FlowKind, FlowMedium};
use crate::classes::visuals;
use crate::observer_theme as theme;

fn scene_with_money_and_rent() -> ClassScene {
    let mut graph = fixture::wayne_graph();
    graph.classes[0].income_micros = 4_000_000_000_000;
    graph.classes[1].imperial_rent_micros = Some(200_000_000_000);
    ClassScene::of(&graph)
}

#[test]
fn hours_money_and_commodities_each_have_their_own_colour() {
    let colours = [
        FlowMedium::Hours,
        FlowMedium::Money,
        FlowMedium::Commodities,
    ]
    .map(|medium| visuals::medium_colour(medium).to_srgba());
    for (index, colour) in colours.iter().enumerate() {
        for other in &colours[index + 1..] {
            let distance = Vec3::new(
                colour.red - other.red,
                colour.green - other.green,
                colour.blue - other.blue,
            )
            .length();
            assert!(distance > 0.3, "{colour:?} and {other:?} are too near");
        }
    }
    assert_eq!(
        visuals::medium_colour(FlowMedium::Money),
        theme::CLASS_OWNER,
        "money keeps the gold of the owners"
    );
}

#[test]
fn a_width_is_set_against_the_heaviest_flow_of_its_own_medium_alone() {
    let scene = scene_with_money_and_rent();
    let scale = FlowScale::of(&scene.flows);
    let (worked, commanded) = fixture::PROLETARIAN_HOURS;
    let heaviest_hours = FlowAmount::Hours(u128::from(worked) * 1_000_000);
    assert_eq!(
        scale.radius(heaviest_hours).to_bits(),
        HOURS_RADIUS.to_bits()
    );
    let half = scale.radius(FlowAmount::Hours(u128::from(commanded)));
    assert!((half - HOURS_RADIUS * 0.75).abs() < 1e-6, "{half}");
    // The forge's distributions, 8 million dollars, are the heaviest flow of money: they take
    // the money's full radius, whatever the hours are.
    let forge = FlowAmount::Money(8_000_000_000_000);
    assert_eq!(scale.radius(forge).to_bits(), MONEY_RADIUS.to_bits());
    let income = scale.radius(FlowAmount::Money(4_000_000_000_000));
    assert!((income - MONEY_RADIUS * 0.5).abs() < 1e-6, "{income}");
    // A scene with no flow of a medium sets nothing on it.
    assert_eq!(FlowScale::default().radius(heaviest_hours), 0.0);
}

#[test]
fn the_heaviest_flow_of_a_medium_carries_the_most_particles_and_any_other_at_least_one() {
    assert_eq!(visuals::particle_count(1.0), MOST_PARTICLES);
    assert_eq!(visuals::particle_count(0.5), MOST_PARTICLES / 2);
    assert_eq!(
        visuals::particle_count(1e-9),
        1,
        "a flow of anything shows it moves"
    );
    assert_eq!(visuals::particle_count(0.0), 0);
    assert_eq!(visuals::particle_count(f32::NAN), 0);
    assert_eq!(visuals::particle_count(7.0), MOST_PARTICLES);
}

#[test]
fn the_particles_of_a_flow_stand_evenly_spaced_and_run_from_tail_to_head() {
    let count = 4;
    let places: Vec<f32> = (0..count)
        .map(|index| visuals::particle_place(0.0, index, count))
        .collect();
    assert_eq!(places, [0.0, 0.25, 0.5, 0.75]);
    let later = visuals::particle_place(0.3, 0, count);
    assert!(later > 0.0 && later < 0.25, "{later}");
    for seconds in [0.0, 1.7, 100.0, 1e6] {
        let place = visuals::particle_place(seconds, 3, count);
        assert!((0.0..1.0).contains(&place), "{place}");
    }
}

#[test]
fn a_tendril_is_rooted_beyond_the_edge_out_from_its_class_in_the_plane_of_the_ring() {
    let axis = Vec3::Y;
    let root = visuals::periphery_root(Vec3::new(3.0, 2.0, 4.0), 10.0, axis);
    assert!((root.length() - 10.0 * PERIPHERY_REACH).abs() < 1e-4);
    assert!(root.y.abs() < 1e-5, "in the plane of the ring: {root}");
    assert!(root.normalize().dot(Vec3::new(3.0, 0.0, 4.0).normalize()) > 0.999);
    // A class on the axis still has a root, square to the axis.
    let centred = visuals::periphery_root(Vec3::ZERO, 10.0, axis);
    assert!(centred.dot(axis).abs() < 1e-5 && centred.length() > 10.0);
}

#[test]
fn a_won_raise_from_rent_is_rooted_beside_the_rent_and_every_other_tendril_at_it() {
    let (class, axis) = (Vec3::new(3.0, 2.0, 4.0), Vec3::Y);
    let rent = visuals::periphery_root(class, 10.0, axis);
    assert_eq!(
        visuals::tendril_root(FlowKind::Rent, class, 10.0, axis),
        rent
    );
    let won = visuals::tendril_root(FlowKind::WonFromRent, class, 10.0, axis);
    // As far out, in the same plane, turned about the axis so the two tendrils part.
    assert!((won.length() - rent.length()).abs() < 1e-4);
    assert!(won.y.abs() < 1e-5, "in the plane of the ring: {won}");
    let turned = won
        .normalize()
        .dot(rent.normalize())
        .clamp(-1.0, 1.0)
        .acos();
    assert!((turned - WON_ROOT_TURN).abs() < 1e-4, "turned {turned}");
}

#[test]
fn a_tendril_writhes_as_far_as_its_share_of_the_hours_and_holds_its_ends() {
    let (root, tip) = (Vec3::new(-20.0, 0.0, 0.0), Vec3::ZERO);
    let straight = visuals::tendril_points(root, tip, Vec3::Y, 0.0, 1.3);
    assert_eq!(straight.len(), TENDRIL_SEGMENTS + 1);
    assert!(straight.iter().all(|point| point.z.abs() < 1e-5));
    let widest = |share: f32| {
        (0..40_u16)
            .flat_map(|frame| {
                visuals::tendril_points(root, tip, Vec3::Y, share, f32::from(frame) * 0.1)
            })
            .map(|point| point.z.abs())
            .fold(0.0_f32, f32::max)
    };
    let full = widest(1.0);
    assert!(full <= 20.0 * WRITHE_SHARE + 1e-4 && full > 20.0 * WRITHE_SHARE * 0.5);
    let half = widest(0.5);
    assert!(
        (half - full * 0.5).abs() < full * 0.15,
        "{half} against {full}"
    );
    let moving = visuals::tendril_points(root, tip, Vec3::Y, 1.0, 2.0);
    assert!((moving[0] - root).length() < 1e-4 && (moving[TENDRIL_SEGMENTS] - tip).length() < 1e-4);
}

#[test]
fn a_tendril_is_the_width_of_its_rent_where_it_meets_its_class() {
    assert_eq!(
        visuals::tendril_radius(0.1, 1.0).to_bits(),
        0.1_f32.to_bits()
    );
    assert!(visuals::tendril_radius(0.1, 0.0) > visuals::tendril_radius(0.1, 0.5));
    assert_eq!(visuals::tendril_radius(0.0, 0.0), 0.0, "no rent, no width");
}

#[test]
fn each_class_is_webbed_to_the_nodes_it_shares_households_with() {
    let scene = ClassScene::of(&fixture::wayne_graph());
    let webs = visuals::class_webs(&scene);
    let of = |class: ClassRelation| -> Vec<(String, String, f32)> {
        webs.iter()
            .filter(|strand| strand.class == class)
            .map(|strand| (strand.from.clone(), strand.to.clone(), strand.share))
            .collect()
    };
    // The proletariat shares 60,000 households with manufacturing and 30,000 with care: two
    // spokes and one strand between them.
    let proletariat = of(ClassRelation::Proletariat);
    assert_eq!(
        proletariat,
        [
            (
                "class:proletariat".into(),
                "workforce:manufacturing:in-county".into(),
                1.0
            ),
            (
                "class:proletariat".into(),
                "workforce:household_services:outside-county".into(),
                0.5
            ),
            (
                "workforce:manufacturing:in-county".into(),
                "workforce:household_services:outside-county".into(),
                0.5
            ),
        ]
    );
    // The lumpen shares households with one group: one spoke and no rim.
    assert_eq!(of(ClassRelation::Lumpen).len(), 1);
    // The public revenue holds no household and has no web.
    assert_eq!(of(ClassRelation::PublicRevenue).len(), 0);
    assert!(visuals::web_radius(1.0) <= WEB_RADIUS.1 && visuals::web_radius(0.0) >= WEB_RADIUS.0);
}

fn class(persons: u64, hours: u64) -> ClassNode {
    ClassNode {
        relation: ClassRelation::Proletariat,
        households: persons / 2,
        persons,
        hours,
        income_micros: 0,
        hours_commanded_micros: 0,
        hours_unknown_micros: 0,
        units_unmeasured_micros: 0,
        imperial_rent_micros: None,
        survival: None,
        banded: None,
        orientation: ClassOrientation::default(),
    }
}

#[test]
fn a_class_swells_as_far_as_it_grew_and_sags_as_far_as_it_shrank() {
    let grew = ClassPulse::between(&class(1_000, 50), &class(1_050, 50));
    assert!((grew.swell - 0.05).abs() < 1e-6);
    assert!(!grew.spasm, "a five per cent rise is no spasm");
    let shrank = ClassPulse::between(&class(1_000, 50), &class(980, 50));
    assert!((shrank.swell + 0.02).abs() < 1e-6);
    let boom = ClassPulse::between(&class(1_000, 50), &class(9_000, 50));
    assert_eq!(
        boom.swell.to_bits(),
        MOST_SWELL.to_bits(),
        "held to the most"
    );
    let still = ClassPulse::between(&class(1_000, 50), &class(1_000, 50));
    assert_eq!(still, ClassPulse::default());
}

#[test]
fn a_sharp_swing_in_any_figure_is_a_spasm() {
    // Persons hold, but the hours worked fall by a fifth: a strike, a lay-off, a detention.
    let struck = ClassPulse::between(&class(1_000, 50), &class(1_000, 40));
    assert!(struck.spasm);
    assert_eq!(struck.swell, 0.0);
    let mut before = class(1_000, 50);
    before.imperial_rent_micros = Some(100);
    let mut after = before;
    after.imperial_rent_micros = Some(150);
    assert!(ClassPulse::between(&before, &after).spasm);
}

#[test]
fn only_a_class_read_in_both_periods_has_a_pulse() {
    let mut lumpen = class(10, 0);
    lumpen.relation = ClassRelation::Lumpen;
    let before = [class(1_000, 50)];
    let now = [class(1_100, 50), lumpen];
    let pulses = visuals::class_pulses(&before, &now);
    assert_eq!(pulses.len(), 1);
    assert!(pulses[&ClassRelation::Proletariat].swell > 0.0);
}

#[test]
fn a_still_class_does_not_breathe_and_a_swelling_one_breathes_to_its_swell() {
    for seconds in [0.0, 1.0, 2.5, 4.9] {
        assert_eq!(visuals::breath_scale(ClassPulse::default(), seconds), 1.0);
    }
    let pulse = ClassPulse {
        swell: 0.2,
        spasm: false,
    };
    assert!((visuals::breath_scale(pulse, 0.0) - 1.0).abs() < 1e-6);
    assert!((visuals::breath_scale(pulse, BREATH_SECONDS * 0.5) - 1.2).abs() < 1e-5);
    let sag = ClassPulse {
        swell: -0.2,
        spasm: false,
    };
    assert!((visuals::breath_scale(sag, BREATH_SECONDS * 0.5) - 0.8).abs() < 1e-5);
}

#[test]
fn a_spasm_shudders_at_the_start_of_a_breath_and_dies_away() {
    let pulse = ClassPulse {
        swell: 0.0,
        spasm: true,
    };
    let early: f32 = (1..20_u16)
        .map(|step| (visuals::breath_scale(pulse, f32::from(step) * 0.01) - 1.0).abs())
        .fold(0.0, f32::max);
    let late = (visuals::breath_scale(pulse, BREATH_SECONDS * 0.9) - 1.0).abs();
    assert!(early > 0.03, "{early}");
    assert!(late < 0.001, "{late}");
}
