//! A button says what it orders. Every labelled button of the organizer is drawn by one function, which under test
//! holds its label to the words here, so each test that draws a board checks the buttons on it.
//!
//! The words stand here a second time on purpose: a button wired to another act, or an act under another's name, is
//! right in one place and wrong in the other.

use super::ui::closing_report_tests::strike_fund_tests::campaign_tests;
use super::ui::closing_report_tests::tenant_cards_tests;
use super::ui::{tests, ActionButton, OrganizerAction};
use super::{
    campaign_cards, meeting, presentation, workspace, workspace_copy, OrganizerClient,
    OrganizerDraft, OrganizerInspector,
};
use crate::observer::ObserverSession;
use babylon_practice_contract::{
    AgendaItemId, DetentionAnswer, MeetingChoice, OrganizationMemberId, OrganizerCare,
    OrganizerChoice, OrganizerCountyLandlord, OrganizerElectionBook, OrganizerHearingOffer,
    OrganizerInquiry, OrganizerLandlord, OrganizerMemberHours, OrganizerPrisonHours,
    OrganizerPrisonWork, OrganizerStrikeTerms, PartyLine, Road,
};
use bevy::prelude::*;

/// What the words for `choice` have to say, on its button and at the head of its card: one of these.
const fn order(choice: OrganizerChoice) -> &'static [&'static str] {
    match choice {
        OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost) => &["Ask about work"],
        OrganizerChoice::Inquiry(OrganizerInquiry::MaintenanceReceived) => {
            &["Ask about maintenance"]
        }
        OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(_)) => &["Investigate"],
        OrganizerChoice::Collect => &["Collect"],
        OrganizerChoice::LocalAid => &["local aid"],
        OrganizerChoice::RemoteAid => &["remote"],
        OrganizerChoice::Reinforce => &["Reinforce"],
        OrganizerChoice::Hold => &["Keep"],
        OrganizerChoice::PauseStanding => &["Pause"],
        OrganizerChoice::ResumeStanding => &["Resume", "Start our routine again"],
        OrganizerChoice::InviteToHearing(OrganizerHearingOffer::JointMinutes) => {
            &["on equal terms"]
        }
        OrganizerChoice::InviteToHearing(OrganizerHearingOffer::ClaimantOnly) => &["speak last"],
        OrganizerChoice::ReviewContact(_) => &["contact"],
        // A step is 2.5% of pay.
        OrganizerChoice::CallStrike { asked_steps: 1, .. } => &["Ask 2.5%"],
        OrganizerChoice::CallStrike { asked_steps: 4, .. } => &["Ask 10%"],
        OrganizerChoice::CallStrike { asked_steps: 8, .. } => &["Ask 20%"],
        OrganizerChoice::CallStrike { .. } => &["Ask", "Call a stoppage"],
        OrganizerChoice::WithdrawStrike => &["Withdraw"],
        OrganizerChoice::OrganizeAt { .. } => &["Organize"],
        OrganizerChoice::Agitate { .. } => &["Agitate"],
        OrganizerChoice::DeclareDoctrine { .. } => &["Take up"],
        OrganizerChoice::DeclareCampaign { .. } => &["Declare"],
        OrganizerChoice::FileCandidacy { road, .. } => match road {
            Road::Primary(PartyLine::LargerParty) => &["Larger party", "File for a seat"],
            Road::Primary(PartyLine::SmallerParty) => &["Smaller party", "File for a seat"],
            Road::WithoutAffiliation => &["No party", "File for a seat"],
        },
        OrganizerChoice::Canvass { .. } => &["Canvass"],
        OrganizerChoice::SendMembers { to } => match to {
            OrganizerMemberHours::Doors => &["to doors"],
            OrganizerMemberHours::Workplaces => &[
                "to work",
                "back to their workplaces",
                "Send the members back to work",
            ],
            OrganizerMemberHours::CommonLand => {
                &["tend common land", "Send the members to common land"]
            }
            OrganizerMemberHours::Care => &["look after people"],
            OrganizerMemberHours::Strike(_) => &["to this strike", "Send the members to a strike"],
        },
        OrganizerChoice::SendToPrison { work: None } => {
            &["Bring them back", "Bring the members back from the prison"]
        }
        OrganizerChoice::SendToPrison { work: Some(work) } => match work.to {
            OrganizerPrisonHours::Study => &["Study inside", "to a prison"],
            OrganizerPrisonHours::Families => &["Work with families", "to a prison"],
        },
        OrganizerChoice::MoveBill { .. } => &["Move"],
        OrganizerChoice::MeetTenants { .. } => &["Meet"],
        OrganizerChoice::CallRentStrike { .. } => &["Call a rent strike"],
        OrganizerChoice::EndRentStrike { .. } => &["End the rent strike"],
        OrganizerChoice::MeetOwners { .. } => &["Meet owners", "Meet the owners"],
        OrganizerChoice::StandAtDoors { .. } => &["Stand at the doors"],
        OrganizerChoice::TakeIn => &["Take in", "Take people in"],
        OrganizerChoice::Engage(_) => &["Meet the State", "Engage"],
    }
}

