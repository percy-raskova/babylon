//! The county's faction (ADR481): it recruits whom the offer already won, names its next act a period ahead, comes
//! for a program, and pays for losing.
use std::collections::BTreeSet;

use babylon_practice_contract::{
    self as practice, EngagementCard, EngagementCardKind, EngagementResult, EngagementStrength,
    FactionAct, FactionAttackEnd, FactionBeaten, FactionBook, FactionBreakUp, FactionChance,
    FactionCrew, FactionGround, FactionKind, FactionPlace, FactionPlan, FactionTarget,
    OrganizerAidKind, OrganizerChoice, OrganizerConfig, OrganizerEngagementRecord,
    OrganizerFactionTerms, OrganizerPeriodJournalEntries, OrganizerRefusal, OrganizerState,
    StateForces, ENGAGEMENT_FACTION_CARDS_MAX, ENGAGEMENT_PAID_WHOLE_BPS, FACTION_ATTACK_PERIODS,
};

use super::{agitation, organization};

pub(super) const FOOD: FactionTarget = FactionTarget::Program(OrganizerAidKind::Local);

pub(super) fn config() -> OrganizerConfig {
    let mut config = organization::dues_config();
    config.agitation = Some(agitation::terms());
    config.faction = Some(OrganizerFactionTerms {
        kind: FactionKind::FascistVehicle,
        beaten_leave_one_in: 4,
        beaten_out_periods: 1,
        comes_from_people: 12,
        break_up: FactionBreakUp {
            losses: 2,
            within_periods: 3,
            under_people: 12,
            gone_periods: 13,
        },
    });
    config
}

pub(super) fn at(period: u64) -> OrganizerState {
    agitation::at_period(&config(), period)
}

pub(super) const fn place(site: u8, workers: u64, open: u64, met: u64) -> FactionPlace {
    FactionPlace {
        site: [site; 32],
        workers,
        open,
        met,
    }
}

pub(super) fn ground(places: &[FactionPlace]) -> FactionGround {
    FactionGround {
        places: places.to_vec(),
        program_pays: true,
    }
}

pub(super) fn entries(period: u64) -> OrganizerPeriodJournalEntries {
    OrganizerPeriodJournalEntries::new(period)
}

pub(super) fn crews(rows: &[(u8, u64)]) -> Vec<FactionCrew> {
    rows.iter()
        .map(|(site, people)| FactionCrew {
            site: [*site; 32],
            people: *people,
        })
        .collect()
}

/// A faction of `rows` that comes for `target` in `period`.
pub(super) fn coming(rows: &[(u8, u64)], period: u64, target: FactionTarget) -> FactionBook {
    FactionBook {
        formed: 1,
        crews: crews(rows),
        plan: Some(FactionPlan {
            period,
            act: FactionAct::Attack(target),
        }),
        came: None,
        out: Vec::new(),
        turned_back: None,
        broke_up: None,
        injuries: Vec::new(),
        lost: Vec::new(),
        folded: None,
        program_pays: true,
    }
}

/// The organizer's own fight with it in the period after `state`'s, by the dice of `key`.
fn alone(state: &OrganizerState, key: u8) -> OrganizerEngagementRecord {
    let period = state.period + 1;
    let deck = practice::organizer_movement_deck(&config(), state, site(), None, &BTreeSet::new());
    let side = babylon_practice_contract::engagement_state_side(
        None,
        ENGAGEMENT_PAID_WHOLE_BPS,
        state,
        &StateForces::default(),
        period,
        false,
        None,
    );
    let engagement =
        babylon_practice_contract::organizer_alone(site(), &deck).expect("the organizer is there");
    babylon_practice_contract::fight_engagement(&engagement, &deck, &side, [key; 32], period)
}

pub(super) fn site() -> u64 {
    agitation::terms().workplace_cell
}

/// Close the period after `state`'s with the fight of `key` as our own.
fn settle(state: &OrganizerState, key: u8) -> (OrganizerState, OrganizerPeriodJournalEntries) {
    let period = state.period + 1;
    let mut next = state.clone();
    next.period = period;
    let mut entries = entries(period);
    let record = alone(state, key);
    babylon_practice_contract::apply_engagement(&config(), &mut next, &record)
        .expect("the fight posts");
    entries.engagement = Some(record);
    let county = ground(&[place(1, 1_000, 500, 0), place(2, 1_000, 500, 0)]);
    babylon_practice_contract::close_faction(&config(), &mut next, &mut entries, &county, None);
    (next, entries)
}

