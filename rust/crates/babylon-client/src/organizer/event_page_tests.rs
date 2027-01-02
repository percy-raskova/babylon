//! The event page's words in god mode and outside it.
use crate::navigation::GodMode;
use crate::organizer::event_page::{self, PeriodRecord};
use babylon_persistence::{CampaignActor, CampaignNames, CampaignWorkplace};
use babylon_practice_contract::{
    CausalEvent, DecisionKind, EventActor, EventCause, EventCost, EventDecision, EventDraw,
    EventId, EventKind, EventPractice, EventTarget, GridCell, OrganizerStrikeTerms, PeriodEvents,
    PracticeId,
};
use serde_json::json;

const ORDER: [u8; 32] = [0x0a; 32];
const HOUSEHOLD: [u8; 32] = [0x0b; 32];
const UNREAD: [u8; 32] = [0x0c; 32];

fn act(ordinal: u32, causes: Vec<EventCause>) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::Organization(7)),
        cell: Some(GridCell {
            row: GridCell::ROW_PROJECT_POWER,
            column: GridCell::COLUMN_POPULATION,
        }),
        practice: Some(EventPractice::Practice(PracticeId::Organize)),
        target: Some(EventTarget::Households),
        site: None,
        causes,
        draws: vec![EventDraw {
            slot: "meeting/attendance".into(),
            value: 41,
        }],
        writes: vec![],
        cost: EventCost {
            hours: 4,
            money_micros: 2_500_000,
        },
        period: 3,
        ordinal,
    }
}

fn outcome(ordinal: u32, causes: Vec<EventCause>, written: &str) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes,
        draws: vec![],
        writes: vec![written.into()],
        cost: EventCost::default(),
        period: 3,
        ordinal,
    }
}

/// An ordered act, its outcome, and a household's join that an earlier period's event prompted.
fn period() -> PeriodEvents {
    let earlier = EventId([0xee; 32]);
    let ordered = act(0, vec![EventCause::Decision(ORDER)]);
    let reinforced = outcome(
        1,
        vec![EventCause::Event(ordered.event_id())],
        "organizer/Reinforced",
    );
    let joined = outcome(
        2,
        vec![
            EventCause::Event(earlier),
            EventCause::Decision(HOUSEHOLD),
            EventCause::Decision(UNREAD),
        ],
        "organization/Joined",
    );
    let order = EventDecision::from_body(
        ORDER,
        DecisionKind::OrganizerCommitment,
        &json!({
            "command": {"choice": "reinforce", "meeting": {"struggle": []}},
            "resolves_period": 3,
            "commitment_id": ORDER,
        }),
    )
    .expect("a JSON body");
    let weighing = EventDecision::from_body(
        HOUSEHOLD,
        DecisionKind::OrganizationMembership,
        &json!({
            "decision": "join",
            "pay_per_period_micros": "812000000",
            "brought_micros": "40000000",
            "odds": {"join": 3, "stay_out": 1},
            "ranking": ["join", "stay_out"],
        }),
    )
    .expect("a JSON body");
    PeriodEvents::try_new_citing(
        3,
        [babylon_practice_contract::EarlierEvent {
            id: earlier,
            period: 2,
        }],
        vec![ordered, reinforced, joined],
        // The body of UNREAD is left out, as a read that did not find it leaves it out.
        vec![order, weighing],
    )
    .expect("a lawful period")
}

const NO_NAMES: &CampaignNames = &CampaignNames {
    actors: vec![],
    workplaces: vec![],
};

fn record(period: &PeriodEvents) -> PeriodRecord<'_> {
    named(period, NO_NAMES)
}

fn named<'a>(period: &'a PeriodEvents, names: &'a CampaignNames) -> PeriodRecord<'a> {
    PeriodRecord {
        period: period.period(),
        events: period.events(),
        decisions: period.decisions(),
        names,
    }
}

#[test]
fn the_list_gives_each_event_its_ordinal_kind_actor_cell_practice_writes_and_cost() {
    let period = period();
    for god_mode in [GodMode::On, GodMode::Off] {
        let text = event_page::list(&record(&period), god_mode);
        for words in [
            "Events of period 3 · 3 recorded",
            "#0 · Act · Organization 7 · Organize · to the county's households · Project power / Population · 4 hours · $2.50",
            "#1 · Outcome · wrote organizer/Reinforced",
            "#2 · Outcome · wrote organization/Joined",
        ] {
            assert!(text.contains(words), "{god_mode:?}: {words:?} in {text}");
        }
    }
}

#[test]
fn a_period_with_no_event_says_so() {
    let empty = PeriodEvents::empty(9);
    assert_eq!(
        event_page::page(&record(&empty), None, GodMode::On),
        "No event was recorded in period 9."
    );
}

