use super::{self as militia};
use crate::organizer::tests::ready;
use babylon_persistence::runtime_session::{OrganizerAidKind, OrganizerChoice, OrganizerView};
use babylon_practice_contract::{
    EngagementFaction, EngagementFactionCrew, FactionAttackEnd, FactionAttackRecord, FactionKind,
    FactionRecord, FactionTarget, OrganizerFactionCrewNotice, OrganizerFactionNotice,
    OrganizerRefusal, OrganizerStrikeTerms,
};

const FOOD: FactionTarget = FactionTarget::Program(OrganizerAidKind::Local);

fn view(notice: impl FnOnce(&mut OrganizerFactionNotice)) -> OrganizerView {
    let mut faction = OrganizerFactionNotice {
        kind: FactionKind::FascistVehicle,
        formed: 1,
        crews: Vec::new(),
        coming: None,
        back_from: None,
        broke_up: None,
        hurt: Vec::new(),
        last: None,
    };
    notice(&mut faction);
    let mut view = ready().0.view.expect("the fixture has a view");
    view.period = 20;
    view.faction = Some(faction);
    view
}

fn attack(target: FactionTarget, end: FactionAttackEnd) -> FactionRecord {
    FactionRecord {
        period: 20,
        formed: false,
        signed_up: 0,
        turned_back: 0,
        attack: Some(FactionAttackRecord {
            target,
            end,
            met: true,
            came: 14,
            left: if end == FactionAttackEnd::Beaten {
                4
            } else {
                0
            },
            out: if end == FactionAttackEnd::Beaten {
                10
            } else {
                0
            },
            proved: end == FactionAttackEnd::Beaten && target == FOOD,
        }),
    }
}

#[test]
fn the_warning_says_what_it_comes_for_when_and_what_we_can_do() {
    assert_eq!(militia::next_move(&view(|_| ())), None);
    let coming = view(|notice| notice.coming = Some(FOOD));
    assert_eq!(
        militia::next_move(&coming).expect("a warning").words,
        "The militia is coming for our local aid in period 21. Meet them, hold the aid back, or go ahead and risk it."
    );
    assert_eq!(militia::who_comes(&coming), "the militia");
    assert_eq!(militia::who_comes(&view(|_| ())), "City PD");
    let news = militia::news(&coming).join("\n");
    assert!(
        news.contains("City PD has them on file and stays away."),
        "{news}"
    );
}

#[test]
fn the_news_says_how_it_ended_and_what_it_cost_each_side() {
    let told = |target, end| {
        militia::news(&view(|notice| {
            notice.last = Some(attack(target, end));
            notice.back_from = (end == FactionAttackEnd::Beaten).then_some(34);
        }))
        .join("\n")
    };
    assert_eq!(
        told(FOOD, FactionAttackEnd::Beaten),
        "WE BEAT THE MILITIA. It came for our local aid with 14 people. 4 people left it for good. 10 people sit out the next period. Our members' households can count on what we provide. It won't come again before period 34."
    );
    assert_eq!(
        told(FOOD, FactionAttackEnd::BrokeUp),
        "THE MILITIA BROKE UP OUR LOCAL AID. It came with 14 people. People stay away from it for a period."
    );
    assert_eq!(
        told(FactionTarget::Organizer, FactionAttackEnd::FoundNobody),
        "THE MILITIA CAME FOR OUR ORGANIZER AND FOUND NOBODY."
    );
    let proves = "can count on what we provide";
    assert!(!told(FactionTarget::Organizer, FactionAttackEnd::Beaten).contains(proves));
}

#[test]
fn what_it_broke_up_is_shut_and_nothing_else_is() {
    let shut = view(|notice| notice.broke_up = Some(FOOD));
    let broken = Some(OrganizerRefusal::AidBrokenUp);
    assert_eq!(militia::refusal(&shut, OrganizerChoice::LocalAid), broken);
    assert_eq!(militia::refusal(&shut, OrganizerChoice::RemoteAid), None);
    let hurt = view(|notice| notice.broke_up = Some(FactionTarget::Organizer));
    assert_eq!(
        militia::refusal(&hurt, OrganizerChoice::Reinforce),
        Some(OrganizerRefusal::OrganizerHurt)
    );
    assert_eq!(militia::refusal(&hurt, OrganizerChoice::Hold), None);
}

#[test]
fn a_workplace_says_how_many_only_where_we_have_looked() {
    let at = |site| OrganizerStrikeTerms {
        site_id: [site; 32],
        unit_id: [9; 32],
    };
    let view = view(|notice| {
        notice.crews = vec![
            OrganizerFactionCrewNotice {
                site: [1; 32],
                people: Some(5),
            },
            OrganizerFactionCrewNotice {
                site: [2; 32],
                people: None,
            },
        ];
    });
    let line = |site| militia::line(&view, at(site));
    assert_eq!(line(1).as_deref(), Some("The militia has 5 people there."));
    assert_eq!(
        line(2).as_deref(),
        Some("The militia has people there. Investigate to learn how many.")
    );
    assert_eq!(line(3), None);
}

#[test]
fn the_table_says_who_came_and_that_the_police_did_not() {
    let crew = |site, people, beside_ours| EngagementFactionCrew {
        site: [site; 32],
        people,
        beside_ours,
    };
    let mut faction = EngagementFaction {
        target: FOOD,
        program_pays: true,
        crews: vec![crew(1, 9, true), crew(2, 5, false)],
    };
    assert_eq!(
        militia::who_is_there(&faction),
        "The militia comes for our local aid: 14 people from 2 workplaces. City PD has them on file and stays away.\nSome of them work beside our members and know our faces.\nBring Readiness or Supporters, who tell the county what happened. Without them we can beat the militia and still prove nothing."
    );
    faction.crews.truncate(1);
    faction.crews[0].beside_ours = false;
    assert_eq!(
        militia::who_is_there(&faction),
        "The militia comes for our local aid: 9 people from 1 workplace. City PD has them on file and stays away.\nBring Readiness or Supporters, who tell the county what happened. Without them we can beat the militia and still prove nothing."
    );
    // Beating it off the organizer proves nothing whatever we bring, so there is nothing to tell.
    faction.target = FactionTarget::Organizer;
    assert_eq!(
        militia::who_is_there(&faction),
        "The militia comes for our organizer: 9 people from 1 workplace. City PD has them on file and stays away."
    );
}
