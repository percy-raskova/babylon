//! Contact on the real tick of the national campaign (the Director's ruling of 2026-12-17): the
//! runtime deals the decks, the period's act fights the engagement the command sealed, the result
//! posts back to the organization's books, and City PD holds the members it captured.

use babylon_practice_contract::{
    EngagementCard, EngagementOutcome, EngagementStatus, OrganizationMemberId, OrganizerChoice,
    OrganizerEngagement, OrganizerOutcome, PublicVenueRecordKind, ENGAGEMENT_HAND_MAX,
    ENGAGEMENT_PASS, ENGAGEMENT_PLAY_MAX, ENGAGEMENT_UNUSED,
};

use super::city_pd_detention_tests::{self as detention, TERMS};
use super::city_pd_witness_tests as fixture;
use super::city_pd_witness_tests::Session;
use crate::organizer_runtime::{self, OrganizerFight};
use babylon_tick::material_world::EngagementOffer;

fn session(name: &str) -> Session {
    let foundation = fixture::national_foundation(name);
    let pd = foundation
        .register
        .city_pd()
        .expect("the national campaign opens with City PD")
        .clone()
        .with_detention(TERMS);
    let register =
        detention::without_doctrine(&foundation, &detention::register_with(&foundation, pd));
    let forces = foundation.forces;
    fixture::controlled_session(foundation, register, None)
        .with_forces(forces)
        .expect("the State's forces bind")
}

/// The fights the organizer's page tells of.
fn told(session: &Session) -> Vec<OrganizerFight> {
    let register = session.material();
    let (config, state, journal) = (
        register.organizer_config().expect("config"),
        register.organizer_state().expect("state"),
        register.organizer_journal().expect("journal"),
    );
    let view = babylon_practice_contract::organizer_view(
        config,
        state,
        journal,
        config.controlled_actor_id,
    )
    .expect("the organizer's view");
    organizer_runtime::fight_history(journal, &view)
}

fn site(session: &Session) -> u64 {
    session
        .material()
        .organizer_config()
        .and_then(|config| config.agitation)
        .expect("the national campaign has agitation terms")
        .workplace_cell
}

/// The strongest cards of `deck`, at most a full hand, by their positions in it.
fn strongest_hand(deck: &[EngagementCard]) -> [u8; ENGAGEMENT_HAND_MAX] {
    let mut order: Vec<usize> = (0..deck.len()).collect();
    order.sort_by_key(|&index| std::cmp::Reverse(deck[index].strength.weight()));
    let mut hand = [ENGAGEMENT_UNUSED; ENGAGEMENT_HAND_MAX];
    for (slot, index) in hand.iter_mut().zip(order) {
        *slot = u8::try_from(index).expect("a deck position");
    }
    hand
}

/// Agitate at the workplace, then hand the engagement there to the engine.
fn fight(session: &mut Session) -> OrganizerEngagement {
    let site = site(session);
    detention::advance_ordering(session, Some(OrganizerChoice::Agitate { site }));
    let offer = session
        .engagement_offer(site)
        .expect("the offer is dealt")
        .expect("the campaign keeps an organizer");
    assert_eq!(offer.period, 2);
    let engagement = OrganizerEngagement {
        site,
        deck: offer.deck_digest,
        hand: strongest_hand(&offer.deck),
        plays: [ENGAGEMENT_UNUSED; ENGAGEMENT_PLAY_MAX],
        auto: true,
        seeks_faction: false,
    };
    detention::advance_ordering(session, Some(OrganizerChoice::Engage(engagement)));
    engagement
}

#[test]
fn the_runtime_deals_the_organization_and_the_state_from_their_books() {
    let session = session("national-contact-offer");
    let site = site(&session);
    let offer = session
        .engagement_offer(site)
        .expect("the offer is dealt")
        .expect("the campaign keeps an organizer");
    let roster = &session
        .material()
        .organizer_state()
        .and_then(|state| state.organization.as_ref())
        .expect("the book")
        .roster;
    let members: Vec<OrganizationMemberId> =
        offer.deck.iter().filter_map(|card| card.member).collect();
    assert_eq!(
        members.len(),
        roster.members().count(),
        "one card a member, none held"
    );
    assert!(offer.state.investigators >= 1);
    assert_eq!(
        offer,
        session
            .engagement_offer(site)
            .expect("dealt again")
            .expect("an offer")
    );
}

