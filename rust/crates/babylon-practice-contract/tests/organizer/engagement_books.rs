//! What a fight leaves in the organization's books: readiness, proof, materiel and the State's spent reserves.

use babylon_kernel::H3CellId;
use babylon_practice_contract::{
    AgitationBook, EngagementAct, EngagementCard, EngagementCardKind, EngagementLoss,
    EngagementOutcome, EngagementProgress, EngagementResult, EngagementRound, EngagementSide,
    EngagementStatus, EngagementStrength, EngagementTurn, EngagementWord, ForceJurisdiction,
    ForceKind, ForcePayroll, OrganizerConfig, OrganizerEngagementRecord, OrganizerState,
    StateForces, AGITATION_SITE_UNITS, ENGAGEMENT_PAID_WHOLE_BPS, ENGAGEMENT_READINESS_UNITS,
};

use super::agitation::{self, HEXAGON};

fn held(tag: u8) -> EngagementCard {
    EngagementCard::derive(
        EngagementCardKind::Captured,
        &[tag],
        EngagementStrength::Solid,
        0,
    )
}

/// A fight that went the movement's way and moved nothing.
fn clean() -> EngagementResult {
    EngagementResult {
        outcome: EngagementOutcome::Clean,
        approach_won: true,
        decisive: false,
        escaped: true,
        word: EngagementWord::Even,
        lost: vec![],
        captured: vec![],
        reserves_spent: vec![],
        readiness_played: 0,
    }
}

/// The card of officers a force from outside the city played.
fn sent(force: ForceKind) -> EngagementTurn {
    let tag = [u8::from(force == ForceKind::Federal)];
    let mut card =
        EngagementCard::derive(EngagementCardKind::Qrf, &tag, EngagementStrength::Heavy, 12);
    card.force = Some(force);
    EngagementTurn {
        round: EngagementRound::Contact,
        side: EngagementSide::State,
        act: EngagementAct::Play(0),
        card: Some(card),
        draw: None,
    }
}

fn fought(period: u64, result: EngagementResult) -> OrganizerEngagementRecord {
    let turns = result.reserves_spent.iter().copied().map(sent).collect();
    OrganizerEngagementRecord {
        period,
        site: HEXAGON,
        hand: vec![],
        auto: true,
        progress: Some(EngagementProgress {
            state_hand: vec![],
            turns,
            // The street is held where the officers are beaten.
            rounds: vec![(
                EngagementRound::Contact,
                result.outcome != EngagementOutcome::Blown,
            )],
            status: EngagementStatus::Finished(result),
        }),
        refusal: None,
        faction: None,
    }
}

/// A campaign whose crowd at the site was agitated twice.
fn campaign() -> (OrganizerConfig, OrganizerState) {
    let config = agitation::agitating();
    let mut state = agitation::at_period(&config, 3);
    let mut book = AgitationBook::default();
    for _ in 0..2 {
        book.agitate(site(), agitation::class(&config));
    }
    state.agitation = Some(book);
    (config, state)
}

fn forces() -> StateForces {
    let force = |kind, actor_id, jurisdiction| {
        Some(ForcePayroll {
            kind,
            actor_id,
            jurisdiction,
            positions: 100,
            hours_per_position: 160,
            hourly_wage_micros: 1,
            payroll_micros: 16_000,
            payroll_site_account_id: [1; 32],
            detention: None,
        })
    };
    StateForces {
        state_police: force(ForceKind::StatePolice, 26, ForceJurisdiction::State(*b"26")),
        federal: force(ForceKind::Federal, 1, ForceJurisdiction::Nation),
    }
}

fn site() -> H3CellId {
    agitation::cell(HEXAGON)
}

fn post(
    config: &OrganizerConfig,
    state: &mut OrganizerState,
    period: u64,
    result: EngagementResult,
) {
    babylon_practice_contract::apply_engagement(config, state, &fought(period, result))
        .expect("the fight is posted");
}

#[test]
fn the_word_won_readies_the_crowd_and_the_word_lost_tires_it() {
    let after = |word, readiness_played| {
        let (config, mut state) = campaign();
        post(
            &config,
            &mut state,
            4,
            EngagementResult {
                word,
                readiness_played,
                ..clean()
            },
        );
        state
            .agitation
            .expect("the campaign agitates")
            .units(site(), agitation::class(&config))
    };
    let before = 2 * AGITATION_SITE_UNITS;
    let one_card = ENGAGEMENT_READINESS_UNITS;
    assert_eq!(after(EngagementWord::Even, 0), before);
    assert_eq!(after(EngagementWord::Even, 1), before - one_card);
    assert_eq!(after(EngagementWord::Won, 0), before + AGITATION_SITE_UNITS);
    assert_eq!(
        after(EngagementWord::Won, 1),
        before + AGITATION_SITE_UNITS - one_card
    );
    assert_eq!(after(EngagementWord::Lost, 0), before - one_card);
    // It cannot tire a crowd it no longer has.
    assert_eq!(after(EngagementWord::Lost, 9), 0);
}

