//! What the card says is on the picture beside it, and it says what the view may not tell.

use babylon_interface::theme::{InterfaceFonts, Theme};
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{CompanyId, FinalDemandPrincipalId};
use babylon_persistence::national_household_allocation::HouseholdBudgetKey;
use babylon_persistence::observer_reader::{
    Figure, FigureBook, FigureUnit, PullSource, SocialGroup, SocialPull,
};
use bevy::ecs::world::CommandQueue;
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use std::collections::BTreeMap;

use super::{Card, Names, Part, Question, Sources, Way, HIRED_SINCE};
use crate::class_graph::read;
use crate::classes::scene;
use crate::classes::standing::{tests as plates, Particle, Standing};
use crate::classes::topology::tests::{self as hours, BETTER, FOOD, LOWER, MILL, POWER, UNREAD};
use crate::classes::topology::{Board, Topology};
use crate::organizer::{OnTheRoll, OurHomes};
use crate::selection::{Selection, Thing};
use crate::test_support;

/// What a card is read out of, for either view.
struct Plate {
    board: Board,
    topology: Topology,
    roll: Vec<OnTheRoll>,
    homes: BTreeMap<FinalDemandPrincipalId, OurHomes>,
    members_give: Option<u64>,
}

fn full() -> Plate {
    Plate {
        board: hours::full_board(),
        topology: Topology::Full(Box::new(hours::whole())),
        roll: hours::roll(),
        homes: BTreeMap::new(),
        members_give: None,
    }
}

fn known() -> Plate {
    Plate {
        board: hours::known_board(),
        topology: Topology::Known(Box::new(hours::known())),
        roll: hours::roll(),
        homes: BTreeMap::new(),
        members_give: None,
    }
}

impl Plate {
    fn card(&self, selection: &Selection, question: Option<Question>) -> Card {
        let sources = Sources {
            board: &self.board,
            topology: &self.topology,
            roll: &self.roll,
            homes: &self.homes,
            spent: &[("Agitate", 4), ("Investigate", 1)],
            members_give: self.members_give,
            county: read::wayne(),
        };
        sources.card(selection, question)
    }

    fn of(&self, thing: Thing) -> Card {
        self.card(&picked(thing), None)
    }
}

fn picked(thing: Thing) -> Selection {
    let mut selection = Selection::default();
    selection.pick(thing, Some(county()));
    selection
}

fn county() -> CountyGeoid {
    read::wayne()
}

fn home(id: u8) -> FinalDemandPrincipalId {
    hours::home(id)
}

fn workplace(id: u8) -> Thing {
    Thing::Site(super::site_id(hours::site(id)))
}

/// A card as lines: "name: figure" for a row.
fn lines(card: &Card) -> Vec<String> {
    let mut lines = vec![card.heading.clone()];
    lines.extend(card.parts.iter().map(|part| {
        match part {
            Part::Says(words) => words.clone(),
            Part::Head(words) => format!("[{words}]"),
            Part::Row { name, figure, .. } => format!("{name}: {figure}"),
            Part::Ways(ways) => ways
                .iter()
                .map(|way| way.words())
                .collect::<Vec<_>>()
                .join(" "),
        }
    }));
    lines
}

fn leads_to(card: &Card) -> Vec<Names> {
    let names = card.parts.iter().filter_map(|part| match part {
        Part::Row { names, .. } => names.clone(),
        _ => None,
    });
    names.collect()
}

#[test]
fn with_nothing_picked_the_card_is_the_key_of_the_plate() {
    let key = full().card(&Selection::default(), None);
    assert_eq!(
        lines(&key),
        [
            "Where the hours of Wayne County went",
            "At work: 1,330 hours",
            "At home, unpaid: 900 hours",
            "To your organization: 5 hours",
            "Held back by strikes: 70 hours",
        ]
    );
    assert!(!key.of_a_pick, "there is nothing to let go of");
    let own = lines(&known().card(&Selection::default(), None));
    assert_eq!(
        own.last().map(String::as_str),
        Some("We know 1 of its 2 workplaces from the inside. Each of the others is a ring.")
    );
}