/// What the label of a button for `action` has to say, where the action gives an order or answers for the player.
const fn word(action: OrganizerAction) -> Option<&'static [&'static str]> {
    Some(match action {
        OrganizerAction::Choose(choice) => order(choice),
        OrganizerAction::MeetingAnswer(_, MeetingChoice::Struggle) => &["Struggle"],
        OrganizerAction::MeetingAnswer(_, MeetingChoice::LetSlide) => &["Let slide"],
        OrganizerAction::DetentionAnswer(_, DetentionAnswer::PaySupport) => &["Pay support"],
        OrganizerAction::DetentionAnswer(_, DetentionAnswer::Absorb) => &["Absorb"],
        OrganizerAction::Review => &["Look over"],
        OrganizerAction::Confirm => &["Confirm"],
        OrganizerAction::Withdraw => &["Take it back"],
        OrganizerAction::Advance => &["Advance"],
        OrganizerAction::KeepPlaying => &["Keep playing"],
        _ => return None,
    })
}

/// Whether `label` says what `action` does.
fn says(label: &str, action: OrganizerAction) -> bool {
    let label = label.to_lowercase();
    word(action).is_none_or(|words| {
        words
            .iter()
            .any(|word| label.contains(&word.to_lowercase()))
    })
}

/// Holds a button's label to what the button does.
///
/// # Panics
/// Where the label does not say it.
pub(super) fn hold(label: &str, action: OrganizerAction) {
    assert!(
        says(label, action),
        "the button {label:?} gives {action:?}, so it has to say one of {:?}",
        word(action)
    );
}

/// The acts a card can hold, each once, and once for each choice they carry. The five that need a hand, a node, a
/// programme, a bill or a post to name are held where a board draws them.
fn acts() -> Vec<OrganizerChoice> {
    let member = OrganizationMemberId::from_bytes([1; 32]);
    let workplace = OrganizerStrikeTerms {
        site_id: [1; 32],
        unit_id: [2; 32],
    };
    let mut acts = vec![
        OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
        OrganizerChoice::Inquiry(OrganizerInquiry::MaintenanceReceived),
        OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(workplace)),
        OrganizerChoice::Collect,
        OrganizerChoice::LocalAid,
        OrganizerChoice::RemoteAid,
        OrganizerChoice::Reinforce,
        OrganizerChoice::Hold,
        OrganizerChoice::PauseStanding,
        OrganizerChoice::ResumeStanding,
        OrganizerChoice::InviteToHearing(OrganizerHearingOffer::JointMinutes),
        OrganizerChoice::InviteToHearing(OrganizerHearingOffer::ClaimantOnly),
        OrganizerChoice::WithdrawStrike,
        OrganizerChoice::OrganizeAt { workplace },
        OrganizerChoice::Agitate { site: 1 },
        OrganizerChoice::Canvass { site: 1 },
        OrganizerChoice::MeetTenants { landlord: 1 },
        OrganizerChoice::CallRentStrike { landlord: 1 },
        OrganizerChoice::EndRentStrike { landlord: 1 },
        OrganizerChoice::MeetOwners { lender: 1 },
        OrganizerChoice::StandAtDoors { at: 1 },
        OrganizerChoice::TakeIn,
    ];
    acts.extend([1, 4, 8].map(|asked_steps| OrganizerChoice::CallStrike {
        asked_steps,
        workplace: Some(workplace),
    }));
    acts.extend(
        [
            Road::Primary(PartyLine::LargerParty),
            Road::Primary(PartyLine::SmallerParty),
            Road::WithoutAffiliation,
        ]
        .map(|road| OrganizerChoice::FileCandidacy {
            seat: 1,
            member,
            road,
        }),
    );
    acts.extend(
        [
            OrganizerMemberHours::Doors,
            OrganizerMemberHours::Workplaces,
            OrganizerMemberHours::CommonLand,
            OrganizerMemberHours::Care,
            OrganizerMemberHours::Strike(OrganizerStrikeTerms {
                site_id: [1; 32],
                unit_id: [2; 32],
            }),
        ]
        .map(|to| OrganizerChoice::SendMembers { to }),
    );
    let at_prison = [OrganizerPrisonHours::Study, OrganizerPrisonHours::Families];
    acts.push(OrganizerChoice::SendToPrison { work: None });
    acts.extend(at_prison.map(|to| OrganizerChoice::SendToPrison {
        work: Some(OrganizerPrisonWork { prison: 1, to }),
    }));
    acts
}

