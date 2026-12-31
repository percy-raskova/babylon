//! The head of the empire (ADR413, ADR414): what each part of the plate and of the sign over the map reads.

use super::places::{self, Set, ENGRAVED, PLATE};
use super::plate::{self, Plate};
use super::reading::{self, Loss};
use super::sign::{self, Sign};
use super::{Head, Sight, ToothKind};
use crate::class_graph::read::support as graphs;
use crate::class_graph::read::{ClassGraph, ClassGraphReading};
use crate::glance::named::Names;
use crate::navigation::support;
use crate::observer::ObserverSession;
use crate::organizer::ui::{tests, ActionButton, OrganizerAction, OrganizerInspectorRoot};
use crate::organizer::{OrganizerClient, OrganizerInspector};
use babylon_interface::kit::{ImperialRent, TooltipAnchor, TooltipKey};
use babylon_interface::theme::InterfaceThemePlugin;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart as Place};
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::observer_reader::{
    ClassNode, ClassOrientation, ClassRelation, PublicClassGraph,
};
use babylon_persistence::runtime_session::{
    AbroadPage, BreakCause, HomeMeasures, RegionAbroad, RegionHolder, RegionLoss, RegionStanding,
    WageWork,
};
use bevy::prelude::*;

const BILLION: u64 = 1_000_000_000;
const EMPIRE: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Empire);

/// Each place abroad in period 5 of a played game, in millions of hours: those its people gave, those that came back,
/// and those that some got beyond their own.
const PERIOD_5: [(Place, u64, u64, u64); 12] = [
    (Place::Canada, 6_030, 5_857, 6_412),
    (Place::Mexico, 19_612, 11_042, 1_752),
    (Place::China, 177_016, 136_719, 49_547),
    (Place::Russia, 21_259, 15_755, 5_043),
    (Place::India, 192_900, 89_753, 8_913),
    (Place::Japan, 15_532, 15_472, 26_862),
    (Place::EuropeanUnion, 66_919, 65_818, 84_750),
    (Place::RemainingEurope, 22_260, 19_795, 11_667),
    (Place::LatinAmericaCaribbean, 63_335, 40_865, 9_034),
    (Place::WestAsiaNorthAfrica, 88_745, 59_203, 14_372),
    (Place::SubSaharanAfrica, 140_443, 63_700, 5_951),
    (Place::RemainingAsiaPacific, 172_088, 131_323, 46_104),
];

fn home(rent: u64) -> HomeMeasures {
    HomeMeasures {
        at_work: 160_000_000,
        needs_paid_micros: 212_100_000,
        went_without: 0,
        rent_hours: rent,
    }
}

/// The page of `period` with a rent of `rent` here. `free` are the places that left, each with its first period.
fn page(period: u64, rent: u64, free: &[(Place, u64)]) -> AbroadPage {
    let regions = PERIOD_5
        .map(|(place, given, back, beyond)| {
            let since = free.iter().find(|(gone, _)| *gone == place);
            let own = [
                Place::Canada,
                Place::China,
                Place::Russia,
                Place::Japan,
                Place::EuropeanUnion,
                Place::RemainingEurope,
            ]
            .contains(&place);
            let holder = match (since, own) {
                (Some(_), _) => RegionHolder::WorkingPeople,
                (None, true) => RegionHolder::OwnOwners,
                (None, false) => RegionHolder::RulersOnACut,
            };
            RegionAbroad {
                region: EconomicLocation::Foreign(place),
                shipped_grams: 1,
                standing: RegionStanding {
                    holder,
                    hours_given: given * 1_000_000,
                    // In a region that broke away all of the hours come back, and nobody gets more (ADR425 C3).
                    hours_back: if since.is_some() { given } else { back } * 1_000_000,
                    hours_beyond: if since.is_some() { 0 } else { beyond } * 1_000_000,
                    needs_unmet_bps: 0,
                    movement_hours: 0,
                    helped_hours: 0,
                    aid_hours: 0,
                    police_hours: 1,
                },
                loss: since.map(|(_, since)| RegionLoss {
                    since: *since,
                    open_grams: 1,
                    home: home(75 * BILLION + 10 * since),
                    cause: Some(BreakCause::Movement),
                }),
            }
        })
        .into();
    AbroadPage {
        period,
        home: home(rent),
        wage_work: WageWork {
            given: 60 * BILLION,
            commanded: 60 * BILLION + rent - 5 * BILLION,
        },
        regions,
    }
}

fn head(page: &AbroadPage) -> Head {
    Head::of(page).expect("people here were paid")
}

