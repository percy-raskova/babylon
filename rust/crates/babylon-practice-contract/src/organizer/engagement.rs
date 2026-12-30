//! Contact in the organizer's period: the engagement as the period's act, the decks the period opens
//! with, and what a fought duel leaves in the organization's books (the Director's ruling of
//! 2026-12-17).
//!
//! The duel itself is [`crate::replay_engagement`]. This module binds it to the organizer: the
//! movement's deck is read from the organization book, the agitation book and what earlier
//! engagements captured; the dice key is the campaign seed's `organizer/engagement` stream at the
//! period; and the result posts back here (members killed leave the roster, readiness is spent or
//! raised at the site, captured materiel joins the deck) and, through the period's journal, to City PD,
//! which holds the members captured.

use std::collections::BTreeSet;

use babylon_kernel::content_digest;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId, RngDomain};
use babylon_kernel::rng;
use babylon_kernel::H3CellId;
use serde::{Deserialize, Serialize};

use super::{
    FactionTarget, OrganizationBook, OrganizerChoice, OrganizerConfig, OrganizerEngagement,
    OrganizerError, OrganizerOutcome, OrganizerReceipt, OrganizerRefusal, OrganizerState,
};
use crate::{
    CityPdCase, CityPdCaseSource, CityPdCaseStatus, CityPdConfig, EngagementCard,
    EngagementCardKind, EngagementError, EngagementFate, EngagementFileCase, EngagementInformant,
    EngagementOutcome, EngagementOutsideForce, EngagementProgress, EngagementResult,
    EngagementSanctuary, EngagementSetup, EngagementStateSide, EngagementWord, ForceKind,
    OrganizationMemberId, StateForces, ENGAGEMENT_HAND_MAX, ENGAGEMENT_INFORMANT_CARDS_MAX,
    ENGAGEMENT_PASS, ENGAGEMENT_READINESS_UNITS, ENGAGEMENT_SANCTUARY_CARDS_MAX,
    ENGAGEMENT_ULTRA_LEFT_WINDOW, ENGAGEMENT_UNUSED,
};

/// The stream of the campaign seed an engagement's dice are drawn from.
pub const ENGAGEMENT_RNG_DOMAIN: &str = "organizer/engagement";

/// The periods officers whom the movement beat stay away for: the period of the fight and the next (ADR508). Officers
/// who beat the movement are back at once.
///
/// Designed (Amendment AO), on the page the Director approved on 25 December 2026 ("Build it that way"). (1) Gameplay: a
/// setback is something the movement wins, so losing on purpose no longer clears the street. (2) Realism: officers who
/// were beaten back are not on call the next week. (3) Effort to principle: it needs the force rosters the State's
/// capture does not hold.
pub const ENGAGEMENT_RESERVE_RECOVERY_PERIODS: u64 = 2;

/// The officers of one force whom the organization beat in one fight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementReserveSpent {
    pub force: ForceKind,
    pub period: u64,
    /// The cards of officers the force played (ADR504 R3): one is not written.
    #[serde(default = "one_card", skip_serializing_if = "is_one_card")]
    pub cards: u64,
}

const fn one_card() -> u64 {
    1
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes the field by reference"
)]
const fn is_one_card(cards: &u64) -> bool {
    *cards == 1
}

/// What the organization's engagements left between periods.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementBook {
    /// The State materiel the organization captured, as its own cards, in card-identity order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub captured: Vec<EngagementCard>,
    /// The periods the organization fought an engagement it did not abort, within the ultra-left
    /// window, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fought: Vec<u64>,
    /// The officers the organization beat who are still off the street, in force order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reserves_spent: Vec<EngagementReserveSpent>,
    /// The first period the organization came through an engagement
    /// ([`EngagementResult::came_through`]): from it on, the provision it brings its members counts
    /// as proven in the class orientation. None until then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proven: Option<u64>,
    /// The household pools of the organization's county with people standing with the movement
    /// as the last period closed (ADR368): the [`ENGAGEMENT_SANCTUARY_CARDS_MAX`] with the most, in
    /// household order. The next period's fights deal those of the fight's county.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sanctuary: Vec<EngagementSanctuary>,
    /// The household pools of the organization's county with persons who would inform for City
    /// PD as the last period closed (ADR369): the [`ENGAGEMENT_INFORMANT_CARDS_MAX`] with the
    /// most, in household order. The State's deck deals those of the fight's county, only while
    /// the State holds the informant.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub informants: Vec<EngagementInformant>,
}

