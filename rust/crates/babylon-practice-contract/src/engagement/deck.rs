//! The two decks, drawn from the world as it stands: the movement's from the organizing layer, the
//! State's from its forces and its file. Decks are never bought.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::card::{EngagementCard, EngagementCardKind, EngagementStrength};
use crate::{
    ForceKind, MemberRole, OrganizationMemberId, OrganizationRoster, OrganizerInvestigatedWorkplace,
};

/// The units of agitation readiness one readiness card stands for.
///
/// Designed (Amendment AO): one card for each act of agitation's raise at its own hex
/// ([`crate::AGITATION_SITE_UNITS`]). It facilitates play (an act of agitation reads as one card on
/// the table); it does not detract from realism (readiness is the prepared crowd that tells the
/// county the movement's story); a principled conversion would need the legitimacy track, which is
/// not built.
pub const ENGAGEMENT_READINESS_UNITS: u32 = crate::AGITATION_SITE_UNITS;

/// The most readiness cards one deck holds.
pub const ENGAGEMENT_READINESS_CARDS_MAX: u32 = 4;

/// The patrols City PD fields at any engagement in its county.
///
/// Designed (Amendment AO): three patrols of two officers. They facilitate play (a State side with
/// a body at every table, whatever its file holds); they do not detract from realism (a city
/// department answers any incident with its patrol shift first); a principled count would need the
/// shift roster the City PD capture does not hold.
pub const ENGAGEMENT_PATROLS: u64 = 3;

/// The officers on one patrol card.
pub const ENGAGEMENT_PATROL_OFFICERS: u64 = 2;

/// The most dossier and narrative cards the State's file gives a deck, each.
pub const ENGAGEMENT_FILE_CARDS_MAX: usize = 4;

/// The most people one reserve card counts.
pub const ENGAGEMENT_RESERVE_PEOPLE_MAX: u64 = 12;

/// The recent engagements that make the ultra-left check, and how many of them must have been
/// attacks before the county's Word opens against the movement.
///
/// Designed (Amendment AO, from the Contact design): more than four in ten. It facilitates play (a
/// line that only fights pays for it in the county's story); it does not detract from realism (the
/// mass line's warning against putschism); the legitimacy model that would derive it is not built.
pub const ENGAGEMENT_ULTRA_LEFT_WINDOW: usize = 10;
pub const ENGAGEMENT_ULTRA_LEFT_ATTACKS: usize = 5;

/// The strength a slice card gets from its households.
///
/// Designed (Amendment AO): thin below three households, solid below ten, heavy from ten. The
/// bands facilitate play (a slice's weight reads as one word); they do not detract from realism (a
/// shop floor of ten organized workers is a different force from two); the principled number would
/// need the workplace's own headcount, which the slice does not carry.
#[must_use]
pub const fn slice_strength(households: u64) -> EngagementStrength {
    if households < 3 {
        EngagementStrength::Thin
    } else if households < 10 {
        EngagementStrength::Solid
    } else {
        EngagementStrength::Heavy
    }
}

/// A household pool whose people stand with the movement this period: its revolutionary persons
/// (ADR366), read at the period's close and dealt as a sanctuary card in the next period's fights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementSanctuary {
    /// The household pool's principal identity.
    pub household: [u8; 32],
    /// The pool's persons whose corner is revolutionary.
    pub persons: u64,
    /// All the pool's persons.
    pub of: u64,
}

/// The strength a sanctuary card gets from the share of its pool that stands with the movement.
///
/// Designed (Amendment AO): thin below a third of the pool, solid below two thirds, heavy from two
/// thirds. The bands facilitate play (how much of a household opens its doors reads as one word);
/// they do not detract from realism (a pool where most stand with the movement hides it better
/// than one where a few do, and a pool is tens of thousands of persons, so a headcount band would
/// read every pool heavy); the principled number would need where in the county the pool's persons
/// live against the fight's hex, which the national pools do not carry.
#[must_use]
pub fn sanctuary_strength(persons: u64, of: u64) -> EngagementStrength {
    let persons = u128::from(persons) * 3;
    let of = u128::from(of);
    if persons < of {
        EngagementStrength::Thin
    } else if persons < of * 2 {
        EngagementStrength::Solid
    } else {
        EngagementStrength::Heavy
    }
}