/// Every region that rulers on a cut held has left.
const ALL_FREE: [(Place, u64); 6] = [
    (Place::India, 43),
    (Place::Mexico, 44),
    (Place::LatinAmericaCaribbean, 46),
    (Place::WestAsiaNorthAfrica, 47),
    (Place::SubSaharanAfrica, 47),
    (Place::RemainingAsiaPacific, 48),
];

fn close(one: f32, other: f32) -> bool {
    (one - other).abs() < 0.01 * other.abs().max(1.0)
}

#[test]
fn the_plate_takes_every_figure_from_the_page_and_sums_only_the_third_world() {
    let head = head(&page(5, 75 * BILLION, &[]));
    let here = &head.here;
    assert_eq!(
        (here.given, here.worth(), here.beyond),
        (60 * BILLION, 130 * BILLION, 75 * BILLION)
    );
    let third = head.third.as_ref().expect("nobody has left");
    // Mexico, India, Latin America, West Asia, Africa and the rest of Asia.
    assert_eq!(
        (third.given, third.back, third.beyond),
        (677_123_000_000, 395_886_000_000, 86_126_000_000)
    );
    assert_eq!(reading::phi(third), "\u{2212}0.3 h");
    let sum = |hours: fn(&Sight) -> u64| head.grip.iter().map(hours).sum::<u64>();
    assert_eq!(
        (sum(|place| place.given), sum(|place| place.beyond)),
        (third.given, third.beyond),
        "the jaws hold the third world and nobody else"
    );
    let names = |row: &[Sight]| -> Vec<String> { row.iter().map(|it| it.name.clone()).collect() };
    assert_eq!(names(&head.rivals), ["China", "Russia"]);
    assert_eq!(
        names(&head.crown),
        [
            "The rest of Europe",
            "The European Union",
            "Canada",
            "Japan"
        ]
    );
    assert_eq!(head.grip.len(), 6);
}

#[test]
fn the_rivals_stand_outside_the_head_and_their_hours_are_in_neither_jaw() {
    let head = head(&page(5, 75 * BILLION, &[]));
    for tooth in head.upper.iter().chain(&head.lower) {
        assert!(
            !["China", "Russia"].contains(&tooth.name.as_str()),
            "{tooth:?}"
        );
    }
    let eyes = places::eyes(&head);
    assert_eq!(eyes.rivals.len(), 2);
    for eye in &eyes.rivals {
        let room = Rect::from_center_half_size(eye.middle, Vec2::splat(eye.white));
        assert!(ENGRAVED.intersect(room).is_empty(), "{eye:?}");
    }
    for at in 0..2 {
        let key = TooltipKey::new(format!("empire/rival/{at}"));
        let words = format!("{:?}", plate::told(&key, &head).expect("a rival's eye"));
        assert!(
            words.contains("its owners keep the profit") && !words.contains("jaws"),
            "{words}"
        );
    }
}

#[test]
fn a_place_that_comes_out_even_says_that_some_there_lose_and_others_gain() {
    let head = head(&page(5, 75 * BILLION, &[]));
    let told = |part: &str| {
        let key = TooltipKey::new(format!("empire/{part}"));
        format!("{:?}", plate::told(&key, &head).expect("an eye"))
    };
    assert_eq!(reading::phi(&head.grip[2]), "0.0 h");
    let even = told("grip/2");
    for words in [
        "The rest of Asia and the Pacific",
        "its figure reads 0.0",
        "Some don't get back 40.8 billion hours of theirs",
        "Others are paid for 46.1 billion hours",
        "It stays in the jaws",
    ] {
        assert!(even.contains(words), "{words}: {even}");
    }
    let india = told("grip/1");
    assert!(
        !india.contains("reads 0.0") && !india.contains("stays in the jaws"),
        "{india}"
    );
}

#[test]
fn a_jaw_holds_only_hours_that_the_page_counts() {
    let head = head(&page(5, 75 * BILLION, &[]));
    let of = |kind| -> u64 {
        head.upper
            .iter()
            .chain(&head.lower)
            .filter(|tooth| tooth.kind == kind)
            .map(|tooth| tooth.hours)
            .sum()
    };
    assert_eq!(of(ToothKind::Abroad), 285_036_000_000);
    assert_eq!(of(ToothKind::GotAbroad), 215_817_000_000);
    // Here Φ is 75 billion, and the country as a whole gets 70 past its hours: the others here give 5.
    assert_eq!(of(ToothKind::Here), 5 * BILLION);
    assert_eq!(of(ToothKind::Got), 75 * BILLION);
}