pub(super) fn end(entries: &OrganizerPeriodJournalEntries) -> FactionAttackEnd {
    let attack = entries.faction.and_then(|record| record.attack);
    attack.expect("it came").end
}

/// The first dice that end the fight as `wanted`.
fn ending(
    state: &OrganizerState,
    wanted: FactionAttackEnd,
) -> (OrganizerState, OrganizerPeriodJournalEntries) {
    (0..=u8::MAX)
        .map(|key| settle(state, key))
        .find(|(_, entries)| end(entries) == wanted)
        .expect("some dice end it so")
}

#[test]
fn it_forms_only_once_the_offer_holds_somebody_and_signs_up_nobody_else() {
    let mut state = at(3);
    let mut journal = entries(3);
    let nobody = ground(&[place(1, 1_000, 0, 0)]);
    babylon_practice_contract::close_faction(&config(), &mut state, &mut journal, &nobody, None);
    assert_eq!((state.faction.as_ref(), journal.faction), (None, None));

    let somebody = ground(&[place(1, 1_000, 2, 0), place(2, 1_000, 0, 0)]);
    for period in 3..12 {
        state.period = period;
        let mut journal = entries(period);
        babylon_practice_contract::close_faction(
            &config(),
            &mut state,
            &mut journal,
            &somebody,
            None,
        );
        assert_eq!(journal.faction.expect("a record").formed, period == 3);
    }
    let book = state.faction.as_ref().expect("it formed");
    assert_eq!(book.crews, crews(&[(1, 2)]), "no more than the offer holds");

    babylon_practice_contract::close_faction(
        &config(),
        &mut state,
        &mut entries(12),
        &nobody,
        None,
    );
    assert_eq!(
        state.faction.expect("the book stays").crews,
        [],
        "it holds nobody whom the offer no longer holds"
    );
}

#[test]
fn a_campaign_without_one_keeps_none() {
    let mut state = at(3);
    let mut journal = entries(3);
    let county = ground(&[place(1, 1_000, 500, 0)]);
    let mut without = config();
    without.faction = None;
    babylon_practice_contract::close_faction(&without, &mut state, &mut journal, &county, None);
    assert_eq!((state.faction, journal.faction), (None, None));
}

#[test]
fn an_act_it_did_not_name_a_period_ahead_never_happens() {
    let mut state = at(4);
    // The sign on screen is for period 6, so nothing comes in period 5.
    state.faction = Some(coming(&[(1, 50)], 6, FOOD));
    let side = |period| {
        babylon_practice_contract::engagement_state_side(
            None,
            ENGAGEMENT_PAID_WHOLE_BPS,
            &state,
            &StateForces::default(),
            period,
            false,
            None,
        )
        .faction
    };
    assert_eq!(side(5), None);
    assert_eq!(side(6).expect("it comes").target, FOOD);
    let view = |state: &OrganizerState| state.faction.as_ref().and_then(|book| book.attack(6));
    assert_eq!(view(&state), Some(FOOD));
    let mut next = state.clone();
    let mut journal = entries(5);
    let county = ground(&[place(1, 1_000, 500, 0)]);
    babylon_practice_contract::close_faction(&config(), &mut next, &mut journal, &county, None);
    assert_eq!(journal.faction.expect("a record").attack, None);
}

#[test]
fn an_act_still_stands_while_its_own_period_closes_and_none_outlives_it() {
    let mut state = at(5);
    for (period, sound) in [(4, false), (5, true), (6, true)] {
        state.faction = Some(coming(&[(1, 1)], period, FOOD));
        let checked = babylon_practice_contract::validate_organizer_state(&state);
        assert_eq!(
            checked.is_ok(),
            sound,
            "an act of period {period} in period 5"
        );
    }
}

