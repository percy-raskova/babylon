//! Cadre who live off the organization (ADR505, the Director's pick of 2026-12-25): taken off the job and fed, they give
//! the organization the job's hours; when the money runs out they look for work, and stay cadre.

use std::collections::BTreeSet;

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    MemberRole, OffTheJob, OrganizationMemberId, OrganizerError, OrganizerFullTimeRow,
    OrganizerFullTimeTurn, OrganizerMeetingOrder, OrganizerMeetingReceipt, OrganizerRefusal,
};

use super::cadre::{Game, JOB_HOURS};
use super::organization;
use super::slices::PAY_A_HOUSEHOLD;

fn take_off(member: OrganizationMemberId) -> OrganizerMeetingOrder {
    OrganizerMeetingOrder {
        full_time: BTreeSet::from([member]),
        ..OrganizerMeetingOrder::default()
    }
}

fn send_back(member: OrganizationMemberId) -> OrganizerMeetingOrder {
    OrganizerMeetingOrder {
        back_to_work: BTreeSet::from([member]),
        ..OrganizerMeetingOrder::default()
    }
}

fn now(game: &Game, id: OrganizationMemberId) -> Option<OffTheJob> {
    game.members()
        .find(|member| member.id == id)
        .expect("on the roster")
        .off_the_job
}

fn met(game: &Game) -> &OrganizerMeetingReceipt {
    game.journal
        .latest()
        .expect("a period")
        .meeting
        .as_ref()
        .expect("met")
}

/// The hours `id` gave the organization in the last period: its assigned ones and those it met people in.
fn hours_given(game: &Game, id: OrganizationMemberId) -> (u64, u64) {
    let assigned = met(game)
        .assigned_work
        .iter()
        .filter(|row| row.member == id)
        .map(|row| row.delivered_hours)
        .sum();
    let meeting = met(game)
        .member_contacts
        .iter()
        .flat_map(|row| &row.hours)
        .filter(|row| row.member == id)
        .map(|row| row.hours)
        .sum();
    (assigned, meeting)
}

fn worked(id: OrganizationMemberId) -> OrganizerFullTimeRow {
    OrganizerFullTimeRow {
        member: id,
        turn: OrganizerFullTimeTurn::Worked,
        hours: JOB_HOURS,
        keep_micros: PAY_A_HOUSEHOLD,
    }
}

/// Taken off the job in one turn, they give the job's hours from the next: two the organization assigns, the rest
/// meeting people where their crew works. Before that they gave two.
#[test]
fn a_cadre_off_the_job_gives_the_organization_the_hours_of_the_job() {
    let mut game = Game::new();
    let cadre = game.bring_up_a_cadre();
    game.quiet_turn();
    assert_eq!(hours_given(&game, cadre), (organization::ASSIGNED_HOURS, 0));
    game.play(take_off(cadre));
    let began = game.state.period + 1;
    assert_eq!(
        now(&game, cadre),
        Some(OffTheJob::FullTime { since: began })
    );
    assert_eq!(
        met(&game).full_time,
        [],
        "they still had their job this turn"
    );
    assert_eq!(hours_given(&game, cadre), (organization::ASSIGNED_HOURS, 0));
    let before = met(&game)
        .member_contacts
        .iter()
        .map(|row| row.households_reached)
        .sum::<u64>();

    game.quiet_turn();
    assert_eq!(met(&game).full_time, [worked(cadre)]);
    assert_eq!(
        hours_given(&game, cadre),
        (
            organization::ASSIGNED_HOURS,
            JOB_HOURS - organization::ASSIGNED_HOURS
        ),
        "every hour of the job once, and no more"
    );
    let after = met(&game)
        .member_contacts
        .iter()
        .map(|row| row.households_reached)
        .sum::<u64>();
    assert_eq!(
        after - before,
        (JOB_HOURS - organization::ASSIGNED_HOURS) / 2
    );
    assert_eq!(game.cadre(), vec![cadre]);
}