#[test]
fn an_eye_is_told_as_the_average_of_those_who_gain_and_those_who_lose() {
    let head = head(&page(5, 75 * BILLION, &ALL_FREE[..1]));
    let phi = |name: &str| {
        let sight = head
            .crown
            .iter()
            .chain(&head.grip)
            .chain(&head.rivals)
            .find(|sight| sight.name == name)
            .expect("a place abroad");
        reading::phi(sight)
    };
    assert_eq!(phi("Japan"), "+1.7 h");
    assert_eq!(phi("Mexico"), "\u{2212}0.3 h");
    // Some of China's people gain more than the others lose, so on the average its light is just past the ring.
    assert_eq!(phi("China"), "+0.1 h");
    assert_eq!(phi("Russia"), "0.0 h");
    assert_eq!(
        phi("India"),
        "0.0 h",
        "nobody there gives hours away any more"
    );
    let key = TooltipKey::new("empire/rival/0".to_owned());
    let words = format!("{:?}", plate::told(&key, &head).expect("China's eye"));
    for told in [
        "worth 1.1 hours",
        "49.5 billion hours",
        "40.3 billion hours",
        "is an estimate",
    ] {
        assert!(words.contains(told), "{told}: {words}");
    }
}

#[test]
fn the_lower_jaw_holds_everyone_who_takes_with_the_largest_in_the_middle() {
    let head = head(&page(5, 60 * BILLION, &[]));
    assert_eq!(head.lower.len(), 11);
    let largest = head.lower.iter().max_by_key(|tooth| tooth.hours);
    assert_eq!(largest, head.lower.get(5));
    let free = self::head(&page(48, 60 * BILLION, &ALL_FREE));
    let kinds = |kind| free.lower.iter().filter(|tooth| tooth.kind == kind).count();
    assert_eq!(kinds(ToothKind::Got), 1);
    assert_eq!(kinds(ToothKind::GotAbroad), 4, "a free place takes nothing");
}

#[test]
fn a_period_in_which_nobody_was_paid_has_no_head() {
    let mut page = page(0, 0, &[]);
    page.wage_work = WageWork::default();
    assert_eq!(Head::of(&page), None);
}

#[test]
fn the_light_in_a_ring_is_what_comes_back_and_the_light_round_it_what_some_get_beyond() {
    let head = head(&page(5, 75 * BILLION, &[]));
    let eyes = places::eyes(&head);
    let pairs: Vec<_> = head
        .crown
        .iter()
        .zip(eyes.crown)
        .chain(head.grip.iter().zip(eyes.grip))
        .chain(head.rivals.iter().zip(eyes.rivals))
        .collect();
    assert_eq!(pairs.len(), 12);
    for (sight, eye) in pairs {
        let share = |radius: f32| (radius / eye.ring).powi(2);
        let of = |hours| {
            let thousandths = sight.of_an_hour(hours) / 1_000;
            f32::from(u16::try_from(thousandths).expect("small")) / 1_000.0
        };
        assert!(
            close(share(eye.pupil), of(sight.back)),
            "{sight:?}: {eye:?}"
        );
        assert!(
            close(share(eye.past), 1.0 + of(sight.beyond)),
            "{sight:?}: {eye:?}"
        );
        assert!(eye.white > eye.iris && eye.iris > eye.past);
    }
}

