//! Going to the county's faction (ADR507): who is found on the street, what a win takes from it, and what picking the
//! fight costs us.
use std::collections::BTreeSet;

use babylon_practice_contract as practice;
use practice::{
    EngagementCard, EngagementCardKind, EngagementStrength, FactionAct, FactionAttackEnd,
    FactionAttackRecord, FactionBeaten, FactionBook, FactionChance, FactionCrew, FactionPlan,
    FactionTarget, MemberRole, OrganizationMember, OrganizerChoice, OrganizerConfig,
    OrganizerEngagement, OrganizerPeriodJournalEntries, OrganizerRefusal, OrganizerState,
    StateForces, ENGAGEMENT_PAID_WHOLE_BPS, ENGAGEMENT_ULTRA_LEFT_ATTACKS,
};

use super::faction::FOOD;
use super::{agitation, faction, organization};

/// A faction of `rows` that signs people up in `period`.
fn recruiting(rows: &[(u8, u64)], period: u64) -> FactionBook {
    FactionBook {
        plan: Some(FactionPlan {
            period,
            act: FactionAct::Recruit,
        }),
        ..faction::coming(rows, period, FOOD)
    }
}

/// Three cadre and the faction `book`, as `period` closes.
fn with_cadre(period: u64, book: FactionBook) -> OrganizerState {
    let mut state = agitation::at_period(&faction::config(), period);
    let organization = state.organization.as_mut().expect("an organization");
    for household in 101..104 {
        let cadre = OrganizationMember::new(
            organization::ORGANIZATION,
            organization::household(household),
            1,
            MemberRole::Cadre,
            8,
        );
        organization.roster = organization.roster.with_member(cadre).expect("a cadre");
    }
    state.faction = Some(book);
    state
}

/// The whole organization goes to the faction, or to the State where `seeks` is false.
fn engagement(state: &OrganizerState, seeks: bool) -> OrganizerEngagement {
    let deck = practice::organizer_movement_deck(
        &faction::config(),
        state,
        faction::site(),
        None,
        &BTreeSet::new(),
    );
    let mut engagement =
        practice::organizer_alone(faction::site(), &deck).expect("the organizer is there");
    engagement.seeks_faction = seeks;
    for (slot, index) in engagement.hand.iter_mut().zip(0..deck.len().min(4)) {
        *slot = u8::try_from(index).expect("a short hand");
    }
    engagement
}

/// Go to them in the period after `state`'s, by the dice of `key`.
fn go(
    config: &OrganizerConfig,
    state: &OrganizerState,
    key: u8,
) -> (OrganizerState, OrganizerPeriodJournalEntries) {
    let period = state.period + 1;
    let deck =
        practice::organizer_movement_deck(config, state, faction::site(), None, &BTreeSet::new());
    let engagement = engagement(state, true);
    let side = practice::engagement_state_side(
        None,
        ENGAGEMENT_PAID_WHOLE_BPS,
        state,
        &StateForces::default(),
        period,
        false,
        None,
    );
    let side = practice::engagement_against(&engagement, state, side);
    let record = practice::fight_engagement(&engagement, &deck, &side, [key; 32], period);
    assert_eq!(record.faction, Some(FactionTarget::Sought));
    let (mut next, mut entries) = (state.clone(), faction::entries(period));
    next.period = period;
    practice::apply_engagement(config, &mut next, &record).expect("the fight posts");
    entries.engagement = Some(record);
    let county = faction::ground(&[
        faction::place(1, 1_000, 500, 0),
        faction::place(2, 1_000, 500, 0),
    ]);
    practice::close_faction(config, &mut next, &mut entries, &county, None);
    (next, entries)
}

/// The first dice by which going to them ends in `wanted`.
fn going(
    config: &OrganizerConfig,
    state: &OrganizerState,
    wanted: FactionAttackEnd,
) -> (OrganizerState, FactionAttackRecord) {
    (0..=u8::MAX)
        .map(|key| go(config, state, key))
        .find(|(_, entries)| faction::end(entries) == wanted)
        .map(|(next, entries)| {
            let attack = entries.faction.and_then(|record| record.attack);
            (next, attack.expect("a fight"))
        })
        .expect("some dice end that way")
}