#[test]
fn a_group_says_what_it_gave_its_hours_to_and_who_it_is_tied_to() {
    let card = full().of(Thing::Group(home(LOWER)));
    assert_eq!(
        lines(&card),
        [
            "The lower-paid half",
            "Proletariat: 90 people",
            "Labor reserve: 10 people",
            "[What they gave their hours to]",
            "At work: 950 hours",
            "At home, unpaid: 600 hours",
            "To your organization: 5 hours",
            "Held back by strikes: 50 hours",
            "[Where they work]",
            "Food (private): 550 hours",
            "Workplaces in other counties: 300 hours",
            "Utilities (local government): 100 hours",
            "[Who they're tied to]",
            "better: Against each other",
            "Meet Collect Feed Strike",
        ]
    );
    let tie = Names::tie([home(LOWER), home(BETTER)], county());
    assert!(
        leads_to(&card).contains(&tie),
        "the tie opens the hours behind it"
    );
}

/// A group keeps the name it had as the game opened. One that began with nobody paid says how many have a job now, and
/// that they were hired since; no other group says so. No dollar of what the order pays it stands on two lines.
#[test]
fn a_group_that_began_unpaid_says_who_was_hired_since() {
    let figure = |amount, unit, book| Figure { amount, unit, book };
    let people = |amount| figure(amount, FigureUnit::Persons, FigureBook::Orientation);
    let pull = |from, dollars: u64| SocialPull {
        from,
        to: home(LOWER),
        figure: figure(
            dollars * 1_000_000,
            FigureUnit::MicroMoney,
            FigureBook::Classes,
        ),
    };
    let read = |budget, workers| {
        let mut plate = full();
        let Topology::Full(topology) = &mut plate.topology else {
            panic!("the full view");
        };
        topology.social.groups = vec![SocialGroup {
            home: home(LOWER),
            name: "lower".to_owned(),
            classes: Vec::new(),
            standing: [people(0); 4],
            unread: people(0),
            workers: figure(workers, FigureUnit::Workers, FigureBook::Workforce),
            hours: figure(0, FigureUnit::Hours, FigureBook::Classes),
            wages: figure(0, FigureUnit::MicroMoney, FigureBook::Classes),
        }];
        topology.social.pulls = vec![
            pull(PullSource::OrderBeyondLabour, 70),
            pull(PullSource::Company(CompanyId::from_bytes([1; 32])), 30),
            pull(PullSource::Company(CompanyId::from_bytes([2; 32])), 20),
            pull(PullSource::State, 9),
        ];
        topology.day.groups[0].budget = Some(budget);
        lines(&plate.of(Thing::Group(home(LOWER))))
    };
    let unpaid = read(HouseholdBudgetKey::NoEarnerNonowner, 6);
    let of = |line: &str| unpaid.iter().position(|told| told == line);
    assert_eq!(of("With a job: 6 people"), Some(3), "{unpaid:?}");
    assert_eq!(of(HIRED_SINCE), Some(4), "{unpaid:?}");
    let reaches = of("[What reaches them]").expect("what the order pays them");
    assert_eq!(
        unpaid[reaches + 1..reaches + 4],
        [
            "Pay past their own labor: $20",
            "Profit from companies: $50",
            "Public money: $9",
        ]
    );
    let none = read(HouseholdBudgetKey::NoEarnerNonowner, 0);
    assert!(none.contains(&"With a job: 0 people".to_owned()));
    let paid = read(HouseholdBudgetKey::EarningLowerPaidHalf, 6);
    assert!(paid.contains(&"With a job: 6 people".to_owned()));
    for told in [none, paid] {
        assert!(!told.contains(&HIRED_SINCE.to_owned()), "{told:?}");
    }
}

/// The class that most of a group is in colors its ball, and it is the first line of its card.
#[test]
fn the_first_class_on_a_groups_card_has_the_color_of_its_ball() {
    let standing = Standing::of(&plates::county());
    for (group, id) in [(LOWER, "lower"), (BETTER, "better"), (UNREAD, "unread")] {
        let card = full().of(Thing::Group(home(group)));
        let of = |particle: &&Particle| particle.id == id;
        let ball = standing.particles.iter().find(of).expect("it has a ball");
        let Some(Part::Row { ink, .. }) = card.parts.first() else {
            panic!("a class comes first on the card of {id}");
        };
        assert_eq!(*ink, Some(scene::class_colour(ball.class)), "{id}");
    }
}