#[test]
fn an_engagement_is_fought_posted_back_and_its_captives_held() {
    let mut session = session("national-contact-fight");
    fight(&mut session);
    let register = session.material();
    let entry = register
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .expect("the period's entries");
    assert!(
        entry
            .receipts
            .iter()
            .any(|receipt| receipt.outcome == OrganizerOutcome::Engaged),
        "the act was the engagement: {:?}",
        entry.receipts
    );
    let record = entry
        .engagement
        .as_ref()
        .expect("the journal keeps the fight");
    let result = record.result().expect("the engine fights it to the end");
    assert_ne!(result.outcome, EngagementOutcome::Aborted);
    assert_eq!(
        told(&session),
        [OrganizerFight {
            period: 2,
            site: record.site,
            result: result.clone(),
            militia: false,
            sought: false,
        }],
        "the organizer is told how it ended"
    );
    let state = register.organizer_state().expect("state");
    let book = state.engagement.as_ref().expect("the engagement book");
    assert_eq!(book.fought, vec![2]);
    let roster = &state.organization.as_ref().expect("the book").roster;
    for killed in record.killed_members() {
        assert!(roster.member(killed).is_none(), "the dead leave the roster");
    }
    let held = &register
        .city_pd()
        .and_then(|pd| pd.detention.as_ref())
        .expect("City PD's record")
        .captured;
    let captured = record.captured_members();
    assert_eq!(held.len(), captured.len(), "City PD holds every captive");
    for row in held {
        assert!(captured.contains(&OrganizationMemberId::from_bytes(
            row.detention.participant_id
        )));
        assert_eq!(row.detention.from_period, 3);
    }
    assert!(
        !captured.contains(&roster.organizer().id),
        "the organizer always gets away"
    );

    // The next period opens with the captives held and plays on.
    detention::advance_ordering(&mut session, None);
    assert_eq!(session.material().completed_tick(), 3);
    the_fight_is_on_file_and_brings_officers(&session);

    // A second session of the same campaign fights the same engagement to the same bytes.
    let mut replay = self::session("national-contact-fight");
    fight(&mut replay);
    detention::advance_ordering(&mut replay, None);
    assert_eq!(
        replay.material().canonical_bytes(),
        session.material().canonical_bytes()
    );
}

/// City PD's visit of period 3 read the fight at the venue: it is on file, and it is the one act there that brings
/// officers from outside, though the agitation before it is on file too (ADR504 R3).
fn the_fight_is_on_file_and_brings_officers(session: &Session) {
    assert_eq!(fights_on_record(session), 1);
    let site = site(session);
    let offer = session
        .engagement_offer(site)
        .expect("the offer is dealt")
        .expect("the campaign keeps an organizer");
    let mut on_file: Vec<(u64, bool, bool)> = offer
        .state
        .cases
        .iter()
        .map(|case| {
            (
                case.observed_period,
                case.observed_receipt,
                case.brings_officers,
            )
        })
        .collect();
    on_file.sort_unstable();
    assert_eq!(
        on_file,
        [(0, false, false), (1, true, false), (2, true, true)],
        "the notice, the agitation and the fight"
    );
    assert_eq!(
        offer
            .state
            .outside
            .iter()
            .map(|force| force.cards)
            .sum::<u64>(),
        1,
        "one card of officers for the one fight: {:?}",
        offer.state.outside
    );
}

/// The street fights the venue published.
fn fights_on_record(session: &Session) -> usize {
    session
        .material()
        .public_venue()
        .expect("the national campaign has a venue")
        .records
        .iter()
        .filter(|record| matches!(record.kind, PublicVenueRecordKind::StreetFight { .. }))
        .count()
}