#[test]
fn every_eye_and_every_tooth_stands_on_the_head_and_no_small_eye_touches_another() {
    for free in [&[][..], &ALL_FREE[..3], &ALL_FREE[..]] {
        let head = head(&page(50, 75 * BILLION, free));
        let eyes = places::eyes(&head);
        for row in [&eyes.crown, &eyes.grip] {
            for eye in row {
                let room = ENGRAVED.inflate(-eye.white * 0.5);
                assert!(room.contains(eye.middle), "{eye:?}");
            }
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
}

#[test]
fn a_tooth_is_as_large_as_its_hours_in_either_jaw_and_in_every_period() {
    let area = |set: &Set| set.place.width() * set.place.height();
    let mut an_hour = None;
    for page in [
        page(42, 75 * BILLION, &[]),
        page(48, 39 * BILLION, &ALL_FREE),
    ] {
        let head = head(&page);
        let (upper, lower) = places::teeth(&head);
        for (tooth, set) in head
            .upper
            .iter()
            .zip(&upper)
            .chain(head.lower.iter().zip(&lower))
        {
            if tooth.hours == 0 {
                assert!(area(set) <= 0.0, "a free place has a gap: {tooth:?}");
                continue;
            }
            let billions =
                f32::from(u16::try_from(tooth.hours / 1_000_000 / 10).expect("small")) / 100.0;
            if billions > 1.0 {
                let one = area(set) / billions;
                assert!(
                    close(one, *an_hour.get_or_insert(one)),
                    "{tooth:?}: {set:?}"
                );
            }
        }
    }
}

#[test]
fn the_fire_dims_and_the_iron_cracks_by_what_the_country_lost_since_the_first_break() {
    let whole = head(&page(42, 75 * BILLION, &[]));
    assert_eq!(whole.loss, None);
    assert_eq!(reading::burning(whole.loss), (1.0, 0.0));
    let after = head(&page(52, 39 * BILLION, &ALL_FREE));
    let loss = after.loss.expect("regions have left");
    assert_eq!(
        (loss.since, loss.before),
        (42, 75 * BILLION + 430),
        "the last period before India left"
    );
    let (bright, gone) = reading::burning(after.loss);
    assert!(close(bright, 0.52) && close(gone, 0.48), "{bright} {gone}");
    assert_eq!(
        loss.words(),
        Some(["Down 48%".into(), "since period 42".into()])
    );
    assert_eq!(
        after.third, None,
        "nobody is left in the jaws of rulers on a cut"
    );
    assert_eq!(
        after
            .grip
            .iter()
            .filter(|sight| sight.free.is_some())
            .count(),
        6
    );
}

#[test]
fn a_rent_that_rose_is_told_as_risen_and_cracks_nothing() {
    let after = head(&page(50, 90 * BILLION, &ALL_FREE[..1]));
    assert_eq!(reading::burning(after.loss), (1.0, 0.0));
    assert_eq!(
        after.loss.and_then(Loss::words),
        Some(["Up 20%".into(), "since period 42".into()])
    );
}

/// Every box on the plate of `page`, by what its anchors open.
fn boxes(app: &mut App, head: &Head) -> Vec<(String, Option<String>)> {
    let world = app.world_mut();
    world
        .query::<&TooltipAnchor>()
        .iter(world)
        .filter(|anchor| anchor.0.as_str().starts_with("empire/"))
        .map(|anchor| {
            let words = plate::told(&anchor.0, head).map(|told| format!("{told:?}"));
            (anchor.0.as_str().to_owned(), words)
        })
        .collect()
}

/// The admitted fixture at its live period 3, with `page` on its client.
fn fixture(page: Option<AbroadPage>) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    app.add_plugins(InterfaceThemePlugin::headless());
    app.world_mut().resource_mut::<OrganizerClient>().abroad = page;
    app.update();
    app.update();
    app
}

fn offered(app: &mut App) -> bool {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .any(|(button, node)| button.0 == EMPIRE && node.display != Display::None)
}

fn panel(app: &mut App) -> Val {
    let world = app.world_mut();
    world
        .query_filtered::<&Node, With<OrganizerInspectorRoot>>()
        .single(world)
        .expect("one panel for the readings")
        .left
}

#[test]
fn every_country_on_the_plate_can_be_picked() {
    let mut app = fixture(Some(page(3, 75 * BILLION, &[(Place::India, 3)])));
    app.world_mut().write_message(EMPIRE);
    for _ in 0..3 {
        app.update();
    }
    let world = app.world_mut();
    let names: Vec<Names> = world.query::<&Names>().iter(world).cloned().collect();
    for region in Place::ALL {
        assert!(names.contains(&Names::region(region)), "{region:?}");
    }
}

#[test]
fn the_board_opens_the_head_over_the_whole_window_and_every_part_has_its_box() {
    assert!(!offered(&mut fixture(None)));
    let mut app = fixture(Some(page(3, 75 * BILLION, &[(Place::India, 3)])));
    assert!(offered(&mut app));
    let narrow = panel(&mut app);
    app.world_mut().write_message(EMPIRE);
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Empire
    );
    assert_ne!(panel(&mut app), narrow);
    let world = app.world_mut();
    let head = world
        .query::<&Plate>()
        .single(world)
        .expect("one plate")
        .laid
        .clone()
        .expect("the live period is on it");
    let boxes = boxes(&mut app, &head);
    // The two signs, twelve eyes, and India's gap in either jaw of eleven.
    assert_eq!(boxes.len(), 2 + 12 + 10 + 10);
    for (key, words) in boxes {
        let words = words.unwrap_or_else(|| panic!("{key} tells nothing"));
        assert!(
            words.contains("hours") && !words.contains("balance"),
            "{key}: {words}"
        );
    }
}

