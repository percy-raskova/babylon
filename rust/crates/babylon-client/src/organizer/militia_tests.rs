use super::{self as militia};
use crate::organizer::tests;
use babylon_persistence::runtime_session::{OrganizerAidKind, OrganizerChoice, OrganizerView};
use babylon_practice_contract::{
    EngagementFaction, EngagementFactionCrew, FactionAttackEnd, FactionAttackRecord, FactionChance,
    FactionClose, FactionKind, FactionRecord, FactionTarget, OrganizerEngagement,
    OrganizerFactionCrewNotice, OrganizerFactionNotice, OrganizerRefusal, OrganizerStrikeTerms,
    ENGAGEMENT_HAND_MAX, ENGAGEMENT_PLAY_MAX, ENGAGEMENT_UNUSED,
};

const FOOD: FactionTarget = FactionTarget::Program(OrganizerAidKind::Local);

fn view(notice: impl FnOnce(&mut OrganizerFactionNotice)) -> OrganizerView {
    let mut faction = OrganizerFactionNotice {
        kind: FactionKind::FascistVehicle,
        formed: 1,
        comes_from_people: 12,
        crews: Vec::new(),
        coming: None,
        back_from: None,
        broke_up: None,
        hurt: Vec::new(),
        last: None,
        close: None,
        gone_until: None,
    };
    notice(&mut faction);
    let mut view = tests::ready().0.view.expect("the fixture has a view");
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
        folded: false,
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
    let met = |view: &OrganizerView, seeks_faction| {
        let engagement = OrganizerEngagement {
            site: 11,
            deck: [0; 32],
            hand: [ENGAGEMENT_UNUSED; ENGAGEMENT_HAND_MAX],
            plays: [ENGAGEMENT_UNUSED; ENGAGEMENT_PLAY_MAX],
            auto: true,
            seeks_faction,
        };
        militia::who_is_met(view, &engagement)
    };
    assert_eq!(met(&coming, false), "the militia");
    assert_eq!(met(&view(|_| ()), false), "City PD");
    assert_eq!(met(&view(|_| ()), true), "the militia");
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
        "WE BEAT THE MILITIA. It came for our local aid with 14 people. 4 people left it for good. 10 people are off the street for now. Our members' households can count on what we provide. It won't come again before period 34."
    );
    assert_eq!(
        told(FOOD, FactionAttackEnd::BrokeUp),
        "THE MILITIA BROKE UP OUR LOCAL AID. It came with 14 people. People stay away from it for a period."
    );
    assert_eq!(
        told(FactionTarget::Organizer, FactionAttackEnd::FoundNobody),
        "THE MILITIA CAME FOR OUR ORGANIZER AND FOUND NOBODY."
    );
    assert_eq!(
        told(FactionTarget::Sought, FactionAttackEnd::Beaten),
        "WE BEAT THE MILITIA. We went to it and met 14 people. 4 people left it for good. 10 people are off the street for now. It proves nothing about what we provide, because we picked it."
    );
    assert_eq!(
        told(FactionTarget::Sought, FactionAttackEnd::BrokeUp),
        "THE MILITIA BEAT US. We went to it and met 14 people. It lost nobody."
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
        chance: FactionChance::Thins,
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
    // Going to it is our own choice, and the table says what the choice costs before a hand is loaded.
    faction.target = FactionTarget::Sought;
    assert_eq!(
        militia::who_is_there(&faction),
        "We go to the militia: 9 people from 1 workplace. City PD has them on file and stays away.\nThe county hears that we picked this fight. Winning thins the militia and proves nothing."
    );
    assert_eq!(
        militia::to_be_found(&faction),
        "Or go to the militia: 9 people are on the street."
    );
}

#[test]
fn the_news_says_when_it_is_close_to_breaking_up_and_when_it_has() {
    let beaten = |target| Some(attack(target, FactionAttackEnd::Beaten));
    let close = view(|notice| {
        notice.last = beaten(FOOD);
        notice.close = Some(FactionClose { by: 23, under: 12 });
    });
    let news = militia::news(&close).join(" ");
    assert!(
        news.ends_with("It is close to breaking up: beat it once more by period 23, with fewer than 12 of its people left, and it does."),
        "{news}"
    );
    for target in [FOOD, FactionTarget::Sought] {
        let gone = view(|notice| {
            notice.last = beaten(target).map(|last| FactionRecord {
                folded: true,
                ..last
            });
            notice.gone_until = Some(34);
        });
        let news = militia::news(&gone).join(" ");
        assert!(
            news.ends_with("THE MILITIA BROKE UP. No other forms before period 34."),
            "{news}"
        );
        assert!(!news.contains("off the street"), "{news}");
    }
}

#[test]
fn the_table_says_when_a_win_breaks_it_up() {
    let words = |chance| {
        let faction = EngagementFaction {
            target: FactionTarget::Sought,
            program_pays: true,
            chance,
            crews: vec![EngagementFactionCrew {
                site: [1; 32],
                people: 9,
                beside_ours: false,
            }],
        };
        [
            militia::who_is_there(&faction),
            militia::to_be_found(&faction),
        ]
    };
    for words in words(FactionChance::Thins) {
        assert!(!words.contains("breaking up"), "{words}");
    }
    for words in words(FactionChance::BreaksUp) {
        assert!(
            words.ends_with("The militia is close to breaking up: a win does it."),
            "{words}"
        );
    }
    for words in words(FactionChance::MayBreakUp { under: 12 }) {
        assert!(
            words.ends_with("The militia is close to breaking up: a win does it if fewer than 12 of its people are left."),
            "{words}"
        );
    }
}

/// A militia waits until it has its people, so the news of it says how many: it is no danger yet.
#[test]
fn the_news_of_a_new_militia_says_when_it_comes_for_us() {
    let news = |comes_from_people| {
        militia::news(&view(|notice| {
            notice.comes_from_people = comes_from_people;
            notice.last = Some(FactionRecord {
                period: 20,
                formed: true,
                signed_up: 1,
                turned_back: 0,
                attack: None,
                folded: false,
            });
        }))
    };
    let formed = "A MILITIA HAS FORMED. It signs up people who took the settler program's offer.";
    assert_eq!(
        news(12),
        [format!("{formed} It comes for us once it has 12.")]
    );
    assert_eq!(news(0), [formed.to_owned()]);
}