#[test]
fn only_those_on_the_street_are_found() {
    let mut book = recruiting(&[(1, 9), (2, 3)], 5);
    let found = |book: &FactionBook, period| {
        practice::sought_side(&with_cadre(period - 1, book.clone()), period).map(|side| {
            assert_eq!(side.target, FactionTarget::Sought);
            side.crews
                .iter()
                .map(|crew| (crew.site[0], crew.people))
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(found(&book, 5), Some(vec![(1, 9), (2, 3)]));
    let beaten = |site: u8, people| FactionBeaten {
        site: [site; 32],
        people,
        back: 6,
    };
    book.out = vec![beaten(1, 4), beaten(2, 3)];
    assert_eq!(found(&book, 5), Some(vec![(1, 5)]));
    assert_eq!(found(&book, 6), Some(vec![(1, 9), (2, 3)]));
    book.out = vec![beaten(1, 9), beaten(2, 3)];
    assert_eq!(found(&book, 5), None);

    // Where it comes for us, there is nobody to go and find: we meet it.
    let state = with_cadre(4, faction::coming(&[(1, 9)], 5, FOOD));
    assert_eq!(practice::sought_side(&state, 5), None);
    assert_eq!(
        practice::faction_side(&state, 5).map(|side| side.target),
        Some(FOOD)
    );
}

#[test]
fn an_order_to_go_to_them_is_refused_while_they_are_off_the_street() {
    let refusal = |book: Option<FactionBook>, seeks| {
        let mut state = with_cadre(4, recruiting(&[(1, 9)], 5));
        state.faction = book;
        let choice = OrganizerChoice::Engage(engagement(&state, seeks));
        let command = super::support::command(&faction::config(), &state, choice);
        practice::preview_organizer(&faction::config(), &state, &command)
            .expect("a preview")
            .refusal
    };
    let nobody = Some(OrganizerRefusal::FactionOffTheStreet);
    let mut resting = recruiting(&[(1, 9)], 5);
    resting.out = vec![FactionBeaten {
        site: [1; 32],
        people: 9,
        back: 6,
    }];
    assert_eq!(refusal(Some(recruiting(&[(1, 9)], 5)), true), None);
    assert_eq!(refusal(Some(resting.clone()), true), nobody);
    assert_eq!(refusal(None, true), nobody);
    // The State is still there to fight.
    assert_eq!(refusal(Some(resting), false), None);
}

#[test]
fn a_win_takes_one_in_four_and_the_rest_are_off_the_street_for_a_turn() {
    let state = with_cadre(4, recruiting(&[(1, 9), (2, 3)], 5));
    let (next, attack) = going(&faction::config(), &state, FactionAttackEnd::Beaten);
    assert_eq!((attack.came, attack.left, attack.out), (12, 3, 9));
    let book = next.faction.as_ref().expect("it stands");
    // It signed somebody up that turn too: it was not coming for anybody, and it does not count as having come.
    assert_eq!(book.people(), 12 - 3 + 1);
    assert_eq!(book.came, None);
    assert_eq!(
        book.on_the_street(6)
            .iter()
            .map(|crew| crew.people)
            .sum::<u64>(),
        1
    );
    assert_eq!(book.on_the_street(7), book.crews);
}

#[test]
fn going_to_them_proves_nothing_and_counts_as_an_attack_of_our_own() {
    let state = with_cadre(4, recruiting(&[(1, 9)], 5));
    let (next, attack) = going(&faction::config(), &state, FactionAttackEnd::Beaten);
    let engagement = next.engagement.expect("a fight on the books");
    assert!(!attack.proved);
    assert_eq!((engagement.proven, engagement.fought), (None, vec![5]));
}

#[test]
fn losing_to_them_closes_nothing() {
    let state = with_cadre(4, recruiting(&[(1, 100), (2, 100)], 5));
    let (next, attack) = going(&faction::config(), &state, FactionAttackEnd::BrokeUp);
    let book = next.faction.expect("it stands");
    assert_eq!((attack.left, attack.out, book.broke_up), (0, 0, None));
    assert_eq!(book.people(), 201);
}

#[test]
fn the_county_hears_that_we_picked_it_and_harder_where_we_keep_picking_it() {
    let story = |fought: Vec<u64>, book| {
        let mut state = with_cadre(4, book);
        state.engagement.get_or_insert_default().fought = fought;
        let side = practice::engagement_state_side(
            None,
            ENGAGEMENT_PAID_WHOLE_BPS,
            &state,
            &StateForces::default(),
            5,
            false,
            None,
        );
        let side = practice::engagement_against(&engagement(&state, true), &state, side);
        let told = |card: &&EngagementCard| card.kind == EngagementCardKind::Narrative;
        assert_eq!(practice::state_deck(&side).iter().filter(told).count(), 0);
        // It lies on top of what they draw, so no card of theirs crowds it out.
        practice::state_on_top(&side, 0)
            .iter()
            .filter(told)
            .map(|card| card.strength)
            .collect::<Vec<_>>()
    };
    let going = || recruiting(&[(1, 9)], 5);
    let often: Vec<u64> = (0..).take(ENGAGEMENT_ULTRA_LEFT_ATTACKS).collect();
    assert_eq!(story(vec![], going()), [EngagementStrength::Solid]);
    assert_eq!(story(often.clone(), going()), [EngagementStrength::Heavy]);
    // Meeting it when it comes for a program is no fight of our picking.
    assert_eq!(story(often, faction::coming(&[(1, 9)], 5, FOOD)), []);
}

#[test]
fn what_a_win_takes_is_the_campaigns_to_set() {
    let mut config = faction::config();
    let state = with_cadre(4, recruiting(&[(1, 9), (2, 3)], 5));
    let terms = config.faction.as_mut().expect("a faction");
    (terms.beaten_leave_one_in, terms.beaten_out_periods) = (2, 3);
    let (next, attack) = going(&config, &state, FactionAttackEnd::Beaten);
    assert_eq!((attack.left, attack.out), (6, 6));
    let book = next.faction.expect("it stands");
    let about = |period| {
        let crews: Vec<FactionCrew> = book.on_the_street(period);
        crews.iter().map(|crew| crew.people).sum::<u64>()
    };
    assert_eq!([6, 7, 8, 9].map(about), [1, 1, 1, 7]);

    // Nobody to divide by and a rest past a year are no numbers to play with.
    for (one_in, periods, sound) in [(0, 1, false), (1, 0, true), (4, 13, true), (4, 14, false)] {
        let terms = config.faction.as_mut().expect("a faction");
        (terms.beaten_leave_one_in, terms.beaten_out_periods) = (one_in, periods);
        assert_eq!(practice::validate_organizer_config(&config).is_ok(), sound);
        assert_eq!(practice::initial_organizer_state(&config).is_ok(), sound);
    }
}

/// One more period of `state` with nobody fighting.
fn quiet(config: &OrganizerConfig, state: &mut OrganizerState) -> OrganizerPeriodJournalEntries {
    state.period += 1;
    let mut entries = faction::entries(state.period);
    let county = faction::ground(&[
        faction::place(1, 1_000, 500, 0),
        faction::place(2, 1_000, 500, 0),
    ]);
    practice::close_faction(config, state, &mut entries, &county, None);
    entries
}

#[test]
fn two_wins_within_three_turns_break_a_small_one_up_and_no_other_forms_for_a_year() {
    let config = faction::config();
    let state = with_cadre(4, recruiting(&[(1, 9), (2, 3)], 5));
    assert_eq!(
        practice::faction_chance(&config, &state, 5),
        FactionChance::Thins
    );
    let (mut next, _) = going(&config, &state, FactionAttackEnd::Beaten);
    assert_eq!(next.faction.as_ref().expect("it stands").lost, [5]);
    // The rest are off the street for a period, and back in the second and the third.
    quiet(&config, &mut next);
    let mut later = next.clone();
    let mut too_late = next.clone();
    quiet(&config, &mut later);
    quiet(&config, &mut too_late);
    quiet(&config, &mut too_late);
    for state in [&next, &later] {
        assert_eq!(
            practice::faction_chance(&config, state, state.period + 1),
            FactionChance::BreaksUp
        );
        let (gone, attack) = going(&config, state, FactionAttackEnd::Beaten);
        assert!(attack.left > 0);
        let book = gone.faction.as_ref().expect("the book says when");
        assert_eq!((book.people(), book.folded), (0, Some(gone.period)));
    }
    assert_eq!(
        practice::faction_chance(&config, &too_late, too_late.period + 1),
        FactionChance::Thins
    );
    let (stands, _) = going(&config, &too_late, FactionAttackEnd::Beaten);
    let book = stands.faction.expect("it stands");
    assert_eq!((book.folded, book.lost), (None, vec![9]));

    let (mut gone, _) = going(&config, &next, FactionAttackEnd::Beaten);
    for _ in 0..13 {
        let entries = quiet(&config, &mut gone);
        assert_eq!(entries.faction, None);
        assert_eq!(practice::sought_side(&gone, gone.period + 1), None);
    }
    let formed = quiet(&config, &mut gone).faction.expect("another forms");
    assert!(formed.formed);
    let book = gone.faction.expect("another");
    assert_eq!((book.formed, book.people(), book.folded), (21, 1, None));
}

#[test]
fn a_dozen_left_hold_it_together() {
    let config = faction::config();
    let mut book = recruiting(&[(1, 40)], 5);
    book.lost = vec![3];
    let state = with_cadre(4, book);
    assert_eq!(
        practice::faction_chance(&config, &state, 5),
        FactionChance::Thins
    );
    let (next, _) = going(&config, &state, FactionAttackEnd::Beaten);
    let book = next.faction.expect("it stands");
    assert_eq!((book.folded, book.lost), (None, vec![3, 5]));

    // Of thirteen a win may take enough or not: the table says how few are few enough.
    let mut book = recruiting(&[(1, 13)], 5);
    book.lost = vec![3];
    let state = with_cadre(4, book);
    assert_eq!(
        practice::faction_chance(&config, &state, 5),
        FactionChance::MayBreakUp { under: 12 }
    );
}

#[test]
fn what_breaks_it_up_is_the_campaigns_to_set() {
    let with = |losses, within, under, gone| {
        let mut config = faction::config();
        let rule = &mut config.faction.as_mut().expect("a faction").break_up;
        rule.losses = losses;
        rule.within_periods = within;
        rule.under_people = under;
        rule.gone_periods = gone;
        config
    };
    let mut book = recruiting(&[(1, 9)], 5);
    book.lost = vec![4];
    let state = with_cadre(4, book);
    let folds = |config: &OrganizerConfig, state: &OrganizerState| {
        let (next, _) = going(config, state, FactionAttackEnd::Beaten);
        next.faction.expect("a book").folded.is_some()
    };
    assert!(folds(&with(2, 3, 12, 13), &state));
    assert!(!folds(&with(0, 3, 12, 13), &state));
    assert!(!folds(&with(3, 3, 12, 13), &state));
    assert!(!folds(&with(2, 3, 2, 13), &state));
    // One loss is enough where the campaign says one.
    let first = with_cadre(4, recruiting(&[(1, 9)], 5));
    assert!(folds(&with(1, 0, 12, 13), &first));

    for (losses, within, gone, sound) in [
        (13, 13, 52, true),
        (14, 3, 13, false),
        (2, 14, 13, false),
        (2, 3, 53, false),
    ] {
        let config = with(losses, within, 12, gone);
        assert_eq!(practice::validate_organizer_config(&config).is_ok(), sound);
    }
}