#[test]
fn its_table_seats_a_card_for_every_twelve_and_nobody_of_the_states() {
    let table = |rows: &[(u8, u64)]| {
        let mut state = at(4);
        state.faction = Some(coming(rows, 5, FOOD));
        babylon_practice_contract::engagement_state_side(
            None,
            ENGAGEMENT_PAID_WHOLE_BPS,
            &state,
            &StateForces::default(),
            5,
            true,
            None,
        )
    };
    let loads = |rows: &[(u8, u64)]| {
        let mut people: Vec<u64> = practice::state_deck(&table(rows))
            .iter()
            .filter(|card| card.kind == EngagementCardKind::Militia)
            .map(|card| card.people)
            .collect();
        people.sort_unstable();
        people
    };
    assert_eq!(
        loads(&[(1, 3), (2, 2)]),
        [5],
        "a carload from two workplaces"
    );
    assert_eq!(loads(&[(1, 12)]), [12]);
    assert_eq!(loads(&[(1, 20), (2, 9)]), [5, 12, 12]);
    assert_eq!(loads(&[(1, 900)]), [12; ENGAGEMENT_FACTION_CARDS_MAX]);
    let side = table(&[(1, 20), (2, 9)]);
    let deck = practice::state_deck(&side);
    assert!(deck.iter().all(|card| matches!(
        card.kind,
        EngagementCardKind::Militia
            | EngagementCardKind::MilitiaOffer
            | EngagementCardKind::MilitiaLookout
    )));
    let story = |deck: &[EngagementCard]| {
        deck.iter()
            .find(|card| card.kind == EngagementCardKind::MilitiaOffer)
            .map(|card| card.strength)
    };
    assert_eq!(story(&deck), Some(EngagementStrength::Solid));
    let mut promised = side;
    if let Some(faction) = &mut promised.faction {
        faction.program_pays = false;
    }
    assert_eq!(
        story(&practice::state_deck(&promised)),
        Some(EngagementStrength::Thin)
    );
}

#[test]
fn of_those_beaten_one_in_four_leaves_and_the_rest_sit_out_a_period() {
    for (rows, left) in [
        (&[(1, 9), (2, 3)][..], 3),
        (&[(1, 1)], 1),
        (&[(1, 2), (2, 3)], 2),
    ] {
        let people: u64 = rows.iter().map(|(_, people)| people).sum();
        let mut state = at(4);
        state.faction = Some(coming(rows, 5, FOOD));
        let (mut next, journal) = ending(&state, FactionAttackEnd::Beaten);
        let attack = journal
            .faction
            .and_then(|record| record.attack)
            .expect("it came");
        let book = next.faction.clone().expect("it stands");
        assert!(attack.met);
        assert_eq!((attack.left, attack.out), (left, people - left));
        assert_eq!(book.people(), people - left);

        // The founder comes with them, so nobody signs anybody up while they sit out.
        let county = ground(&[place(1, 1_000, 500, 0), place(2, 1_000, 500, 0)]);
        for (period, signs) in [(6, attack.out == 0), (7, true)] {
            next.period = period;
            let mut journal = entries(period);
            babylon_practice_contract::close_faction(
                &config(),
                &mut next,
                &mut journal,
                &county,
                None,
            );
            let signed = journal.faction.expect("a record").signed_up;
            assert_eq!(signed > 0, signs, "period {period}: {signed}");
        }
    }
}

/// With nobody left to sign up, it comes for an organizer who was out working, and not again for five periods.
#[test]
fn it_comes_at_most_every_fifth_period() {
    let config = config();
    let next_act = |came: Option<u64>| {
        let state = at(4);
        let choice = OrganizerChoice::Agitate { site: site() };
        let resolved = agitation::resolve(&config, &state, Some(choice), 100);
        let (mut next, mut journal) = (resolved.state, resolved.journal);
        next.faction = Some(FactionBook {
            plan: None,
            came,
            ..coming(&[(1, 12)], 5, FOOD)
        });
        let county = ground(&[place(1, 1_000, 12, 0)]);
        babylon_practice_contract::close_faction(&config, &mut next, &mut journal, &county, None);
        next.faction.and_then(|book| book.plan).expect("an act").act
    };
    let comes = FactionAct::Attack(FactionTarget::Organizer);
    assert_eq!(next_act(None), comes);
    assert_eq!(next_act(Some(6 - FACTION_ATTACK_PERIODS)), comes);
    assert_eq!(next_act(Some(7 - FACTION_ATTACK_PERIODS)), FactionAct::Wait);
}

/// The Director's pick: "Wait until it has 12". It outnumbers the organizer long before, and only signs people up. Those
/// who sit out a period count for nobody who comes in it, and a campaign may set another number or none.
#[test]
fn it_comes_for_nobody_before_it_has_twelve_on_the_street() {
    let comes = |least: u64, people: u64, resting: u64| {
        let mut config = config();
        let terms = config.faction.as_mut().expect("a faction");
        terms.comes_from_people = least;
        let mut next = at(5);
        next.pending_aid = super::aid::remote_pending().2.state.pending_aid;
        next.faction = Some(FactionBook {
            plan: None,
            out: vec![FactionBeaten {
                site: [1; 32],
                people: resting,
                back: 7,
            }],
            ..coming(&[(1, people)], 5, FOOD)
        });
        let county = ground(&[place(1, 1_000, 500, 0)]);
        practice::close_faction(&config, &mut next, &mut entries(5), &county, None);
        let plan = next.faction.and_then(|book| book.plan).expect("an act");
        plan.act == FactionAct::Attack(FactionTarget::Program(OrganizerAidKind::Remote))
    };
    assert!(!comes(12, 11, 0));
    assert!(comes(12, 12, 0));
    assert!(!comes(12, 14, 3));
    assert!(comes(12, 15, 3));
    assert!(comes(0, 2, 0));
}