#[test]
fn the_first_fight_it_comes_through_proves_the_organization_from_then_on() {
    let (config, mut state) = campaign();
    let proven = |state: &OrganizerState| state.engagement.as_ref().and_then(|book| book.proven);
    let blown = EngagementResult {
        outcome: EngagementOutcome::Blown,
        ..clean()
    };
    post(&config, &mut state, 4, blown);
    assert_eq!(proven(&state), None);
    let misread = EngagementResult {
        word: EngagementWord::Lost,
        ..clean()
    };
    post(&config, &mut state, 5, misread);
    assert_eq!(proven(&state), None, "the county read it the State's way");
    post(&config, &mut state, 6, clean());
    assert_eq!(proven(&state), Some(6));
    post(&config, &mut state, 7, clean());
    assert_eq!(proven(&state), Some(6), "proven once");
}

#[test]
fn captured_materiel_stays_until_it_is_lost_again() {
    let (config, mut state) = campaign();
    let cards = |state: &OrganizerState| {
        let mut ids: Vec<_> = state
            .engagement
            .as_ref()
            .map(|book| book.captured.iter().map(|card| card.id).collect())
            .unwrap_or_default();
        ids.sort_unstable();
        ids
    };
    let mut both = vec![held(1).id, held(2).id];
    both.sort_unstable();
    post(
        &config,
        &mut state,
        4,
        EngagementResult {
            captured: vec![held(1), held(2)],
            ..clean()
        },
    );
    assert_eq!(cards(&state), both);
    let lost = EngagementLoss {
        card: held(1),
        fate: None,
        draw: None,
    };
    post(
        &config,
        &mut state,
        5,
        EngagementResult {
            lost: vec![lost],
            ..clean()
        },
    );
    assert_eq!(cards(&state), vec![held(2).id]);
}

/// Officers beaten in one period are off the street the next and back the one after; those who beat us are back at once.
#[test]
fn officers_we_beat_are_away_for_a_period_and_officers_who_beat_us_are_not() {
    let (config, mut state) = campaign();
    let forces = forces();
    let ready = |state: &OrganizerState, period| {
        // Two acts on file: one card of officers from each force.
        babylon_practice_contract::engagement_outside_forces(state, &forces, period, 2)
            .into_iter()
            .map(|sent| sent.force)
            .collect::<Vec<_>>()
    };
    let all = vec![ForceKind::StatePolice, ForceKind::Federal];
    assert_eq!(ready(&state, 4), all);
    let spent = EngagementResult {
        reserves_spent: vec![ForceKind::StatePolice],
        ..clean()
    };
    let mut lost = state.clone();
    post(&config, &mut state, 4, spent.clone());
    assert_eq!(ready(&state, 5), vec![ForceKind::Federal]);
    assert_eq!(ready(&state, 6), all);
    let blown = EngagementResult {
        outcome: EngagementOutcome::Blown,
        ..spent
    };
    post(&config, &mut lost, 4, blown);
    assert_eq!(ready(&lost, 5), all);
}

/// City PD's own patrols too: two we beat are two fewer on the street next period, and none are missing if they beat us.
#[test]
fn patrols_we_beat_are_off_the_street_for_a_period() {
    let (config, opening) = campaign();
    let patrols = |state: &OrganizerState, period| {
        let side = babylon_practice_contract::engagement_state_side(
            None,
            ENGAGEMENT_PAID_WHOLE_BPS,
            state,
            &forces(),
            period,
            false,
            None,
        );
        babylon_practice_contract::state_deck(&side)
            .iter()
            .filter(|card| card.kind == EngagementCardKind::Patrol)
            .count()
    };
    let after = |won| {
        let mut record = fought(4, clean());
        let progress = record.progress.as_mut().expect("a fight");
        progress.rounds = vec![(EngagementRound::Contact, won)];
        progress.turns = (0..2_u8)
            .map(|tag| {
                let mut patrol = EngagementCard::derive(
                    EngagementCardKind::Patrol,
                    &[tag],
                    EngagementStrength::Solid,
                    2,
                );
                patrol.force = Some(ForceKind::CityPd);
                EngagementTurn {
                    card: Some(patrol),
                    ..sent(ForceKind::StatePolice)
                }
            })
            .collect();
        let mut state = opening.clone();
        babylon_practice_contract::apply_engagement(&config, &mut state, &record)
            .expect("the fight is posted");
        [5, 6].map(|period| patrols(&state, period))
    };
    assert_eq!(patrols(&opening, 5), 3);
    assert_eq!(after(true), [1, 3]);
    assert_eq!(after(false), [3, 3]);
}

#[test]
fn an_action_called_off_leaves_the_books_as_they_were() {
    let (config, mut state) = campaign();
    let before = state.clone();
    let off = EngagementResult {
        outcome: EngagementOutcome::Aborted,
        word: EngagementWord::Lost,
        readiness_played: 1,
        reserves_spent: vec![ForceKind::Federal],
        ..clean()
    };
    post(&config, &mut state, 4, off);
    assert_eq!(state, before);
}
