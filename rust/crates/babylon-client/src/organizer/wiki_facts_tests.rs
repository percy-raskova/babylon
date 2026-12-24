//! What the wiki takes from the organizer's view, and what it never takes.

use babylon_persistence::runtime_session::{
    OrganizerStrikeCall, OrganizerStrikeNotice, OrganizerStrikePay,
};
use babylon_persistence::{ArchivePageRef, ArchiveSubjectKind};
use babylon_practice_contract::{
    OrganizerCountyWorkplace, OrganizerStateNodeUse, OrganizerStrikeAskForecast,
    OrganizerStrikeForecast, OrganizerStrikeFund, OrganizerStrikeFundFlows, OrganizerStrikeTerms,
    TreeNodeId,
};

use uuid::Uuid;

use super::AGENCY_NAME;
use crate::organizer::{tests, wiki_facts};
use crate::wiki::card::{AgencyVisit, MethodUse, OrganizerKnowledge};

fn subject(kind: ArchiveSubjectKind, id: &str) -> ArchivePageRef {
    ArchivePageRef::try_new(kind, id.to_owned())
        .expect("the authored fixture satisfies the constructor invariants")
}

fn elsewhere() -> OrganizerStrikeTerms {
    OrganizerStrikeTerms {
        site_id: [0xa1; 32],
        unit_id: [0xa2; 32],
    }
}

fn ask(
    asked_steps: u16,
    year_of_ask_micros: i128,
    wins_after: Option<u32>,
) -> OrganizerStrikeAskForecast {
    OrganizerStrikeAskForecast {
        asked_steps,
        year_of_ask_micros,
        periods_needed: wins_after,
        struck_without_fund: 1,
        struck_with_fund: 3,
        deciders: Vec::new(),
        periods: Vec::new(),
        wins_after,
        wins_after_full_only: wins_after,
    }
}

fn forecast(workplace: OrganizerStrikeTerms, lost_profit_micros: i128) -> OrganizerStrikeForecast {
    OrganizerStrikeForecast {
        workplace,
        rate_micros_per_hour: 20_000_000,
        hours: 400,
        strikers_pay_micros: 8_000_000_000,
        lost_profit_micros,
        lost_usual_profit_micros: lost_profit_micros,
        finished_goods_bps: None,
        unstruck_periods: 13,
        employer_count_micros: 0,
        asks: vec![
            ask(1, 1_000_000_000, Some(1)),
            ask(2, 2_000_000_000, Some(3)),
        ],
    }
}

#[test]
fn a_visit_the_view_does_not_disclose_names_no_agency() {
    let (mut client, session) = tests::ready();
    let mut foreign = tests::encounter_fixture();
    foreign.controlled_actor_id = 77;
    let mut later = tests::encounter_fixture();
    later.resolve_period = 4;
    client.city_pd_encounters = vec![foreign, later];
    assert_eq!(
        wiki_facts::known(
            &client,
            &session,
            &subject(ArchiveSubjectKind::Agency, "94"),
            3
        ),
        OrganizerKnowledge::SubjectNotHeld
    );
}

#[test]
fn the_agency_record_is_the_methods_used_the_visits_and_the_detentions() {
    let (mut client, session) = tests::ready();
    client.city_pd_encounters = vec![tests::encounter_fixture()];
    let view = client.view.as_mut().expect("the fixture has a view");
    view.state_nodes_used = vec![OrganizerStateNodeUse {
        node: TreeNodeId::new("observe-public-activity").expect("a valid slug"),
        first_period: 2,
    }];
    let OrganizerKnowledge::Agency(facts) = wiki_facts::known(
        &client,
        &session,
        &subject(ArchiveSubjectKind::Agency, "94"),
        3,
    ) else {
        panic!("the view holds the agency of its visit");
    };
    assert_eq!(
        facts.methods,
        vec![MethodUse {
            name: "Observe public activity".into(),
            first_period: 2
        }]
    );
    assert_eq!(
        facts.visits,
        vec![AgencyVisit {
            period: 2,
            place: "Fixture workplace".into()
        }]
    );
    assert_eq!(
        facts.detentions, None,
        "the fixture campaign keeps no organization book"
    );
}

#[test]
fn an_agency_the_organization_has_not_met_is_not_held() {
    let (mut client, session) = tests::ready();
    client.city_pd_encounters = vec![tests::encounter_fixture()];
    assert_eq!(
        wiki_facts::known(
            &client,
            &session,
            &subject(ArchiveSubjectKind::Agency, "95"),
            3
        ),
        OrganizerKnowledge::SubjectNotHeld,
        "another agency's page takes nothing from City PD's record"
    );
}