/// The own view tells no hours at home of one group, and no workplace that it doesn't know.
#[test]
fn a_group_of_the_own_view_is_told_only_where_we_know_it() {
    let card = lines(&known().of(Thing::Group(home(LOWER))));
    assert_eq!(
        card[..7],
        [
            "The lower-paid half",
            "At work, where we know it: 550 hours",
            "To your organization: 5 hours",
            "Held back by strikes: 50 hours",
            "[Where they work]",
            "Food (private): 550 hours",
            "[Who they're tied to]",
        ]
    );
}

/// What a group's people are comes first, then who of them is with us, and then what their hours went to.
#[test]
fn a_group_of_ours_says_how_its_households_joined() {
    let mut plate = known();
    let ours = OurHomes {
        at_work: 3,
        through_care: 12,
    };
    plate.homes.insert(home(LOWER), ours);
    let card = lines(&plate.of(Thing::Group(home(LOWER))));
    assert_eq!(
        card[..6],
        [
            "The lower-paid half",
            "[In your organization]",
            "Joined at work: 3 households",
            "Joined through our care: 12 homes",
            "[What they gave their hours to]",
            "At work, where we know it: 550 hours",
        ]
    );
    let other = lines(&plate.of(Thing::Group(home(BETTER))));
    assert!(!other.contains(&"[In your organization]".to_owned()));
}

#[test]
fn a_tie_reads_out_the_hours_behind_it() {
    let mut selection = picked(Thing::Group(home(LOWER)));
    selection.follow(home(BETTER));
    let card = full().card(&selection, None);
    let read = lines(&card);
    assert_eq!(read[0], "Against each other");
    for line in [
        "Given together: 40 hours",
        "Given against each other: 100 hours",
        "[The hours behind it]",
        "Strike at Food (private), periods 4 to 5",
        "The lower-paid half: 120 held back",
        "better: 20 held back, 60 worked through it",
    ] {
        assert!(read.contains(&line.to_owned()), "{line} in {read:#?}");
    }
    assert!(
        read.iter().any(|line| line
            .starts_with("better own part of the companies where the lower-paid half work")),
        "{read:#?}"
    );
    let back = Names::of(Thing::Group(home(LOWER)), county());
    assert!(
        leads_to(&card).contains(&back),
        "both of its ends can be pressed"
    );
    // A pair with no tie leads back to the group.
    selection.pick(Thing::Group(home(LOWER)), None);
    selection.follow(home(UNREAD));
    assert_eq!(full().card(&selection, None).heading, "The lower-paid half");
}

#[test]
fn a_workplace_says_whose_hours_it_has_who_is_out_and_who_is_ours() {
    let card = lines(&full().of(workplace(FOOD)));
    assert_eq!(
        card,
        [
            "Food (private)",
            "Given to it: 630 hours",
            "Held back by a strike: 70 hours",
            "[Who gives them]",
            "The lower-paid half: 550 hours",
            "better: 80 hours",
            "[Who is out]",
            "The lower-paid half: 50 hours",
            "better: 20 hours",
            "3 households are there with us. Everybody would walk out for 10%.",
            "Meet Collect Feed Strike",
        ]
    );
}

#[test]
fn a_workplace_we_know_nothing_of_gets_no_number() {
    let card = known().of(workplace(POWER));
    let read = lines(&card);
    assert_eq!(read[0], "Utilities (local government)");
    assert!(
        read[1].starts_with("Nobody of ours works there"),
        "{read:?}"
    );
    assert_eq!(card.parts[1], Part::Ways(vec![Way::Meet]));
    assert!(!read.concat().chars().any(|letter| letter.is_ascii_digit()));
    let elsewhere = lines(&full().of(workplace(MILL)));
    assert_eq!(elsewhere[0], "Not on this plate");
}

