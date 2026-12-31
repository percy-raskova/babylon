//! What each number of hours would bring is what each crew weighed, and a press asks for it at the next meeting.

use super::{MembersHours, Stop};
use crate::observer::ObserverSession;
use crate::organizer::{members_hours, tests as organization, OrganizerClient};
use babylon_persistence::runtime_session::{
    HoldingCount, HoldingPage, OrganizationMemberId, OrganizerMeetingNotice,
};
use babylon_practice_contract::{
    OrganizerCare, OrganizerCrewWeighs, OrganizerMembersGive, OrganizerMembersHours,
    OrganizerSliceNotice,
};

fn member(byte: u8) -> OrganizationMemberId {
    OrganizationMemberId::from_bytes([byte; 32])
}

/// Three crews of 12, 5 and 40 households: the first stays at every number, the second at one hour, and the third leaves
/// over its dues alone.
pub(crate) fn ready() -> (OrganizerClient, ObserverSession) {
    let (mut client, session) = organization::ready();
    let crews = [(1, 12, 45), (2, 5, 25), (3, 40, 9)];
    let view = client.view.as_mut().expect("the fixture has a view");
    view.meeting = Some(OrganizerMeetingNotice {
        items: Vec::new(),
        struggle_hours_per_item: 2,
        hours_available: 16,
        slides: Vec::new(),
        split_threshold: 3,
        member_count: 3,
        detentions: Vec::new(),
        cold: Vec::new(),
        slices: crews
            .map(|(byte, households, _)| OrganizerSliceNotice {
                member: member(byte),
                household: [byte; 32],
                site_id: [4; 32],
                unit_id: [5; 32],
                households,
                joined_period: 1,
            })
            .to_vec(),
        left: Vec::new(),
        cadre: Vec::new(),
        learners: Vec::new(),
        can_learn: Vec::new(),
        full_time: Vec::new(),
        can_go_full_time: Vec::new(),
    });
    view.members_hours = Some(OrganizerMembersHours {
        gives: 1,
        most: 3,
        left_over: 46_224,
        left_over_to_doors: false,
        crews: crews
            .map(|(byte, _, brings_micros)| OrganizerCrewWeighs {
                member: member(byte),
                dues_micros: 10,
                hour_micros: 10,
                brings_micros,
            })
            .to_vec(),
    });
    (client, session)
}

/// What the game does with the order that a key of the control writes.
pub(crate) fn put_in_the_plan(
    client: &mut OrganizerClient,
    session: &ObserverSession,
    asked: OrganizerMembersGive,
) {
    assert!(
        members_hours::perform(client, session, asked),
        "{asked:?} can be asked"
    );
}

fn shown(client: &OrganizerClient, session: &ObserverSession) -> MembersHours {
    members_hours::members_hours(client, session).expect("the game has the rule")
}

fn asks(hours: u64, left_over_to_doors: bool) -> OrganizerMembersGive {
    OrganizerMembersGive {
        to: None,
        hours,
        left_over_to_doors,
    }
}

#[test]
fn each_number_says_what_comes_in_and_which_crews_leave_over_it() {
    let (client, session) = ready();
    let hours = shown(&client, &session);
    let stop = |hours, brings, crews, households| Stop {
        hours,
        brings,
        crews,
        households,
    };
    assert_eq!(
        hours.stops,
        [
            stop(0, 0, 1, 40),
            stop(1, 17, 1, 40),
            stop(2, 24, 2, 45),
            stop(3, 36, 2, 45),
        ]
    );
    assert_eq!(hours.asked, asks(1, false));
    assert_eq!(
        hours.standing(),
        "Now each member household gives 1 hour a turn. They keep the hours left over."
    );
    assert_eq!(
        hours.stops[2].leaves_words(),
        "2 crews leave with 45 households"
    );
}

#[test]
fn a_press_goes_with_the_next_command_and_the_number_that_stands_goes_with_none() {
    let (mut client, session) = ready();
    let ordered = |client: &OrganizerClient| {
        let view = client.view.as_ref().expect("the fixture has a view");
        super::super::meeting::order(client, view).members_give
    };
    assert_eq!(ordered(&client), []);
    let two = shown(&client, &session).give(2);
    assert!(members_hours::perform(&mut client, &session, two));
    assert_eq!(ordered(&client), [asks(2, false)]);
    let doors = shown(&client, &session).left_to(true);
    assert!(members_hours::perform(&mut client, &session, doors));
    assert_eq!(ordered(&client), [asks(2, true)], "one row sets both");
    let line = "At the next meeting: each member household gives 2 hours a turn. Hours left over go to doors.";
    assert_eq!(members_hours::plan_line(&client).as_deref(), Some(line));
    assert!(shown(&client, &session).drafted);
    assert!(members_hours::perform(
        &mut client,
        &session,
        asks(1, false)
    ));
    assert_eq!(ordered(&client), []);
    assert_eq!(members_hours::plan_line(&client), None);
}

#[test]
fn nobody_can_be_asked_for_more_than_the_game_lets_us_or_for_hours_at_one_place() {
    let (mut client, session) = ready();
    assert!(members_hours::enabled(&client, &session, asks(3, false)));
    assert!(!members_hours::perform(
        &mut client,
        &session,
        asks(4, false)
    ));
    let view = client.view.clone().expect("the fixture has a view");
    assert_eq!(members_hours::order(&client, &view), None);
}

#[test]
fn a_game_without_the_rule_and_a_turn_of_the_past_show_no_control() {
    let (mut client, mut session) = ready();
    session.viewed_tick -= 1;
    assert_eq!(members_hours::members_hours(&client, &session), None);
    session.viewed_tick += 1;
    client.view.as_mut().expect("a view").members_hours = None;
    assert_eq!(members_hours::members_hours(&client, &session), None);
}

#[test]
fn members_in_a_program_give_its_hours_and_the_control_says_so() {
    let (mut client, session) = ready();
    assert_eq!(shown(&client, &session).program, None);
    client.view.as_mut().expect("a view").care = Some(OrganizerCare {
        ordered: true,
        hours: 0,
        members: true,
    });
    let program = shown(&client, &session).program.expect("they give care");
    assert!(program.starts_with("Your members look after people"));
}

#[test]
fn the_hours_that_hold_the_county_stand_beside_all_that_were_given() {
    let (mut client, session) = ready();
    assert_eq!(shown(&client, &session).gave_words(), None);
    client.holding = Some(HoldingPage {
        period: session.viewed_tick,
        county: "26163".to_owned(),
        hours: HoldingCount {
            order: 564_640,
            movement: 826,
        },
        all_hours: Some(47_578),
        food: None,
        care: None,
        short_of_care: None,
        money: None,
    });
    assert_eq!(
        shown(&client, &session).gave_words().as_deref(),
        Some(
            "Last turn our members gave 47,578 hours to talks at work, tasks from our meetings and anti-imperialist \
             strikes. 826 of them count for holding Wayne County: those of members who are with the movement."
        )
    );
}