/// The movement's deck, in card-identity order.
///
/// - The organizer: Street, solid, one person.
/// - Each cadre member not held or quiet: Street, heavy, one person.
/// - Each supporter that is a whole household group: Word, solid, one household.
/// - Each supporter that is a slice: Eyes (workers inside the workplace see), strength by its
///   households.
/// - Each workplace the organization has investigated: Eyes, solid, no one.
/// - Readiness at the engagement's hex: Word, solid, one card per
///   [`ENGAGEMENT_READINESS_UNITS`] units, at most [`ENGAGEMENT_READINESS_CARDS_MAX`].
/// - Each captured card the movement holds from an earlier fight.
/// - Each household pool with people standing with the movement: Eyes (its doors hide the
///   movement), strength by [`sanctuary_strength`], its revolutionary persons. A pool with none is
///   no card.
#[must_use]
pub fn movement_deck(
    roster: &OrganizationRoster,
    unavailable: &BTreeSet<OrganizationMemberId>,
    investigated: &[OrganizerInvestigatedWorkplace],
    readiness_units: u32,
    site: u64,
    captured: &[EngagementCard],
    sanctuary: &[EngagementSanctuary],
) -> Vec<EngagementCard> {
    let mut deck = Vec::new();
    for member in roster.members() {
        if unavailable.contains(&member.id) {
            continue;
        }
        let (kind, strength, people) = match (member.role, member.slice) {
            (MemberRole::Organizer, _) => {
                (EngagementCardKind::Organizer, EngagementStrength::Solid, 1)
            }
            (MemberRole::Cadre, _) => (EngagementCardKind::Cadre, EngagementStrength::Heavy, 1),
            (MemberRole::Supporter, None) => {
                (EngagementCardKind::Supporter, EngagementStrength::Solid, 1)
            }
            (MemberRole::Supporter, Some(slice)) => (
                EngagementCardKind::Workplace,
                slice_strength(slice.households),
                slice.households,
            ),
        };
        let mut card = EngagementCard::derive(kind, &member.id.to_bytes(), strength, people);
        card.member = Some(member.id);
        deck.push(card);
    }
    for workplace in investigated {
        let mut source = Vec::with_capacity(64);
        source.extend_from_slice(&workplace.workplace.site_id);
        source.extend_from_slice(&workplace.workplace.unit_id);
        deck.push(EngagementCard::derive(
            EngagementCardKind::Investigation,
            &source,
            EngagementStrength::Solid,
            0,
        ));
    }
    let readiness_cards =
        (readiness_units / ENGAGEMENT_READINESS_UNITS).min(ENGAGEMENT_READINESS_CARDS_MAX);
    for index in 0..readiness_cards {
        let mut source = Vec::with_capacity(12);
        source.extend_from_slice(&site.to_be_bytes());
        source.extend_from_slice(&index.to_be_bytes());
        deck.push(EngagementCard::derive(
            EngagementCardKind::Readiness,
            &source,
            EngagementStrength::Solid,
            0,
        ));
    }
    deck.extend(captured.iter().copied());
    for household in sanctuary.iter().filter(|household| household.persons > 0) {
        deck.push(EngagementCard::derive(
            EngagementCardKind::Sanctuary,
            &household.household,
            sanctuary_strength(household.persons, household.of),
            household.persons,
        ));
    }
    deck.sort_by_key(|card| card.id);
    deck.dedup_by_key(|card| card.id);
    deck
}

/// One case of City PD's file, as the State's deck reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementFileCase {
    pub case_id: [u8; 32],
    /// Whether the case rests on an organizer receipt City PD observed (a heavier file).
    pub observed_receipt: bool,
    /// Whether the case is open (a dossier) or closed (a story the State tells).
    pub open: bool,
}

/// The State's side of a county, as the deck reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementStateSide {
    /// The county's five-digit FIPS code, the source of the patrols' identities.
    pub county: [u8; 5],
    /// The period the engagement is fought in.
    pub period: u64,
    /// City PD's visits a period: one investigator each, at least one.
    pub investigators: u64,
    /// City PD's file, in case order.
    pub cases: Vec<EngagementFileCase>,
    /// The forces above City PD with reserve left this period, and their positions.
    pub reserves: Vec<(ForceKind, u64)>,
    /// Whether the ultra-left check opens the county's Word against the movement.
    pub ultra_left: bool,
}