#[test]
fn the_head_of_every_card_says_its_act_and_no_other() {
    for act in acts() {
        let head = presentation::choice(act);
        assert!(
            says(head, OrganizerAction::Choose(act)),
            "{act:?} stands under {head:?}"
        );
    }
    // The words tell the acts apart: a rent strike's button can't be read as a meeting's.
    let landlord = 1;
    for (label, wrong) in [
        (
            "Meet the tenants",
            OrganizerChoice::CallRentStrike { landlord },
        ),
        (
            "Call a rent strike",
            OrganizerChoice::EndRentStrike { landlord },
        ),
        (
            "Send them to doors",
            OrganizerChoice::SendMembers {
                to: OrganizerMemberHours::Workplaces,
            },
        ),
    ] {
        assert!(!says(label, OrganizerAction::Choose(wrong)), "{label:?}");
    }
}

/// The words of the buttons on the open board that give an order, each held as it is drawn.
fn drawn(app: &mut App) -> Vec<OrganizerChoice> {
    let world = app.world_mut();
    world
        .query::<&ActionButton>()
        .iter(world)
        .filter_map(|button| match button.0 {
            OrganizerAction::Choose(choice) => Some(choice),
            _ => None,
        })
        .collect()
}

#[test]
fn a_landlord_s_card_has_a_button_for_each_act_its_homes_can_take_now() {
    let (mut app, _) = tests::admitted_scene_fixture();
    let striking = OrganizerLandlord {
        striking: 12,
        ..tenant_cards_tests::figures(9, 12, None)
    };
    let view = &mut app.world_mut().resource_mut::<OrganizerClient>().view;
    let view = view.as_mut().expect("fixture status");
    view.county_landlords = [(6, false), (7, false), (8, true), (9, false)]
        .map(|(landlord, many)| OrganizerCountyLandlord {
            landlord,
            label: format!("Landlord {landlord}"),
            many,
        })
        .to_vec();
    view.landlords = vec![
        tenant_cards_tests::figures(6, 0, Some(22)),
        tenant_cards_tests::figures(7, 22, Some(22)),
        striking,
    ];
    app.world_mut()
        .write_message(OrganizerAction::Inspect(OrganizerInspector::Tenants));
    for _ in 0..4 {
        app.update();
    }
    let acts = drawn(&mut app);
    let meet = |landlord| OrganizerChoice::MeetTenants { landlord };
    let call = |landlord| OrganizerChoice::CallRentStrike { landlord };
    let end = |landlord| OrganizerChoice::EndRentStrike { landlord };
    for (landlord, open) in [
        (6, vec![meet(6)]),
        (7, vec![meet(7), call(7)]),
        // Many owners at once are nobody to organize against.
        (8, vec![]),
        (9, vec![meet(9), end(9)]),
    ] {
        for act in [meet(landlord), call(landlord), end(landlord)] {
            assert_eq!(
                acts.iter().filter(|found| **found == act).count(),
                usize::from(open.contains(&act)),
                "{act:?}"
            );
        }
    }
}