fn class(relation: ClassRelation, hours: Option<(u64, u64, u64)>) -> ClassNode {
    ClassNode {
        relation,
        households: 2,
        persons: 4,
        hours: 0,
        income_micros: 0,
        hours_commanded_micros: hours.map_or(0, |(_, worth, _)| worth * 1_000_000),
        hours_given_micros: hours.map(|(given, _, _)| given * 1_000_000),
        imperial_rent_micros: hours.map(|(_, _, rent)| rent * 1_000_000),
        survival: None,
        banded: None,
        orientation: ClassOrientation::default(),
    }
}

fn county(classes: Vec<ClassNode>, withheld: Vec<ClassRelation>) -> ClassGraph {
    ClassGraph::Public(PublicClassGraph {
        county: CountyGeoid::try_from("26163").expect("Wayne"),
        households: 8,
        classes,
        withheld_classes: withheld,
        workforces: Vec::new(),
        withheld_groups: 0,
        owners: None,
        withheld_owners: 0,
        links: Vec::new(),
    })
}

/// People paid under the line gave 10 million hours for 7, and those over it 180 for 400. Owners gave 30 for no wage.
fn wayne() -> Vec<ClassNode> {
    let million = |given: u64, worth: u64, rent: u64| {
        Some((given * 1_000_000, worth * 1_000_000, rent * 1_000_000))
    };
    vec![
        class(ClassRelation::Proletariat, million(10, 7, 0)),
        class(ClassRelation::LabourAristocracy, million(180, 400, 220)),
        class(ClassRelation::Ownership, million(30, 0, 0)),
    ]
}

#[test]
fn the_sign_over_the_map_burns_with_waynes_hours_and_cracks_with_the_countrys_loss() {
    let whole = sign::of(&page(42, 75 * BILLION, &[]), &county(wayne(), Vec::new()))
        .expect("every part is read");
    let micros = 1_000_000_000_000;
    assert_eq!(
        whole.sign,
        ImperialRent {
            worked: 190 * micros,
            worth: 407 * micros,
            bright: 1.0,
            lost: 0.0,
        },
        "people who work for themselves have no pay to hold against their hours"
    );
    assert_eq!(whole.hours, "220 million hours");
    assert_eq!(whole.lines, ["Imperial rent to Wayne, period 42"]);
    let after = sign::of(
        &page(52, 39 * BILLION, &ALL_FREE),
        &county(wayne(), Vec::new()),
    )
    .expect("every part is read");
    assert!(close(after.sign.lost, 0.48));
    assert_eq!(
        after.lines,
        [
            "Imperial rent to Wayne, period 52",
            "In the whole country: down 48%",
            "since period 42"
        ]
    );
}

#[test]
fn no_sign_is_drawn_from_a_part_of_the_county() {
    let page = page(42, 75 * BILLION, &[]);
    let withheld = county(wayne(), vec![ClassRelation::Lumpen]);
    assert_eq!(sign::of(&page, &withheld), None);
    let mut unread = wayne();
    unread[0] = class(ClassRelation::Proletariat, None);
    assert_eq!(sign::of(&page, &county(unread, Vec::new())), None);
    assert_eq!(
        sign::of(&page, &county(wayne()[1..].to_vec(), Vec::new())),
        None
    );
}

#[test]
fn the_map_keeps_no_sign_until_the_countys_classes_are_read() {
    let mut app = fixture(Some(page(3, 75 * BILLION, &[])));
    let world = app.world_mut();
    let (sign, node) = world
        .query::<(&Sign, &Node)>()
        .single(world)
        .expect("one place on the map");
    assert_eq!(sign.laid, None);
    assert_eq!(node.display, Display::None);
}

#[test]
fn the_last_sign_stands_while_the_next_periods_classes_are_read() {
    let mut app = fixture(Some(page(3, 75 * BILLION, &[])));
    let read = graphs::holding(
        app.world().resource::<ObserverSession>(),
        county(wayne(), Vec::new()),
    );
    let standing = |app: &mut App| {
        app.update();
        let world = app.world_mut();
        let (sign, node) = world
            .query::<(&Sign, &Node)>()
            .single(world)
            .expect("one place on the map");
        (sign.laid.clone(), node.display)
    };
    app.insert_resource(read);
    let (laid, display) = standing(&mut app);
    assert!(laid.is_some());
    assert_eq!(display, Display::Flex);
    app.insert_resource(ClassGraphReading::default());
    assert_eq!(standing(&mut app), (laid, Display::Flex));
    app.world_mut().resource_mut::<OrganizerClient>().abroad = None;
    assert_eq!(standing(&mut app), (None, Display::None));
}

#[test]
fn hours_are_told_at_a_glance() {
    assert_eq!(reading::hours(73_456_863_786), "73.5 billion hours");
}