/// Keeps the household pools that stood with the movement as a period closed for the next
/// period's fights: those living in `county`, the county the organization's fights are dealt in,
/// the [`ENGAGEMENT_SANCTUARY_CARDS_MAX`] with the most (ties by household), in household order,
/// with pools of no one dropped (ADR368 as amended 2026-12-18). A state with no engagement book
/// gets one only where some pool there stands with the movement.
pub fn keep_engagement_sanctuary(
    state: &mut OrganizerState,
    sanctuary: &[EngagementSanctuary],
    county: Option<[u8; 5]>,
) {
    let kept = crate::engagement_household_pools(sanctuary, county, ENGAGEMENT_SANCTUARY_CARDS_MAX);
    match state.engagement.as_mut() {
        Some(book) => book.sanctuary = kept,
        None if kept.is_empty() => {}
        None => {
            state.engagement = Some(EngagementBook {
                sanctuary: kept,
                ..EngagementBook::default()
            });
        }
    }
}

/// Keeps the household pools City PD could run informants from as a period closed for the next
/// period's fights: those living in `county`, the county the organization's fights are dealt in,
/// the [`ENGAGEMENT_INFORMANT_CARDS_MAX`] with the most persons who would inform (ties by
/// household), in household order, with pools of no one dropped (ADR369 as amended 2026-12-18).
/// A state with no engagement book gets one only where some pool there would inform.
pub fn keep_engagement_informants(
    state: &mut OrganizerState,
    informants: &[EngagementInformant],
    county: Option<[u8; 5]>,
) {
    let kept =
        crate::engagement_household_pools(informants, county, ENGAGEMENT_INFORMANT_CARDS_MAX);
    match state.engagement.as_mut() {
        Some(book) => book.informants = kept,
        None if kept.is_empty() => {}
        None => {
            state.engagement = Some(EngagementBook {
                informants: kept,
                ..EngagementBook::default()
            });
        }
    }
}

/// Why an engagement the organizer committed could not be fought as sealed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerEngagementRefusal {
    /// The movement's deck as the period opened is not the deck the hand was sealed from.
    DeckChanged,
    /// The hand names a position the deck does not hold, or one twice.
    HandInvalid,
    /// The plays end before the duel does.
    Unfinished,
    /// The duel refused the hand or the plays.
    Duel(EngagementError),
}

/// The engagement of one period, as the journal keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerEngagementRecord {
    pub period: u64,
    pub site: u64,
    /// The hand the organizer sealed, in the order it was loaded.
    pub hand: Vec<EngagementCard>,
    /// Whether the engine played the hand.
    pub auto: bool,
    /// The duel as it was fought, finished; none where it was refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<EngagementProgress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<OrganizerEngagementRefusal>,
    /// What the county's faction came for, where the fight was with it and not with the State (ADR481).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction: Option<FactionTarget>,
}

impl OrganizerEngagementRecord {
    /// The finished duel's result, where the engagement was fought.
    #[must_use]
    pub fn result(&self) -> Option<&EngagementResult> {
        self.progress.as_ref().and_then(EngagementProgress::result)
    }

    /// The members the State took in the engagement, whom it holds in the carceral pipeline. A faction holds nobody.
    #[must_use]
    pub fn captured_members(&self) -> Vec<OrganizationMemberId> {
        if self.faction.is_some() {
            return Vec::new();
        }
        self.members_with(EngagementFate::Captured)
    }

    /// The members a faction beat up in the engagement: those a fight with the State would have cost their freedom.
    #[must_use]
    pub fn members_beaten(&self) -> Vec<OrganizationMemberId> {
        if self.faction.is_none() {
            return Vec::new();
        }
        self.members_with(EngagementFate::Captured)
    }

    /// The members killed in the engagement.
    #[must_use]
    pub fn killed_members(&self) -> Vec<OrganizationMemberId> {
        self.members_with(EngagementFate::Killed)
    }