#[test]
fn a_page_of_another_period_or_campaign_gets_no_view() {
    let (mut client, session) = tests::ready();
    client.city_pd_encounters = vec![tests::encounter_fixture()];
    let agency = subject(ArchiveSubjectKind::Agency, "94");
    assert_eq!(
        wiki_facts::known(&client, &session, &agency, 2),
        OrganizerKnowledge::NoView,
        "the view is of period 3"
    );
    client.campaign = Some(Uuid::from_u128(1));
    assert_eq!(
        wiki_facts::known(&client, &session, &agency, 3),
        OrganizerKnowledge::NoView
    );
    client.view = None;
    assert_eq!(
        wiki_facts::known(&client, &session, &agency, 3),
        OrganizerKnowledge::NoView
    );
}

#[test]
fn only_an_agency_and_a_stoppage_are_asked_of_the_view() {
    let (client, session) = tests::ready();
    for (kind, id) in [
        (ArchiveSubjectKind::Class, "26163-labour-aristocracy"),
        (ArchiveSubjectKind::County, "26163"),
        (ArchiveSubjectKind::Organization, "90"),
        (ArchiveSubjectKind::Place, "2622000"),
        (ArchiveSubjectKind::Workplace, "91"),
    ] {
        assert_eq!(
            wiki_facts::known(&client, &session, &subject(kind, id), 3),
            OrganizerKnowledge::NotAsked,
            "{kind:?}"
        );
    }
}

#[test]
fn the_stoppage_record_is_the_standing_call_at_its_own_workplace() {
    let (mut client, session) = tests::ready();
    let page = subject(ArchiveSubjectKind::Stoppage, "90-3");
    assert_eq!(
        wiki_facts::known(&client, &session, &page, 3),
        OrganizerKnowledge::SubjectNotHeld,
        "no call stands"
    );
    let view = client.view.as_mut().expect("the fixture has a view");
    view.strike = Some(OrganizerStrikeNotice {
        call: Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 3,
            workplace: None,
            line: None,
        }),
        pay: Some(OrganizerStrikePay {
            rate_micros_per_hour: 21_500_000,
            member_hours: 1200,
        }),
        fund: Some(OrganizerStrikeFund {
            dues_share_bps: Some(200),
            flows: Some(OrganizerStrikeFundFlows {
                period: 3,
                cash_micros: 1_234_000_000,
                dues_households: 4,
                strike_pay_households: 0,
                strike_pay_micros: 0,
            }),
            closed: None,
        }),
    });
    view.strike_forecast = vec![forecast(
        OrganizerStrikeTerms {
            site_id: [0xb1; 32],
            unit_id: [0xb2; 32],
        },
        5_000_000_000,
    )];
    let OrganizerKnowledge::Stoppage(facts) = wiki_facts::known(&client, &session, &page, 3) else {
        panic!("the view holds its own standing call");
    };
    let facts = *facts;
    assert_eq!(facts.workplace, "Fixture workplace");
    assert_eq!((facts.called_period, facts.asked_steps), (3, 2));
    assert_eq!(facts.asked_share, "5%");
    assert_eq!(facts.pay.map(|pay| pay.member_hours), Some(1200));
    assert_eq!(
        facts
            .fund
            .and_then(|fund| fund.flows)
            .map(|flows| flows.cash_micros),
        Some(1_234_000_000)
    );
    let forecast = facts.forecast.expect("the forecast of our own workplace");
    assert_eq!(forecast.lost_profit_micros, 5_000_000_000);
    let asked = forecast.ask.expect("the forecast of the steps asked");
    assert_eq!(asked.year_of_ask_micros, 2_000_000_000);
    assert_eq!(asked.outcome, "WINS after 3 periods");
}

#[test]
fn a_call_elsewhere_takes_that_place_its_forecast_and_no_pay_of_ours() {
    let (mut client, session) = tests::ready();
    let view = client.view.as_mut().expect("the fixture has a view");
    view.other_strike_workplaces = vec![elsewhere()];
    view.county_workplaces = vec![OrganizerCountyWorkplace {
        workplace: elsewhere(),
        label: "Rouge stamping plant".into(),
    }];
    view.strike = Some(OrganizerStrikeNotice {
        call: Some(OrganizerStrikeCall {
            asked_steps: 1,
            called_period: 2,
            workplace: Some(elsewhere()),
            line: None,
        }),
        pay: Some(OrganizerStrikePay {
            rate_micros_per_hour: 21_500_000,
            member_hours: 1200,
        }),
        fund: None,
    });
    // The county forecast holds a workplace the organization has not investigated: it is not
    // where the call stands, and the page takes nothing from it.
    view.county_forecast = vec![forecast(
        OrganizerStrikeTerms {
            site_id: [0xc1; 32],
            unit_id: [0xc2; 32],
        },
        777_000_000,
    )];
    view.strike_forecast = vec![forecast(elsewhere(), 9_000_000_000)];
    let page = subject(ArchiveSubjectKind::Stoppage, "90-2");
    let OrganizerKnowledge::Stoppage(facts) = wiki_facts::known(&client, &session, &page, 3) else {
        panic!("the view holds its own standing call");
    };
    let facts = *facts;
    assert_eq!(facts.workplace, "Rouge stamping plant");
    assert_eq!(facts.pay, None, "the notice's pay is of our own workplace");
    assert_eq!(facts.fund, None);
    assert_eq!(
        facts.forecast.map(|forecast| forecast.lost_profit_micros),
        Some(9_000_000_000)
    );
}