#[test]
fn the_members_card_offers_the_place_they_do_not_go_to() {
    for (now, other) in [
        (
            OrganizerMemberHours::Doors,
            OrganizerMemberHours::Workplaces,
        ),
        (
            OrganizerMemberHours::Workplaces,
            OrganizerMemberHours::Doors,
        ),
    ] {
        let mut campaign = campaign_tests::our_campaign(&[], 0);
        campaign.members_to = now;
        let book = OrganizerElectionBook {
            campaign: Some(campaign),
            seats: Vec::new(),
        };
        let page = campaign_tests::page(None, book, &campaign_tests::known());
        let mut app = campaign_tests::as_player(campaign_tests::fixture(Some(page)));
        campaign_tests::act(
            &mut app,
            OrganizerAction::Inspect(OrganizerInspector::Campaign),
        );
        let sent: Vec<_> = campaign_cards::shown_acts(app.world_mut())
            .into_iter()
            .filter(|act| matches!(act, OrganizerChoice::SendMembers { .. }))
            .collect();
        assert_eq!(sent, [OrganizerChoice::SendMembers { to: other }]);
    }
}

/// Where the campaign runs a care program the same card sends the members there, and brings them back.
#[test]
fn the_members_card_sends_them_to_look_after_people_and_back() {
    let sent = |care| {
        let book = OrganizerElectionBook {
            campaign: Some(campaign_tests::our_campaign(&[], 0)),
            seats: Vec::new(),
        };
        let page = campaign_tests::page(None, book, &campaign_tests::known());
        let mut app = campaign_tests::as_player(campaign_tests::fixture(Some(page)));
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.view.as_mut().expect("a view").care = Some(care);
        campaign_tests::act(
            &mut app,
            OrganizerAction::Inspect(OrganizerInspector::Campaign),
        );
        campaign_cards::shown_acts(app.world_mut())
            .into_iter()
            .filter_map(|act| match act {
                OrganizerChoice::SendMembers { to } => Some(to),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let care = OrganizerCare {
        ordered: false,
        hours: 0,
        members: true,
    };
    let away = sent(care);
    assert!(away.contains(&OrganizerMemberHours::Care), "{away:?}");
    let there = OrganizerCare {
        ordered: true,
        ..care
    };
    assert_eq!(sent(there), [OrganizerMemberHours::Workplaces]);
    let nobody = OrganizerCare {
        members: false,
        ..care
    };
    assert!(!sent(nobody).contains(&OrganizerMemberHours::Care));
}

/// The plan of an order for the members' hours says where they go and what it may bring there. In a game the plan that
/// sent them to look after people said that households would know our programme when the county counts.
#[test]
fn the_plan_says_where_the_members_go_and_what_it_may_bring() {
    let book = OrganizerElectionBook {
        campaign: Some(campaign_tests::our_campaign(&[], 0)),
        seats: Vec::new(),
    };
    let page = campaign_tests::page(None, book, &campaign_tests::known());
    let mut app = campaign_tests::as_player(campaign_tests::fixture(Some(page)));
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    client.view.as_mut().expect("a view").care = Some(OrganizerCare {
        ordered: false,
        hours: 0,
        members: true,
    });
    let (.., snapshot) = super::tests::status_fixture();
    client.draft = Some(OrganizerDraft::captured(&snapshot));
    for (to, name, brings) in [
        (
            OrganizerMemberHours::Care,
            "Send the members to look after people",
            "What it may bring: Whoever gets all the care they were short of has proof of us, and can join us.",
        ),
        (
            OrganizerMemberHours::Doors,
            "Send the members to doors",
            "What it may bring: The households they reach at doors know the programme when the county counts.",
        ),
    ] {
        let order = OrganizerChoice::SendMembers { to };
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.draft.as_mut().expect("a draft").choice = order;
        let client = app.world().resource::<OrganizerClient>();
        assert_eq!(presentation::choice(order), name);
        let compared = workspace::comparison(client, app.world().resource::<ObserverSession>())
            .expect("the plan on the table");
        let plan = compared
            .alternatives
            .iter()
            .find(|plan| plan.choice == order)
            .expect("the order is on the table");
        let terms = workspace_copy::terms(client.view.as_ref().expect("a view"), plan);
        assert!(terms.ends_with(brings), "{terms}");
    }
}

#[test]
fn an_act_at_the_meeting_is_struggled_over_or_let_slide_by_name() {
    for choice in [MeetingChoice::Struggle, MeetingChoice::LetSlide] {
        hold(
            meeting::label(choice),
            OrganizerAction::MeetingAnswer(AgendaItemId::from_bytes([1; 32]), choice),
        );
    }
    for answer in [DetentionAnswer::PaySupport, DetentionAnswer::Absorb] {
        let member = OrganizationMemberId::from_bytes([1; 32]);
        hold(
            meeting::support_label(answer),
            OrganizerAction::DetentionAnswer(member, answer),
        );
    }
}