#[test]
fn a_cited_event_is_shown_by_its_summary_and_an_earlier_one_is_named_as_earlier() {
    let period = period();
    for god_mode in [GodMode::On, GodMode::Off] {
        let outcome = event_page::event_detail(&record(&period), 1, god_mode).expect("event 1");
        assert!(
            outcome.contains("after #0 · Act · Organization 7 · Organize"),
            "{outcome}"
        );
        let joined = event_page::event_detail(&record(&period), 2, god_mode).expect("event 2");
        assert!(
            joined.contains("after an event of an earlier period"),
            "{joined}"
        );
    }
    assert_eq!(
        event_page::event_detail(&record(&period), 3, GodMode::On),
        None
    );
}

#[test]
fn outside_god_mode_a_decision_is_its_kind_only() {
    let period = period();
    let text = event_page::page(&record(&period), None, GodMode::Off);
    for words in [
        "decided by an accepted organizer order",
        "decided by a household's own decision on its membership",
        "It shows no formula and never says why an actor chose.",
    ] {
        assert!(text.contains(words), "{words:?} in {text}");
    }
    for hidden in [
        "GOD MODE",
        "odds",
        "ranking",
        "pay_per_period_micros",
        "812000000",
        "reinforce",
        "resolves_period",
        "0a0a0a0a",
        "eeeeeeee",
        "meeting/attendance",
        "draw",
    ] {
        assert!(!text.contains(hidden), "{hidden:?} leaks into {text}");
    }
}

#[test]
fn god_mode_adds_the_decision_body_the_draws_and_the_identities() {
    let period = period();
    let text = event_page::page(&record(&period), None, GodMode::On);
    for words in [
        "GOD MODE · decision bodies, draws and identities are shown.",
        "decided by an accepted organizer order · decision 0a0a0a0a",
        "command.choice · reinforce",
        "command.meeting.struggle · none",
        "resolves_period · 3",
        "commitment_id · 0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a",
        "decided by a household's own decision on its membership · decision 0b0b0b0b",
        "pay_per_period_micros · 812000000",
        "brought_micros · 40000000",
        "odds.join · 3",
        "odds.stay_out · 1",
        "ranking[0] · join",
        "ranking[1] · stay_out",
        "decision 0c0c0c0c\n    The decision's body was not read.",
        "after an event of an earlier period · event eeeeeeee",
        "draw meeting/attendance · 41",
    ] {
        assert!(text.contains(words), "{words:?} in {text}");
    }
}

#[test]
fn a_selected_event_shows_only_its_own_causes() {
    let period = period();
    let text = event_page::page(&record(&period), Some(1), GodMode::On);
    assert!(text.contains("#2 · Outcome · wrote organization/Joined"));
    assert!(text.contains("after #0 · Act · Organization 7 · Organize"));
    assert!(!text.contains("odds.join"), "{text}");
    let none = event_page::page(&record(&period), Some(8), GodMode::On);
    assert!(none.contains("Period 3 holds no event #8."), "{none}");
}

#[test]
fn an_act_outside_the_grid_and_the_other_actors_have_words() {
    let mut police = act(0, vec![EventCause::Decision(ORDER)]);
    police.actor = Some(EventActor::StateApparatus(12));
    police.cell = None;
    police.practice = None;
    police.target = Some(EventTarget::Households);
    police.site = Some(0x0872_a107_2bff_ffff);
    police.draws.clear();
    let mut business = act(1, vec![EventCause::Decision(ORDER)]);
    business.actor = Some(EventActor::Business([0xab; 32]));
    business.practice = Some(EventPractice::TreeNode([0xcd; 32]));
    business.target = business.actor.map(EventTarget::Actor);
    business.cell = None;
    let period = PeriodEvents::try_new(3, vec![police, business], vec![]).expect("lawful");
    for (god_mode, words) in [
        (
            GodMode::Off,
            [
                "#0 · Act · State apparatus 12 · an act outside the grid · to the households there · 4 hours · $2.50",
                "#1 · Act · A business · adopts a line of doctrine · 4 hours · $2.50",
            ],
        ),
        (
            GodMode::On,
            [
                "#0 · Act · State apparatus 12 · an act outside the grid · to the households there · site 872a1072bffffff · 4 hours · $2.50",
                "#1 · Act · The owners of workplace abababab · adopts tree node cdcdcdcd · 4 hours · $2.50",
            ],
        ),
    ] {
        let text = event_page::list(&record(&period), god_mode);
        for line in words {
            assert!(text.contains(line), "{god_mode:?}: {line:?} in {text}");
        }
    }
}