#[test]
fn a_fight_called_off_is_not_on_the_record() {
    let mut session = session("national-contact-called-off");
    let site = site(&session);
    let offer = session
        .engagement_offer(site)
        .expect("the offer is dealt")
        .expect("the campaign keeps an organizer");
    let mut plays = [ENGAGEMENT_UNUSED; ENGAGEMENT_PLAY_MAX];
    plays[0] = ENGAGEMENT_PASS;
    let engagement = OrganizerEngagement {
        site,
        deck: offer.deck_digest,
        hand: strongest_hand(&offer.deck),
        plays,
        auto: false,
        seeks_faction: false,
    };
    detention::advance_ordering(&mut session, Some(OrganizerChoice::Engage(engagement)));
    let outcome = session
        .material()
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .and_then(|entry| entry.engagement.as_ref())
        .and_then(|record| record.result())
        .expect("the journal keeps it")
        .outcome;
    assert_eq!(outcome, EngagementOutcome::Aborted);
    assert_eq!(fights_on_record(&session), 0);
}

#[test]
fn a_stale_deck_refuses_the_engagement_and_nothing_is_fought() {
    let mut session = session("national-contact-stale");
    let site = site(&session);
    let engagement = OrganizerEngagement {
        site,
        deck: [7; 32],
        hand: [
            0,
            ENGAGEMENT_UNUSED,
            ENGAGEMENT_UNUSED,
            ENGAGEMENT_UNUSED,
            ENGAGEMENT_UNUSED,
            ENGAGEMENT_UNUSED,
        ],
        plays: [ENGAGEMENT_UNUSED; ENGAGEMENT_PLAY_MAX],
        auto: true,
        seeks_faction: false,
    };
    detention::advance_ordering(&mut session, Some(OrganizerChoice::Engage(engagement)));
    let register = session.material();
    let record = register
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .and_then(|entry| entry.engagement.as_ref())
        .expect("the refusal is kept");
    assert!(record.result().is_none());
    assert!(record.refusal.is_some());
    assert_eq!(told(&session), [], "no fight, so no news of one");
    assert_eq!(fights_on_record(&session), 0);
    assert!(register
        .organizer_state()
        .and_then(|state| state.engagement.as_ref())
        .is_none_or(|book| book.fought.is_empty()));
}

/// Play every card of the hand as soon as it may be played, the way a player at the table would,
/// replaying the duel locally from the offer to find each next decision.
fn all_in(offer: &EngagementOffer, mut engagement: OrganizerEngagement) -> OrganizerEngagement {
    let mut plays = Vec::new();
    loop {
        let setup = babylon_practice_contract::engagement_setup(
            &engagement,
            &offer.deck,
            &offer.state,
            offer.key,
        )
        .expect("the sealed hand is legal");
        let progress = babylon_practice_contract::replay_engagement(&setup, &plays, false)
            .expect("the plays are legal");
        match progress.status {
            EngagementStatus::Finished(_) => break,
            EngagementStatus::AwaitingMovement { open, .. } => {
                plays.push(open.first().copied().unwrap_or(ENGAGEMENT_PASS));
            }
        }
    }
    engagement.plays = [ENGAGEMENT_UNUSED; ENGAGEMENT_PLAY_MAX];
    for (slot, play) in engagement.plays.iter_mut().zip(plays) {
        *slot = play;
    }
    engagement.auto = false;
    engagement
}

#[test]
fn a_hand_played_card_by_card_is_the_fight_the_tick_replays() {
    let mut session = session("national-contact-all-in");
    let site = site(&session);
    let offer = session
        .engagement_offer(site)
        .expect("the offer is dealt")
        .expect("the campaign keeps an organizer");
    let engagement = all_in(
        &offer,
        OrganizerEngagement {
            site,
            deck: offer.deck_digest,
            hand: strongest_hand(&offer.deck),
            plays: [ENGAGEMENT_UNUSED; ENGAGEMENT_PLAY_MAX],
            auto: false,
            seeks_faction: false,
        },
    );
    let local = babylon_practice_contract::replay_engagement(
        &babylon_practice_contract::engagement_setup(
            &engagement,
            &offer.deck,
            &offer.state,
            offer.key,
        )
        .expect("legal"),
        &babylon_practice_contract::engagement_plays(&engagement),
        false,
    )
    .expect("legal");
    detention::advance_ordering(&mut session, Some(OrganizerChoice::Engage(engagement)));
    let record = session
        .material()
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .and_then(|entry| entry.engagement.clone())
        .expect("the journal keeps the fight");
    assert_eq!(
        record.progress,
        Some(local),
        "the tick fights what the table showed"
    );
}