/// The State's deck, in card-identity order.
///
/// - [`ENGAGEMENT_PATROLS`] City PD patrols: Street, solid, [`ENGAGEMENT_PATROL_OFFICERS`] each.
/// - One investigator a visit City PD may make: Eyes, solid, one person.
/// - One dossier an open case, at most [`ENGAGEMENT_FILE_CARDS_MAX`]: Eyes, heavy where the case
///   rests on an observed organizer receipt, else solid.
/// - One narrative a closed case, at most [`ENGAGEMENT_FILE_CARDS_MAX`]: Word, solid.
/// - One heavy narrative when the ultra-left check opens the Word against the movement.
/// - One reserve card for each force above City PD with reserve left: Street, heavy, its positions
///   up to [`ENGAGEMENT_RESERVE_PEOPLE_MAX`].
#[must_use]
pub fn state_deck(side: &EngagementStateSide) -> Vec<EngagementCard> {
    let mut deck = Vec::new();
    for index in 0..ENGAGEMENT_PATROLS {
        let mut source = Vec::with_capacity(21);
        source.extend_from_slice(&side.county);
        source.extend_from_slice(&side.period.to_be_bytes());
        source.extend_from_slice(&index.to_be_bytes());
        let mut card = EngagementCard::derive(
            EngagementCardKind::Patrol,
            &source,
            EngagementStrength::Solid,
            ENGAGEMENT_PATROL_OFFICERS,
        );
        card.force = Some(ForceKind::CityPd);
        deck.push(card);
    }
    for index in 0..side.investigators.max(1) {
        let mut source = Vec::with_capacity(21);
        source.extend_from_slice(&side.county);
        source.extend_from_slice(&side.period.to_be_bytes());
        source.extend_from_slice(&index.to_be_bytes());
        let mut card = EngagementCard::derive(
            EngagementCardKind::Investigator,
            &source,
            EngagementStrength::Solid,
            1,
        );
        card.force = Some(ForceKind::CityPd);
        deck.push(card);
    }
    for case in side
        .cases
        .iter()
        .filter(|case| case.open)
        .take(ENGAGEMENT_FILE_CARDS_MAX)
    {
        let strength = if case.observed_receipt {
            EngagementStrength::Heavy
        } else {
            EngagementStrength::Solid
        };
        deck.push(EngagementCard::derive(
            EngagementCardKind::Dossier,
            &case.case_id,
            strength,
            0,
        ));
    }
    for case in side
        .cases
        .iter()
        .filter(|case| !case.open)
        .take(ENGAGEMENT_FILE_CARDS_MAX)
    {
        deck.push(EngagementCard::derive(
            EngagementCardKind::Narrative,
            &case.case_id,
            EngagementStrength::Solid,
            0,
        ));
    }
    if side.ultra_left {
        let mut source = Vec::with_capacity(13);
        source.extend_from_slice(&side.county);
        source.extend_from_slice(&side.period.to_be_bytes());
        deck.push(EngagementCard::derive(
            EngagementCardKind::Narrative,
            &source,
            EngagementStrength::Heavy,
            0,
        ));
    }
    for (force, positions) in &side.reserves {
        if *force == ForceKind::CityPd || *positions == 0 {
            continue;
        }
        let mut source = Vec::with_capacity(13);
        source.extend_from_slice(&side.county);
        source.extend_from_slice(&side.period.to_be_bytes());
        source.push(match force {
            ForceKind::CityPd => 0,
            ForceKind::StatePolice => 1,
            ForceKind::Federal => 2,
        });
        let mut card = EngagementCard::derive(
            EngagementCardKind::Qrf,
            &source,
            EngagementStrength::Heavy,
            (*positions).min(ENGAGEMENT_RESERVE_PEOPLE_MAX),
        );
        card.force = Some(*force);
        deck.push(card);
    }
    deck.sort_by_key(|card| card.id);
    deck
}

/// Whether the ultra-left check opens the county's Word against the movement: of the last
/// [`ENGAGEMENT_ULTRA_LEFT_WINDOW`] periods, at least [`ENGAGEMENT_ULTRA_LEFT_ATTACKS`] were
/// engagements the movement fought (an aborted one is not an attack).
#[must_use]
pub fn ultra_left(fought_periods: &[u64], period: u64) -> bool {
    let window = u64::try_from(ENGAGEMENT_ULTRA_LEFT_WINDOW).unwrap_or(u64::MAX);
    let from = period.saturating_sub(window);
    fought_periods
        .iter()
        .filter(|fought| **fought >= from && **fought < period)
        .count()
        >= ENGAGEMENT_ULTRA_LEFT_ATTACKS
}
