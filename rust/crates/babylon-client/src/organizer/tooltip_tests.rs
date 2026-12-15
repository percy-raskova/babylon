//! The organizer's tooltips: their keys and what each composes from the view.

use babylon_practice_contract::{
    OrganizerPosition, OrganizerStateNodeUse, OrganizerStrikeCall, OrganizerStrikeNotice,
    OrganizerStrikePay, OrganizerStrikeTerms, TreeNodeId,
};

use super::{Piece, Tip};
use crate::organizer::scene::OrganizerSubject;

fn every_tip() -> Vec<Tip> {
    vec![
        Tip::Subject(OrganizerSubject::Collective(90)),
        Tip::Subject(OrganizerSubject::AidPartner(7)),
        Tip::Subject(OrganizerSubject::Contributor(8)),
        Tip::Subject(OrganizerSubject::WorkplaceCommittee(92)),
        Tip::Subject(OrganizerSubject::NeighborhoodGroup(93)),
        Tip::Subject(OrganizerSubject::Workplace(91)),
        Tip::CityPd,
        Tip::Strike,
        Tip::County,
    ]
}

fn links(lines: &[Vec<Piece>]) -> Vec<Tip> {
    lines
        .iter()
        .flatten()
        .filter_map(|piece| match piece {
            Piece::Link(tip, _) => Some(*tip),
            Piece::Words(_) => None,
        })
        .collect()
}

fn shown(lines: &[Vec<Piece>]) -> String {
    lines
        .iter()
        .map(|pieces| {
            pieces
                .iter()
                .map(|piece| match piece {
                    Piece::Words(words) | Piece::Link(_, words) => words.as_str(),
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn every_tip_survives_its_key() {
    for tip in every_tip() {
        assert_eq!(Tip::from_key(&tip.key()), Some(tip), "{:?}", tip.key());
    }
    assert_eq!(
        Tip::from_key(&babylon_interface::kit::TooltipKey::new("county:26163")),
        None
    );
    assert_eq!(
        Tip::from_key(&babylon_interface::kit::TooltipKey::new(
            "organizer/workplace/x"
        )),
        None
    );
}

#[test]
fn every_tip_composes_a_heading_and_at_least_one_line() {
    let (client, session) = super::super::tests::ready();
    for tip in every_tip() {
        let composed = super::compose(tip, &client, &session);
        assert!(!composed.heading.is_empty(), "{tip:?}");
        assert!(!composed.lines.is_empty(), "{tip:?}");
    }
}

#[test]
fn the_organization_links_its_workplace_and_only_what_it_knows() {
    let (client, session) = super::super::tests::ready();
    let composed = super::compose(
        Tip::Subject(OrganizerSubject::Collective(90)),
        &client,
        &session,
    );
    assert_eq!(composed.heading, "Fixture collective");
    assert_eq!(
        links(&composed.lines),
        vec![Tip::Subject(OrganizerSubject::Workplace(91))],
        "no City PD or stoppage link while neither is known"
    );
    assert!(shown(&composed.lines).contains("16 hours of organizing time"));
}

#[test]
fn city_pd_and_the_stoppage_appear_once_the_view_holds_them() {
    let (mut client, session) = super::super::tests::ready();
    let view = client.view.as_mut().expect("the fixture has a view");
    view.state_nodes_used = vec![OrganizerStateNodeUse {
        node: TreeNodeId::new("informant-network").expect("a valid slug"),
        first_period: 2,
    }];
    view.strike = Some(OrganizerStrikeNotice {
        call: Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 3,
            workplace: None,
        }),
        pay: None,
        fund: None,
    });
    view.doctrine = None;
    view.positions = vec![OrganizerPosition {
        contributor_id: 8,
        label: "Ana".into(),
        promised_hours: 6,
        concern: "Rent".into(),
        objection: String::new(),
        review_condition: String::new(),
    }];
    let organization = super::compose(
        Tip::Subject(OrganizerSubject::Collective(90)),
        &client,
        &session,
    );
    assert_eq!(
        links(&organization.lines),
        vec![
            Tip::Subject(OrganizerSubject::Workplace(91)),
            Tip::CityPd,
            Tip::Strike
        ]
    );
    let police = super::compose(Tip::CityPd, &client, &session);
    assert!(shown(&police.lines).contains("Informant network · since period 2"));
    assert_eq!(links(&police.lines), vec![Tip::County]);
    let strike = super::compose(Tip::Strike, &client, &session);
    assert!(shown(&strike.lines).contains("in period 3"));
    let contributor = super::compose(
        Tip::Subject(OrganizerSubject::Contributor(8)),
        &client,
        &session,
    );
    assert_eq!(contributor.heading, "Ana");
    assert!(shown(&contributor.lines).contains("6 hours committed"));
}

#[test]
fn a_call_elsewhere_names_that_place_and_links_no_workplace_of_ours() {
    let (mut client, session) = super::super::tests::ready();
    let view = client.view.as_mut().expect("the fixture has a view");
    view.strike = Some(OrganizerStrikeNotice {
        call: Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 3,
            workplace: Some(OrganizerStrikeTerms {
                site_id: [0xab; 32],
                unit_id: [1; 32],
            }),
        }),
        pay: Some(OrganizerStrikePay {
            rate_micros_per_hour: 20_000_000,
            member_hours: 40,
        }),
        fund: None,
    });
    let strike = super::compose(Tip::Strike, &client, &session);
    let text = shown(&strike.lines);
    assert!(
        text.contains("Another workplace of our members (site abababab)"),
        "{text}"
    );
    assert!(
        !text.contains("Pay now"),
        "our own workplace's pay is not that place's: {text}"
    );
    assert_eq!(links(&strike.lines), vec![]);
    let ours = super::compose(
        Tip::Subject(OrganizerSubject::Workplace(91)),
        &client,
        &session,
    );
    assert!(
        !shown(&ours.lines).contains("stoppage"),
        "no call stands here"
    );
}