#[test]
fn the_organization_says_who_gives_it_hours_and_what_they_went_to() {
    assert_eq!(
        lines(&full().of(Thing::Organization)),
        [
            "Your organization",
            "Given to it: 5 hours",
            "The county's hours at work: 1,330 hours",
            "[Who gives them]",
            "The lower-paid half: 5 hours",
            "[What your organizers did]",
            "Agitate: 4 hours",
            "Investigate: 1 hour",
            "Meet Collect Feed Strike",
        ]
    );
}

#[test]
fn the_organization_says_what_it_asks_of_its_members_where_the_game_lets_it_ask() {
    let mut plate = known();
    let asks = "Each member household, a turn: 2 hours".to_owned();
    assert!(!lines(&plate.of(Thing::Organization)).contains(&asks));
    plate.members_give = Some(2);
    let card = plate.of(Thing::Organization);
    assert!(lines(&card).contains(&asks));
    assert_eq!(card.parts.last(), Some(&Part::Ways(vec![Way::Hours])));
}

/// Having somebody is needed for everybody: whatever answers the second question answers the first.
#[test]
fn everybody_is_somebody_and_each_answer_can_be_pressed() {
    let mut plate = full();
    let answers =
        |plate: &Plate, question| leads_to(&plate.card(&Selection::default(), Some(question)));
    let at = |id: u8| Names::workplace([id; 32], county());
    assert_eq!(answers(&plate, Question::Someone), [at(FOOD)]);
    assert_eq!(answers(&plate, Question::Everybody), [at(FOOD)]);
    plate.roll[0].everybody_at = None;
    plate.roll[1].everybody_at = Some(2);
    assert_eq!(answers(&plate, Question::Someone), [at(FOOD)]);
    assert_eq!(
        answers(&plate, Question::Everybody),
        [],
        "nobody of ours is at the power works to call them"
    );
    let empty = lines(&plate.card(&Selection::default(), Some(Question::Everybody)));
    assert_eq!(empty[1], "Nowhere yet.");
    plate.roll.clear();
    let past = lines(&plate.card(&Selection::default(), Some(Question::Someone)));
    assert!(
        past[1].starts_with("Only our own books tell that"),
        "{past:?}"
    );
}

/// How `card` is laid out in a room of 700 pixels: the heights of the card and its heading, and where its first line
/// starts under the top of the card.
fn laid(card: &Card) -> [f32; 3] {
    let (mut app, font) = test_support::ui_text_app();
    let fonts = InterfaceFonts {
        body: font.clone(),
        display: font.clone(),
        ..InterfaceFonts::default()
    };
    let root = app
        .world_mut()
        .spawn(Node {
            width: px(900),
            height: px(700),
            ..Node::default()
        })
        .id();
    let mut queue = CommandQueue::default();
    let mut commands = Commands::new(&mut queue, app.world());
    let [_, sheet] = super::lay(&mut commands, root, card, Theme::play(), &fonts);
    queue.apply(app.world_mut());
    for _ in 0..3 {
        app.update();
    }
    let height = |entity| {
        app.world()
            .get::<ComputedNode>(entity)
            .expect("laid out")
            .size()
            .y
    };
    let at = |entity| {
        let place = app
            .world()
            .get::<UiGlobalTransform>(entity)
            .expect("placed");
        place.translation.y - height(entity) / 2.0
    };
    let parts: Vec<_> = app
        .world()
        .get::<Children>(sheet)
        .expect("parts")
        .iter()
        .collect();
    [height(sheet), height(parts[0]), at(parts[1]) - at(sheet)]
}

/// The heading of a card with more lines than its room holds keeps its height, and the card ends where its room does.
#[test]
fn a_long_card_scrolls_under_a_whole_heading() {
    let of_lines = |lines| Card {
        heading: "The better-paid 40%".to_owned(),
        parts: vec![Part::Says("And 25 more places.".to_owned()); lines],
        of_a_pick: true,
    };
    let [short, heading, first] = laid(&of_lines(3));
    assert!(heading > 20.0 && first > heading, "{heading} {first}");
    let [long, same, below] = laid(&of_lines(80));
    assert_eq!([same, below], [heading, first]);
    assert!(short < 200.0, "{short}");
    assert_eq!(long, 700.0 - super::CARD_CORNER - super::CARD_CLEARS);
}
