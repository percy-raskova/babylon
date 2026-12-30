use super::places::{self, Set, ENGRAVED, PLATE};
use super::{Head, Sight, Tooth, ToothKind};

/// A country whose hour of pay is worth `micro_hours`.
fn sight(name: &str, micro_hours: u64) -> Sight {
    Sight {
        name: name.into(),
        micro_hours,
        free: false,
    }
}

fn tooth(kind: ToothKind, name: &str, micro_hours: u64) -> Tooth {
    Tooth {
        kind,
        name: name.into(),
        micro_hours,
    }
}

/// A made-up period: every number is this file's own.
pub(super) fn made_up() -> Head {
    let billions = 1_000_000_000_000_000;
    Head {
        here: sight("United States", 2_100_000),
        brightest: 1_100_000,
        lost: 0.0,
        third: sight("The third world", 340_000),
        crown: [
            ("Rest of Europe", 1_350_000),
            ("European Union", 1_950_000),
            ("Canada", 2_400_000),
            ("Japan", 1_700_000),
            ("Russia", 850_000),
        ]
        .map(|(name, hours)| sight(name, hours))
        .into(),
        grip: [
            ("Sub-Saharan Africa", 170_000),
            ("India", 220_000),
            ("Rest of Asia and the Pacific", 300_000),
            ("West Asia and North Africa", 400_000),
            ("Latin America", 420_000),
            ("Mexico", 470_000),
            ("China", 520_000),
        ]
        .map(|(name, hours)| sight(name, hours))
        .into(),
        upper: vec![
            tooth(ToothKind::Home, "India", 160 * billions),
            tooth(ToothKind::Home, "China", 120 * billions),
            tooth(ToothKind::Work, "India", 40 * billions),
        ],
        lower: vec![
            tooth(ToothKind::Got, "United States", 220 * billions),
            tooth(ToothKind::Got, "European Union", 100 * billions),
        ],
    }
}

fn close(one: f32, other: f32) -> bool {
    (one - other).abs() < 0.01 * other.abs().max(1.0)
}

#[test]
fn a_pupils_area_is_the_hours_an_hours_pay_is_worth() {
    let head = made_up();
    let eyes = places::eyes(&head);
    let mut pairs = vec![(&head.here, eyes.here), (&head.third, eyes.third)];
    pairs.extend(head.crown.iter().zip(eyes.crown));
    pairs.extend(head.grip.iter().zip(eyes.grip));
    assert_eq!(pairs.len(), 14);
    for (sight, eye) in pairs {
        let hours = (eye.pupil / eye.ring).powi(2);
        let worth = f32::from(u16::try_from(sight.micro_hours / 1_000).expect("small")) / 1_000.0;
        assert!(close(hours, worth), "{}: {hours} for {worth}", sight.name);
        assert!(eye.white > eye.iris && eye.iris > eye.pupil && eye.iris > eye.ring);
    }
}

#[test]
fn every_eye_and_every_tooth_stands_on_the_head_and_no_small_eye_touches_another() {
    let mut head = made_up();
    // Russia leaves the first world: the crown keeps four eyes, and eight share the row.
    let russia = head.crown.pop().expect("the last eye of the crown");
    head.grip.push(russia);
    let eyes = places::eyes(&head);
    for eye in [eyes.here, eyes.third]
        .iter()
        .chain(&eyes.crown)
        .chain(&eyes.grip)
    {
        let room = ENGRAVED.inflate(-eye.white * 0.5);
        assert!(room.contains(eye.middle), "{eye:?}");
    }
    for row in [&eyes.crown, &eyes.grip] {
        for pair in row.windows(2) {
            let apart = pair[0].middle.distance(pair[1].middle);
            assert!(apart >= pair[0].white + pair[1].white, "{pair:?}");
        }
    }
    let (upper, lower) = places::teeth(&head);
    for set in upper.iter().chain(&lower) {
        assert!(set.place.max.y <= PLATE.y && set.place.min.y >= 0.0);
        assert!(ENGRAVED.contains(set.place.center()), "{set:?}");
    }
}

#[test]
fn a_tooths_area_is_its_hours_in_either_jaw() {
    let head = made_up();
    let (upper, lower) = places::teeth(&head);
    let area = |set: &Set| set.place.width() * set.place.height();
    let an_hour = area(&upper[0]) / 160.0;
    for (set, billions) in upper
        .iter()
        .zip([160.0, 120.0, 40.0])
        .chain(lower.iter().zip([220.0, 100.0]))
    {
        assert!(close(area(set) / billions, an_hour), "{set:?}");
    }
}

#[test]
fn a_period_with_no_hours_moved_has_no_teeth() {
    let mut head = made_up();
    head.upper.clear();
    head.lower.clear();
    let (upper, lower) = places::teeth(&head);
    assert!(upper.is_empty() && lower.is_empty());
}