    /// The cards of officers `force` played in the engagement: City PD's are patrols, and the others' are sent.
    fn officer_cards_played(&self, force: ForceKind) -> u64 {
        let played = self
            .progress
            .iter()
            .flat_map(|progress| &progress.turns)
            .filter_map(|turn| turn.card.as_ref())
            .filter(|card| {
                matches!(
                    card.kind,
                    EngagementCardKind::Qrf | EngagementCardKind::Patrol
                ) && card.force == Some(force)
            })
            .count();
        u64::try_from(played).unwrap_or(u64::MAX)
    }

    fn members_with(&self, fate: EngagementFate) -> Vec<OrganizationMemberId> {
        self.result()
            .map(|result| {
                result
                    .lost
                    .iter()
                    .filter(|loss| loss.fate == Some(fate))
                    .filter_map(|loss| loss.card.member)
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// The dice key of the organization's engagement in `period`: the campaign seed's
/// [`ENGAGEMENT_RNG_DOMAIN`] stream, carried by the organization's actor identity.
///
/// # Errors
///
/// [`OrganizerError::InvalidState`] when the replay identity cannot key the stream.
pub fn engagement_key(
    session: &ReplaySessionId,
    seed: ReplaySeed,
    period: u64,
    organization: u64,
) -> Result<[u8; 32], OrganizerError> {
    let domain =
        RngDomain::try_from(ENGAGEMENT_RNG_DOMAIN).map_err(|_| OrganizerError::InvalidState)?;
    rng::seed_for(session, seed, period, &domain, &organization.to_be_bytes())
        .map_err(|_| OrganizerError::InvalidState)
}

/// The digest a hand is sealed against: SHA-256 over the deck's card identities in order.
#[must_use]
pub fn engagement_deck_digest(deck: &[EngagementCard]) -> [u8; 32] {
    let mut bytes = Vec::with_capacity(32 * deck.len() + 32);
    bytes.extend_from_slice(b"babylon.engagement-deck.v1\0");
    for card in deck {
        bytes.extend_from_slice(&card.id);
    }
    content_digest::sha256_of(&bytes)
}

/// The readiness the campaign's class holds at `site` in `state`.
fn readiness_at(config: &OrganizerConfig, state: &OrganizerState, site: u64) -> u32 {
    let (Some(target), Some(book), Ok(cell)) = (
        super::agitation::target(config),
        state.agitation.as_ref(),
        H3CellId::try_from(site),
    ) else {
        return 0;
    };
    book.units(cell, target)
}

/// The movement's deck for an engagement at `site`, in `county`, as `state` opens the period, in
/// card-identity order. Members in `held`, members whose detention the book carries and members
/// whose ties are quiet this period are not dealt. Its sanctuary is the book's pools of `county`
/// alone (ADR368 as amended 2026-12-18); a fight in no known county is dealt none. A campaign
/// with no organization book has no deck.
#[must_use]
pub fn organizer_movement_deck(
    config: &OrganizerConfig,
    state: &OrganizerState,
    site: u64,
    county: Option<[u8; 5]>,
    held: &BTreeSet<OrganizationMemberId>,
) -> Vec<EngagementCard> {
    let Some(book) = state.organization.as_ref() else {
        return Vec::new();
    };
    let period = state.period.saturating_add(1);
    let mut unavailable = held.clone();
    unavailable.extend(
        book.detentions
            .iter()
            .map(|item| OrganizationMemberId::from_bytes(item.detention.participant_id)),
    );
    unavailable.extend(
        book.cold
            .iter()
            .filter(|row| row.quiet(period))
            .map(|row| row.member),
    );
    if let Some(faction) = &state.faction {
        unavailable.extend(faction.hurt(period));
    }
    let (captured, sanctuary) =
        state
            .engagement
            .as_ref()
            .map_or((&[][..], &[][..]), |engagement| {
                (
                    engagement.captured.as_slice(),
                    engagement.sanctuary.as_slice(),
                )
            });
    crate::movement_deck(
        &book.roster,
        &unavailable,
        &book.investigated_workplaces,
        readiness_at(config, state, site),
        site,
        captured,
        &crate::engagement_household_pools(sanctuary, county, ENGAGEMENT_SANCTUARY_CARDS_MAX),
    )
}

/// The cards of `force`'s officers still off the street in `period`, since the movement beat them (ADR508).
fn cards_away(state: &OrganizerState, force: ForceKind, period: u64) -> u64 {
    let beaten = state
        .engagement
        .as_ref()
        .map_or(&[][..], |book| book.reserves_spent.as_slice());
    beaten
        .iter()
        .filter(|row| {
            row.force == force
                && period
                    < row
                        .period
                        .saturating_add(ENGAGEMENT_RESERVE_RECOVERY_PERIODS)
        })
        .map(|row| row.cards)
        .sum()
}

/// The officers the forces above City PD can send in `period`, one card for each of the movement's `acts`, the
/// fights and called strikes the file documents (ADR504 R3): the state police answer the first, the federal agents the second, and so on in turn, each
/// less the cards still away from a fight of the last [`ENGAGEMENT_RESERVE_RECOVERY_PERIODS`] periods.
#[must_use]
pub fn engagement_outside_forces(
    state: &OrganizerState,
    forces: &StateForces,
    period: u64,
    acts: usize,
) -> Vec<EngagementOutsideForce> {
    let carried: Vec<(ForceKind, u64)> = [ForceKind::StatePolice, ForceKind::Federal]
        .into_iter()
        .filter_map(|kind| forces.get(kind).map(|force| (kind, force.positions)))
        .collect();
    crate::outside_forces(&carried, acts, |kind| cards_away(state, kind, period))
}

/// City PD's part of the State's side of a fight.
#[derive(Debug, Clone, Copy)]
pub struct EngagementCityPd<'a> {
    pub config: &'a CityPdConfig,
    pub cases: &'a [CityPdCase],
    /// The records of the acts the forces above City PD answer with officers, by source
    /// ([`crate::PublicVenueRecordKind::brings_officers`]).
    pub answered: &'a BTreeSet<[u8; 32]>,
}

/// The State's side of the organization's county in `period`, as a fight reads it: City PD's visits and the cases
/// of its file that still count, a case whose act is over a year old bringing nothing (no file and one investigator
/// where the campaign plays no City PD), the officers the forces above it send for the fights and called strikes
/// those cases document,
/// `paid_bps`, the share of City PD's payroll the county paid, the ultra-left check, and, when
/// `informant`, the State holding the informant node (ADR369), the informants the book kept in
/// `fight_county` (ADR369 as amended 2026-12-18).
#[must_use]
pub fn engagement_state_side(
    city_pd: Option<EngagementCityPd<'_>>,
    paid_bps: u16,
    state: &OrganizerState,
    forces: &StateForces,
    period: u64,
    informant: bool,
    fight_county: Option<[u8; 5]>,
) -> EngagementStateSide {
    let (county, investigators, filed) = city_pd.map_or(([0; 5], 1, &[][..]), |city_pd| {
        let config = city_pd.config;
        (config.county, config.visits_per_period, city_pd.cases)
    });
    // The fights and called strikes the counting cases document, each once however many cases rest on it.
    let mut acts = BTreeSet::new();
    let mut cases = Vec::with_capacity(filed.len());
    for case in filed {
        let row = EngagementFileCase {
            case_id: case.case_id,
            observed_receipt: case.source_kind == CityPdCaseSource::ObservedOrganizerReceipt,
            brings_officers: city_pd
                .is_some_and(|city_pd| city_pd.answered.contains(&case.source_id)),
            open: case.status == CityPdCaseStatus::Open,
            observed_period: case.observed_period,
        };
        if !row.counts_in(period) {
            continue;
        }
        if row.brings_officers {
            acts.insert(case.source_receipt_id.unwrap_or(case.source_id));
        }
        cases.push(row);
    }
    EngagementStateSide {
        county,
        period,
        investigators,
        cases,
        outside: engagement_outside_forces(state, forces, period, acts.len()),
        paid_bps,
        patrols_away: cards_away(state, ForceKind::CityPd, period),
        ultra_left: engagement_ultra_left(state, period),
        informants: if informant {
            state
                .engagement
                .as_ref()
                .map(|book| {
                    crate::engagement_household_pools(
                        &book.informants,
                        fight_county,
                        ENGAGEMENT_INFORMANT_CARDS_MAX,
                    )
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        },
        faction: super::faction::faction_side(state, period),
    }
}

/// The other side of the table of `engagement`, where `state` is the State's as the period opens: the county's faction,
/// where the organization goes to it and it does not come by itself (ADR507).
#[must_use]
pub fn engagement_against(
    engagement: &OrganizerEngagement,
    opening: &OrganizerState,
    mut state: EngagementStateSide,
) -> EngagementStateSide {
    if engagement.seeks_faction && state.faction.is_none() {
        state.faction = super::faction::sought_side(opening, state.period);
    }
    state
}

/// Whether the ultra-left check opens the county's Word against the organization in `period`.
#[must_use]
pub fn engagement_ultra_left(state: &OrganizerState, period: u64) -> bool {
    state
        .engagement
        .as_ref()
        .is_some_and(|book| crate::ultra_left(&book.fought, period))
}

/// The duel an engagement sets up: the sealed hand read from the deck, the State's deck and the key.
///
/// # Errors
///
/// [`OrganizerEngagementRefusal::DeckChanged`] when `deck` is not the deck the hand was sealed
/// from, and [`OrganizerEngagementRefusal::HandInvalid`] for a hand position the deck does not hold
/// or one named twice.
pub fn engagement_setup(
    engagement: &OrganizerEngagement,
    deck: &[EngagementCard],
    state: &EngagementStateSide,
    key: [u8; 32],
) -> Result<EngagementSetup, OrganizerEngagementRefusal> {
    if engagement_deck_digest(deck) != engagement.deck {
        return Err(OrganizerEngagementRefusal::DeckChanged);
    }
    let mut seen = BTreeSet::new();
    let mut hand = Vec::with_capacity(ENGAGEMENT_HAND_MAX);
    for position in engagement.hand {
        if position == ENGAGEMENT_UNUSED {
            continue;
        }
        let card = deck
            .get(usize::from(position))
            .ok_or(OrganizerEngagementRefusal::HandInvalid)?;
        if !seen.insert(position) {
            return Err(OrganizerEngagementRefusal::HandInvalid);
        }
        hand.push(*card);
    }
    let cadre = hand
        .iter()
        .filter(|card| card.kind == EngagementCardKind::Cadre)
        .count();
    let cadre = u64::try_from(cadre).unwrap_or(u64::MAX);
    let state = state.answering(key);
    Ok(EngagementSetup {
        movement_hand: hand,
        state_deck: crate::state_deck(&state),
        state_on_top: crate::state_on_top(&state, cadre),
        key,
    })
}

/// The movement's plays an engagement carries, unused slots dropped.
#[must_use]
pub fn engagement_plays(engagement: &OrganizerEngagement) -> Vec<u8> {
    engagement
        .plays
        .iter()
        .copied()
        .filter(|play| *play != ENGAGEMENT_UNUSED)
        .collect()
}

/// Fight the engagement `engagement` committed for `period` against the State side `state`, from the
/// movement's deck `deck` as the period opened.
#[must_use]
pub fn fight_engagement(
    engagement: &OrganizerEngagement,
    deck: &[EngagementCard],
    state: &EngagementStateSide,
    key: [u8; 32],
    period: u64,
) -> OrganizerEngagementRecord {
    let mut record = OrganizerEngagementRecord {
        period,
        site: engagement.site,
        hand: Vec::new(),
        auto: engagement.auto,
        progress: None,
        refusal: None,
        faction: state.faction.as_ref().map(|faction| faction.target),
    };
    let setup = match engagement_setup(engagement, deck, state, key) {
        Ok(setup) => setup,
        Err(refusal) => {
            record.refusal = Some(refusal);
            return record;
        }
    };
    record.hand.clone_from(&setup.movement_hand);
    match crate::replay_engagement(&setup, &engagement_plays(engagement), engagement.auto) {
        Ok(progress) if progress.result().is_some() => record.progress = Some(progress),
        Ok(_) => record.refusal = Some(OrganizerEngagementRefusal::Unfinished),
        Err(error) => record.refusal = Some(OrganizerEngagementRefusal::Duel(error)),
    }
    record
}

impl OrganizationBook {
    /// Take a member killed in an engagement off the roster, with what the fund paid them: the book keeps that for its
    /// members alone, and a period whose book named somebody off the roster would be refused.
    fn lose_member(&mut self, member: OrganizationMemberId) -> Result<(), OrganizerError> {
        self.roster = self
            .roster
            .without_member(member)
            .map_err(|_| OrganizerError::InvalidState)?;
        self.brought.retain(|row| row.member != member);
        Ok(())
    }
}

/// Post a fought engagement into the organization's books, after the period's meeting.
///
/// Members killed leave the roster; members captured stay on it, held by City PD from the period's
/// journal. The fight goes into the year of each member of the hand who is learning (ADR503). Each readiness card played uses [`ENGAGEMENT_READINESS_UNITS`] of the readiness at the
/// site; a Word won raises readiness there as an act of agitation does, and a Word lost spends a
/// card's worth more. Captured materiel joins the deck. Officers the organization beat, City PD's patrols among them,
/// are off the street in the next period; officers who beat it are not (ADR508). The first engagement the organization comes through proves its
/// provision from that period on. An aborted or refused engagement leaves the books as they were.
///
/// # Errors
///
/// [`OrganizerError::InvalidState`] for a roster that refuses a member's removal.
pub fn apply_engagement(
    config: &OrganizerConfig,
    state: &mut OrganizerState,
    record: &OrganizerEngagementRecord,
) -> Result<(), OrganizerError> {
    let Some(result) = record.result() else {
        return Ok(());
    };
    if result.outcome == EngagementOutcome::Aborted {
        return Ok(());
    }
    if let Some(book) = state.organization.as_mut() {
        for member in record.killed_members() {
            if book.roster.member(member).is_some() && book.roster.organizer().id != member {
                book.lose_member(member)?;
            }
        }
        super::cadre::fought(book, record)?;
    }
    if let (Some(target), Some(book), Ok(cell)) = (
        super::agitation::target(config),
        state.agitation.as_mut(),
        H3CellId::try_from(record.site),
    ) {
        let mut spend = result
            .readiness_played
            .saturating_mul(ENGAGEMENT_READINESS_UNITS);
        match result.word {
            EngagementWord::Won => book.agitate(cell, target),
            EngagementWord::Lost => {
                spend = spend.saturating_add(ENGAGEMENT_READINESS_UNITS);
            }
            EngagementWord::Even => {}
        }
        let units = book.units(cell, target).min(spend);
        if !book.spend(cell, target, units) {
            return Err(OrganizerError::InvalidState);
        }
    }
    let engagement = state.engagement.get_or_insert_with(EngagementBook::default);
    // A fight the county's faction brought is no operation of the State's: it proves the movement where the faction came
    // for a program and the program stood, and defending yourself is not an attack of your own (ADR481). Going to it is
    // one, and proves nothing (ADR507).
    let proves = record.faction.is_none_or(super::faction::proves);
    if proves && result.came_through() && engagement.proven.is_none() {
        engagement.proven = Some(record.period);
    }
    let window = u64::try_from(ENGAGEMENT_ULTRA_LEFT_WINDOW).unwrap_or(u64::MAX);
    if matches!(record.faction, None | Some(FactionTarget::Sought)) {
        engagement.fought.push(record.period);
    }
    engagement
        .fought
        .retain(|period| period.saturating_add(window) > record.period);
    engagement.captured.extend(result.captured.iter().copied());
    engagement.captured.sort_by_key(|card| card.id);
    engagement.captured.dedup_by_key(|card| card.id);
    // A captured card played and lost goes back to the State.
    let lost: BTreeSet<[u8; 32]> = result
        .lost
        .iter()
        .filter(|loss| loss.card.kind == EngagementCardKind::Captured)
        .map(|loss| loss.card.id)
        .collect();
    engagement.captured.retain(|card| !lost.contains(&card.id));
    engagement.reserves_spent.retain(|row| {
        record.period
            < row
                .period
                .saturating_add(ENGAGEMENT_RESERVE_RECOVERY_PERIODS)
    });
    let beaten = record
        .progress
        .as_ref()
        .is_some_and(EngagementProgress::beat_the_officers);
    let forces = [
        ForceKind::CityPd,
        ForceKind::StatePolice,
        ForceKind::Federal,
    ];
    for force in forces.into_iter().filter(|_| beaten) {
        let cards = record.officer_cards_played(force);
        if cards > 0 {
            engagement
                .reserves_spent
                .push(super::EngagementReserveSpent {
                    force,
                    period: record.period,
                    cards,
                });
        }
    }
    engagement.reserves_spent.sort();
    Ok(())
}

/// The refusal of an engagement: none for another choice; unavailable where the campaign has no
/// agitation terms or no organization book; and an invalid command for a site agitation cannot
/// reach, an empty or malformed hand, or plays the hand cannot make.
pub(super) fn refusal(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> Option<OrganizerRefusal> {
    let OrganizerChoice::Engage(engagement) = choice else {
        return None;
    };
    let Some(terms) = &config.agitation else {
        return Some(OrganizerRefusal::EngagementUnavailable);
    };
    if state.organization.is_none() {
        return Some(OrganizerRefusal::EngagementUnavailable);
    }
    let hand: Vec<u8> = engagement
        .hand
        .iter()
        .copied()
        .filter(|position| *position != ENGAGEMENT_UNUSED)
        .collect();
    let distinct: BTreeSet<u8> = hand.iter().copied().collect();
    let plays = engagement_plays(&engagement);
    let plays_legal = plays
        .iter()
        .all(|play| *play == ENGAGEMENT_PASS || usize::from(*play) < hand.len());
    if !terms.is_legal_site(engagement.site)
        || hand.is_empty()
        || distinct.len() != hand.len()
        || (engagement.auto && !plays.is_empty())
        || !plays_legal
    {
        return Some(OrganizerRefusal::InvalidCommand);
    }
    let resolves = state.period.saturating_add(1);
    if engagement.seeks_faction
        && super::sought_side(state, resolves).is_none()
        && super::faction_side(state, resolves).is_none()
    {
        return Some(OrganizerRefusal::FactionOffTheStreet);
    }
    None
}

/// Whether a receipt says an engagement was fought for a choice that is not one.
pub(super) fn outcome_without_engagement(receipt: &OrganizerReceipt) -> bool {
    receipt.outcome == OrganizerOutcome::Engaged
        && !matches!(receipt.choice, OrganizerChoice::Engage(_))
}

#[cfg(test)]
mod tests {
    use crate::{
        BenefitKind, MemberRole, MembershipBenefit, OrganizationBook, OrganizationBrought,
        OrganizationMember, OrganizationRoster, SlideRecord,
    };

    #[test]
    fn a_member_killed_after_strike_pay_leaves_nothing_in_the_book() {
        let organizer = OrganizationMember::new(1, [9; 32], 0, MemberRole::Organizer, 4);
        let [lost, kept] =
            [7, 8].map(|home| OrganizationMember::new(1, [home; 32], 1, MemberRole::Supporter, 4));
        let (lost_id, kept_id) = (lost.id, kept.id);
        let members = [organizer, lost, kept].map(|member| (member.id, member));
        let mut brought = [lost_id, kept_id].map(|member| OrganizationBrought {
            member,
            benefit: MembershipBenefit {
                source_receipt: [3; 32],
                period: 5,
                kind: BenefitKind::StrikePay,
                money_micros: 100,
            },
        });
        brought.sort_by_key(|row| row.member);
        let mut book = OrganizationBook {
            roster: OrganizationRoster::new(1, 8, members.into_iter().collect())
                .expect("three members"),
            slide_record: SlideRecord::new(),
            agenda: vec![],
            pending_invitations: vec![],
            detentions: vec![],
            cold: vec![],
            brought: brought.to_vec(),
            contracts: vec![],
            whole_member_workplaces: vec![],
            investigated_workplaces: vec![],
            organizing_demands: vec![],
        };
        super::super::organization::validate_brought(5, &book).expect("the members' strike pay");
        book.lose_member(lost_id).expect("a member of the roster");
        super::super::organization::validate_brought(5, &book)
            .expect("the next period opens on this book");
        assert_eq!(
            book.brought
                .iter()
                .map(|row| row.member)
                .collect::<Vec<_>>(),
            vec![kept_id]
        );
    }
}