/// The money runs out: that turn they look for work, and the next they are on the job again and give two hours. They
/// stay cadre, and can be taken off the job again.
#[test]
fn a_cadre_whose_keep_is_not_paid_looks_for_work_and_stays_cadre() {
    let mut game = Game::new();
    let cadre = game.bring_up_a_cadre();
    game.play(take_off(cadre));
    game.quiet_turn();
    game.money = false;
    game.quiet_turn();
    assert_eq!(
        met(&game).full_time,
        [OrganizerFullTimeRow {
            turn: OrganizerFullTimeTurn::MoneyRanOut,
            keep_micros: 0,
            ..worked(cadre)
        }]
    );
    assert_eq!(
        hours_given(&game, cadre),
        (organization::ASSIGNED_HOURS, 0),
        "they looked for work with the rest"
    );
    assert_eq!(now(&game, cadre), None);
    assert_eq!(game.cadre(), vec![cadre]);
    game.quiet_turn();
    assert_eq!(met(&game).full_time, []);
    assert_eq!(hours_given(&game, cadre), (organization::ASSIGNED_HOURS, 0));
    game.money = true;
    game.play(take_off(cadre));
    game.quiet_turn();
    assert_eq!(met(&game).full_time, [worked(cadre)]);
}

/// Sent back by the organization, they finish the turn, look for work in the next and are on the job after it.
#[test]
fn a_cadre_sent_back_spends_a_turn_looking_for_work() {
    let mut game = Game::new();
    let cadre = game.bring_up_a_cadre();
    game.play(take_off(cadre));
    game.play(send_back(cadre));
    assert_eq!(
        met(&game).full_time,
        [worked(cadre)],
        "the turn was paid for"
    );
    let looks = game.state.period + 1;
    assert_eq!(now(&game, cadre), Some(OffTheJob::Looking { since: looks }));
    game.quiet_turn();
    assert_eq!(
        met(&game).full_time[0].turn,
        OrganizerFullTimeTurn::LookedForWork
    );
    assert_eq!(hours_given(&game, cadre), (organization::ASSIGNED_HOURS, 0));
    assert_eq!(now(&game, cadre), None);
    assert_eq!(game.cadre(), vec![cadre]);
}

/// While a force holds them the organization feeds the household for no hours. Once they are out they work for it again.
#[test]
fn a_cadre_who_is_held_is_fed_for_no_hours_and_works_again_when_free() {
    let mut game = Game::new();
    let cadre = game.bring_up_a_cadre();
    game.play(take_off(cadre));
    game.quiet_turn();
    let taken = game.state.period + 1;
    // First a force holds them, then a street fight takes them.
    game.held.insert(cadre, (taken, taken + 1));
    game.taken.insert(cadre, (taken + 1, taken + 2));
    for _ in 0..2 {
        game.quiet_turn();
        assert_eq!(
            met(&game).full_time,
            [OrganizerFullTimeRow {
                turn: OrganizerFullTimeTurn::Held,
                ..worked(cadre)
            }]
        );
        assert_eq!(hours_given(&game, cadre), (0, 0));
    }
    game.quiet_turn();
    assert_eq!(met(&game).full_time, [worked(cadre)]);
}

/// Only a cadre on the job can be taken off it, and only one the organization feeds can be sent back.
#[test]
fn only_cadre_can_live_off_the_organization() {
    let mut game = Game::new();
    let refused = |game: &Game, order| {
        assert_eq!(
            game.admit(order)
                .expect_err("the order names the wrong person"),
            OrganizerError::Refused(OrganizerRefusal::InvalidCommand)
        );
    };
    let crew = game.crew();
    refused(&game, take_off(crew));
    let learner = game.name_from_the_crew();
    refused(&game, take_off(learner));
    let organizer = game
        .members()
        .find(|member| member.role == MemberRole::Organizer)
        .expect("the organizer")
        .id;
    refused(&game, take_off(organizer));
    game.fight_with(learner);
    while game.cadre().is_empty() {
        game.quiet_turn();
    }
    refused(&game, send_back(learner));
    assert!(practice_contract::can_go_full_time(
        &game.state.organization.as_ref().expect("the book").roster,
        learner
    ));
    game.play(take_off(learner));
    refused(&game, take_off(learner));
    game.play(send_back(learner));
    refused(&game, take_off(learner));
    refused(&game, send_back(learner));
}

/// An order that touches nobody's job is written as it was before anyone could leave one.
#[test]
fn an_order_and_a_roster_with_everyone_on_the_job_keep_their_bytes() {
    let order = serde_json::to_string(&OrganizerMeetingOrder::default()).expect("written");
    assert_eq!(order, r#"{"struggle":[]}"#);
    let game = Game::new();
    let state = serde_json::to_string(&game.state).expect("written");
    assert!(!state.contains("off_the_job"));
}