/// A militia that waited for its twelve can still be finished: a win over twelve leaves nine, and one more within three
/// periods breaks it up. The one in four who leave are three of twelve.
#[test]
fn a_militia_that_waited_for_twelve_breaks_up_after_two_beatings() {
    let mut state = at(4);
    state.faction = Some(coming(&[(1, 12)], 5, FOOD));
    let (mut next, _) = ending(&state, FactionAttackEnd::Beaten);
    let book = next.faction.as_ref().expect("it stands");
    assert_eq!((book.people(), book.lost.as_slice()), (9, &[5][..]));
    assert_eq!(book.folded, None);
    next.period = 6;
    let going = practice::faction_chance(&config(), &next, 7);
    assert_eq!(
        going,
        FactionChance::BreaksUp,
        "two periods later nobody rests"
    );
}

#[test]
fn beating_it_proves_the_movement_only_where_it_came_for_a_program() {
    for (target, proves) in [(FOOD, true), (FactionTarget::Organizer, false)] {
        let mut state = at(4);
        state.faction = Some(coming(&[(1, 9)], 5, target));
        let (next, journal) = (0..=u8::MAX)
            .map(|key| settle(&state, key))
            .find(|(_, entries)| {
                let record = entries.engagement.as_ref().and_then(|row| row.result());
                record.is_some_and(EngagementResult::came_through)
            })
            .expect("some dice bring us through");
        let attack = journal
            .faction
            .and_then(|record| record.attack)
            .expect("it came");
        assert_eq!(attack.proved, proves);
        let book = next.engagement.expect("the fight leaves a book");
        assert_eq!(book.proven, proves.then_some(5));
        assert_eq!(
            book.fought,
            Vec::<u64>::new(),
            "defending yourself is no attack of your own"
        );
    }
}

#[test]
fn what_it_breaks_up_is_closed_for_one_period() {
    let refusal = |state: &OrganizerState, choice| {
        let command = super::support::command(&config(), state, choice);
        babylon_practice_contract::preview_organizer(&config(), state, &command)
            .expect("a preview")
            .refusal
    };
    let mut state = at(4);
    state.faction = Some(coming(&[(1, 400), (2, 400)], 5, FOOD));
    let (mut next, _) = ending(&state, FactionAttackEnd::BrokeUp);
    let broken = Some(OrganizerRefusal::AidBrokenUp);
    assert_eq!(refusal(&next, OrganizerChoice::LocalAid), broken);
    assert_ne!(refusal(&next, OrganizerChoice::RemoteAid), broken);
    next.period = 6;
    if let Some(book) = &mut next.faction {
        book.plan = None;
    }
    assert_ne!(refusal(&next, OrganizerChoice::LocalAid), broken);

    state.faction = Some(coming(&[(1, 400), (2, 400)], 5, FactionTarget::Organizer));
    let (next, _) = ending(&state, FactionAttackEnd::BrokeUp);
    let hurt = Some(OrganizerRefusal::OrganizerHurt);
    assert_eq!(refusal(&next, OrganizerChoice::LocalAid), hurt);
    assert_ne!(refusal(&next, OrganizerChoice::Hold), hurt);
}

/// How often the fight ends for it, of 256 dice, by its size and by who meets it.
#[test]
fn a_handful_can_be_beaten_by_an_organizer_alone_and_a_mob_cannot() {
    let broke_up = |rows: &[(u8, u64)]| {
        let mut state = at(4);
        state.faction = Some(coming(rows, 5, FOOD));
        (0..=u8::MAX)
            .filter(|key| end(&settle(&state, *key).1) == FactionAttackEnd::BrokeUp)
            .count()
    };
    let table: Vec<usize> = [
        &[(1, 3)][..],
        &[(1, 9)],
        &[(1, 3), (2, 3), (3, 3), (4, 3)],
        &[(1, 40), (2, 40)],
        &[(1, 200), (2, 200), (3, 200), (4, 200)],
    ]
    .into_iter()
    .map(broke_up)
    .collect();
    println!("broke up of 256: {table:?}");
    assert!(table[0] < table[4]);
}