#[test]
fn an_act_names_who_acted_and_to_whom_by_the_campaigns_own_names() {
    let collective = EventActor::Organization(7);
    let police = EventActor::StateApparatus(12);
    let shop = OrganizerStrikeTerms {
        site_id: [0x51; 32],
        unit_id: [0x52; 32],
    };
    let names = CampaignNames {
        actors: vec![
            CampaignActor {
                actor: collective,
                name: "Wayne Organizing Collective".into(),
            },
            CampaignActor {
                actor: police,
                name: "City PD".into(),
            },
        ],
        workplaces: vec![CampaignWorkplace {
            workplace: shop,
            name: "Harbor Foods".into(),
        }],
    };
    let done = |ordinal, actor, practice, target| CausalEvent {
        actor: Some(actor),
        practice,
        target: Some(target),
        ..act(ordinal, vec![EventCause::Decision(ORDER)])
    };
    let detention = Some(EventPractice::TreeNode([0xcd; 32]));
    let member = EventTarget::Member {
        organization: 7,
        member: [0x0d; 32],
    };
    let elsewhere = EventTarget::Workplace {
        site_id: [0x61; 32],
        unit_id: [0x52; 32],
    };
    let engage = Some(EventPractice::Practice(PracticeId::Damage));
    let events = vec![
        done(0, police, None, shop.into()),
        done(1, police, detention, member),
        done(2, collective, engage, EventTarget::Actor(police)),
        done(3, collective, None, EventTarget::Actor(collective)),
        done(4, collective, None, elsewhere),
    ];
    let period = PeriodEvents::try_new(3, events, vec![]).expect("lawful");
    let text = event_page::list(&named(&period, &names), GodMode::On);
    for words in [
        "#0 · Act · City PD · a visit · at Harbor Foods · ",
        "#1 · Act · City PD · acts by tree node cdcdcdcd · to member 0d0d0d0d of Wayne Organizing Collective · ",
        "#2 · Act · Wayne Organizing Collective · Damage · to City PD · ",
        "#3 · Act · Wayne Organizing Collective · an act outside the grid · Project power",
        "#4 · Act · Wayne Organizing Collective · an act outside the grid · at workplace 61616161 · ",
    ] {
        assert!(text.contains(words), "{words:?} in {text}");
    }
    // Without god mode the same events keep their names and lose their codes.
    let text = event_page::list(&named(&period, &names), GodMode::Off);
    for words in [
        "#1 · Act · City PD · acts by a line of doctrine · to a member of Wayne Organizing Collective · ",
        "#4 · Act · Wayne Organizing Collective · an act outside the grid · at a workplace · ",
    ] {
        assert!(text.contains(words), "{words:?} in {text}");
    }
}

#[test]
fn an_employers_acts_say_what_it_did_and_where() {
    let shop = OrganizerStrikeTerms {
        site_id: [0x51; 32],
        unit_id: [0x52; 32],
    };
    let company = EventActor::Organization(70);
    let owners = EventActor::Business(shop.site_id);
    let names = CampaignNames {
        actors: vec![CampaignActor {
            actor: company,
            name: "Retail · National 1".into(),
        }],
        workplaces: vec![CampaignWorkplace {
            workplace: shop,
            name: "Harbor Foods".into(),
        }],
    };
    let done = |ordinal, actor, write: &str| CausalEvent {
        actor: Some(actor),
        practice: None,
        target: Some(shop.into()),
        writes: vec![write.to_owned()],
        ..act(ordinal, vec![EventCause::Decision(ORDER)])
    };
    let events = vec![
        done(0, company, "pay-fight/GaveWay/51/52"),
        done(1, owners, "pay-fight/Refused/51/52/4/5"),
        done(2, owners, "business/raised-pay"),
        done(3, company, "business/closed-workplace/12"),
        done(4, company, "business/reopened-workplace"),
    ];
    let period = PeriodEvents::try_new(3, events, vec![]).expect("lawful");
    let text = event_page::list(&named(&period, &names), GodMode::Off);
    for words in [
        "#0 · Act · Retail · National 1 · gives way to the strike · at Harbor Foods · ",
        "#1 · Act · The owners of Harbor Foods · refuses what the strike asks · at Harbor Foods · ",
        "#2 · Act · The owners of Harbor Foods · raises pay · at Harbor Foods · ",
        "#3 · Act · Retail · National 1 · closes the workplace · at Harbor Foods · ",
        "#4 · Act · Retail · National 1 · opens the workplace again · at Harbor Foods · ",
    ] {
        assert!(text.contains(words), "{words:?} in {text}");
    }
}
