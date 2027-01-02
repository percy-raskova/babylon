//! The members' hours sent to a prison (ADR452): a standing order that costs the organizer no hours. The hours go to
//! the people held or to their families, never to both and never to a workplace at the same time.

use babylon_practice_contract as practice_contract;
use practice_contract::{
    OrganizationWorkplace, OrganizerChoice, OrganizerConfig, OrganizerError, OrganizerMemberHours,
    OrganizerOutcome, OrganizerPeriodJournal, OrganizerPrisonHours, OrganizerPrisonTerms,
    OrganizerPrisonWork, OrganizerRefusal, OrganizerState, ResolvedOrganizerPeriod,
};

use super::{agitation, growth, slices};

const PRISONS: u16 = 27;

fn terms() -> OrganizerPrisonTerms {
    OrganizerPrisonTerms {
        names: (1..=PRISONS).map(|code| format!("Prison {code}")).collect(),
    }
}

fn config() -> OrganizerConfig {
    let mut config = growth::config(1);
    config.prisons = Some(terms());
    practice_contract::validate_organizer_config(&config).expect("a campaign with prisons");
    config
}

const fn send(prison: u16, to: OrganizerPrisonHours) -> OrganizerChoice {
    OrganizerChoice::SendToPrison {
        work: Some(OrganizerPrisonWork { prison, to }),
    }
}

const RECALL: OrganizerChoice = OrganizerChoice::SendToPrison { work: None };

#[test]
fn the_members_hours_go_to_a_prison_until_they_are_called_back() {
    let config = config();
    let (five, mut journal) = growth::joined(&config);
    let facts = growth::both(40);
    let workplace = OrganizationWorkplace {
        pools: &growth::POOLS,
        slices: &facts,
        strike_pay: &[],
        walked_out: &[],
        care: &[],
    };
    let next = |state: &OrganizerState,
                journal: &mut OrganizerPeriodJournal,
                choice|
     -> ResolvedOrganizerPeriod {
        slices::period_at(
            &config,
            state,
            journal,
            Some(&slices::choose(&config, state, choice)),
            &workplace,
        )
    };
    let study = OrganizerPrisonWork {
        prison: 3,
        to: OrganizerPrisonHours::Study,
    };
    let six = next(&five.state, &mut journal, send(study.prison, study.to));
    assert_eq!(
        six.journal.receipts[0].outcome,
        OrganizerOutcome::MembersSent
    );
    assert_eq!(six.journal.receipts[0].hours_spent, 0, "a standing order");
    assert_eq!(six.state.prison_work, Some(study));
    let met = six.journal.meeting.as_ref().expect("met");
    assert_eq!(met.member_contacts.len(), 1);
    assert_eq!(met.member_contacts[0].at_prison, Some(study));
    assert!(!met.member_contacts[0].at_doors);
    assert!(met.member_contacts[0].hours_given().expect("a count") > 0);
    assert!(
        met.invitations.iter().all(|row| row.slice.is_none()),
        "hours at a prison invite nobody at the workplace"
    );

    let seven = next(&six.state, &mut journal, OrganizerChoice::PauseStanding);
    let met = seven.journal.meeting.as_ref().expect("met");
    assert_eq!(
        met.member_contacts[0].at_prison,
        Some(study),
        "the order stands"
    );

    let families = OrganizerPrisonWork {
        to: OrganizerPrisonHours::Families,
        ..study
    };
    let eight = next(
        &seven.state,
        &mut journal,
        send(families.prison, families.to),
    );
    let met = eight.journal.meeting.as_ref().expect("met");
    assert_eq!(met.member_contacts[0].at_prison, Some(families));

    let nine = next(&eight.state, &mut journal, RECALL);
    assert_eq!(nine.state.prison_work, None);
    let met = nine.journal.meeting.as_ref().expect("met");
    assert_eq!(met.member_contacts[0].at_prison, None);
    practice_contract::validate_organizer_journal(&config, &nine.state, &journal)
        .expect("the state and its evidence validate together");
}

/// The members' hours go one way at a time: an order to common land ends the one to a prison, and the other way round.
#[test]
fn an_order_to_a_prison_and_one_to_common_land_end_each_other() {
    let mut config = config();
    config
        .organization
        .as_mut()
        .expect("the terms")
        .common_land_hours = 20;
    let (five, mut journal) = growth::joined(&config);
    let facts = growth::both(40);
    let workplace = OrganizationWorkplace {
        pools: &growth::POOLS,
        slices: &facts,
        strike_pay: &[],
        walked_out: &[],
        care: &[],
    };
    let next = |state: &OrganizerState, journal: &mut OrganizerPeriodJournal, choice| {
        let choice = slices::choose(&config, state, choice);
        slices::period_at(&config, state, journal, Some(&choice), &workplace)
    };
    let to_land = OrganizerChoice::SendMembers {
        to: OrganizerMemberHours::CommonLand,
    };
    let to_prison = send(3, OrganizerPrisonHours::Study);

    let mut state = five.state;
    for (choice, at_prison) in [(to_prison, true), (to_land, false), (to_prison, true)] {
        let period = next(&state, &mut journal, choice);
        state = period.state;
        assert_eq!(state.prison_work.is_some(), at_prison);
        assert_eq!(state.members_on_common_land, !at_prison);
        let met = period.journal.meeting.as_ref().expect("met");
        assert_eq!(met.member_contacts[0].at_prison.is_some(), at_prison);
        assert_eq!(met.member_contacts[0].on_common_land, !at_prison);
        practice_contract::validate_organizer_journal(&config, &state, &journal)
            .expect("the state and its evidence validate together");
    }
}

#[test]
fn an_order_names_a_prison_of_the_world_and_members_to_send() {
    let config = config();
    let (five, _) = growth::joined(&config);
    for prison in [0, PRISONS + 1] {
        assert_eq!(
            agitation::refusal(
                &config,
                &five.state,
                send(prison, OrganizerPrisonHours::Study)
            ),
            Some(OrganizerRefusal::InvalidCommand),
            "prison {prison} is none of the world's"
        );
    }
    assert_eq!(
        agitation::refusal(&config, &five.state, RECALL),
        Some(OrganizerRefusal::InvalidCommand),
        "nobody to call back"
    );
    assert_eq!(
        agitation::refusal(
            &config,
            &five.state,
            send(PRISONS, OrganizerPrisonHours::Families)
        ),
        None
    );
    let opening = agitation::at_period(&config, 3);
    assert_eq!(
        agitation::refusal(&config, &opening, send(1, OrganizerPrisonHours::Study)),
        Some(OrganizerRefusal::NoMemberToName)
    );
}

#[test]
fn a_world_without_a_prison_offers_no_order_and_writes_no_field_of_one() {
    let without = growth::config(1);
    let (five, _) = growth::joined(&without);
    assert_eq!(
        agitation::refusal(&without, &five.state, send(1, OrganizerPrisonHours::Study)),
        Some(OrganizerRefusal::PrisonWorkUnavailable)
    );
    for bytes in [
        practice_contract::encode_organizer_config(&without).expect("the config's bytes"),
        practice_contract::encode_organizer_state(&five.state).expect("the state's bytes"),
    ] {
        assert!(!bytes.windows(6).any(|window| window == b"prison"));
    }
    let mut none = without;
    none.prisons = Some(OrganizerPrisonTerms { names: Vec::new() });
    assert_eq!(
        practice_contract::validate_organizer_config(&none),
        Err(OrganizerError::InvalidConfig)
    );
}