#[test]
fn a_stoppage_of_another_call_or_another_organization_is_not_held() {
    let (mut client, session) = tests::ready();
    let view = client.view.as_mut().expect("the fixture has a view");
    view.strike = Some(OrganizerStrikeNotice {
        call: Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 3,
            workplace: None,
            line: None,
        }),
        pay: None,
        fund: None,
    });
    for id in ["90-2", "91-3"] {
        assert_eq!(
            wiki_facts::known(
                &client,
                &session,
                &subject(ArchiveSubjectKind::Stoppage, id),
                3
            ),
            OrganizerKnowledge::SubjectNotHeld,
            "{id}"
        );
    }
}

#[test]
fn no_agency_page_exists_until_a_visit_discloses_the_agency() {
    let (mut client, session) = tests::ready();
    let view = client.view.as_mut().expect("the fixture has a view");
    view.state_nodes_used = vec![OrganizerStateNodeUse {
        node: TreeNodeId::new("observe-public-activity").expect("a valid slug"),
        first_period: 2,
    }];
    assert_eq!(
        wiki_facts::agency_page(&client, &session),
        None,
        "a method used on us names no agency identity"
    );
    client.city_pd_encounters = vec![tests::encounter_fixture()];
    let page = wiki_facts::agency_page(&client, &session).expect("the visit names its visitor");
    assert_eq!(page.subject(), &subject(ArchiveSubjectKind::Agency, "94"));
    assert_eq!(page.label(), Some(AGENCY_NAME));
}

#[test]
fn a_visit_the_view_does_not_disclose_names_no_agency_page() {
    let (mut client, session) = tests::ready();
    let mut foreign = tests::encounter_fixture();
    foreign.controlled_actor_id = 77;
    let mut later = tests::encounter_fixture();
    later.resolve_period = 4;
    client.city_pd_encounters = vec![foreign, later];
    assert_eq!(wiki_facts::agency_page(&client, &session), None);
}

#[test]
fn the_stoppage_page_is_named_by_the_standing_call_and_where_it_stands() {
    let (mut client, session) = tests::ready();
    assert_eq!(
        wiki_facts::stoppage_page(&client, &session),
        None,
        "no call stands"
    );
    let view = client.view.as_mut().expect("the fixture has a view");
    view.strike = Some(OrganizerStrikeNotice {
        call: Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 3,
            workplace: None,
            line: None,
        }),
        pay: None,
        fund: None,
    });
    let page = wiki_facts::stoppage_page(&client, &session).expect("a call stands");
    assert_eq!(
        page.subject(),
        &subject(ArchiveSubjectKind::Stoppage, "90-3")
    );
    assert_eq!(page.label(), Some("Stoppage at Fixture workplace"));
    assert!(
        matches!(
            wiki_facts::known(&client, &session, page.subject(), 3),
            OrganizerKnowledge::Stoppage(_)
        ),
        "the page the view names is the stoppage the view holds"
    );

    let view = client.view.as_mut().expect("the fixture has a view");
    view.other_strike_workplaces = vec![elsewhere()];
    view.county_workplaces = vec![OrganizerCountyWorkplace {
        workplace: elsewhere(),
        label: "Rouge stamping plant".into(),
    }];
    view.strike = Some(OrganizerStrikeNotice {
        call: Some(OrganizerStrikeCall {
            asked_steps: 1,
            called_period: 2,
            workplace: Some(elsewhere()),
            line: None,
        }),
        pay: None,
        fund: None,
    });
    let page = wiki_facts::stoppage_page(&client, &session).expect("a call stands");
    assert_eq!(
        page.subject(),
        &subject(ArchiveSubjectKind::Stoppage, "90-2")
    );
    assert_eq!(page.label(), Some("Stoppage at Rouge stamping plant"));
}
