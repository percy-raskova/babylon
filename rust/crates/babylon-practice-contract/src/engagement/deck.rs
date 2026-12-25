//! The two decks, drawn from the world as it stands: the movement's from the organizing layer, the
//! State's from its forces and its file. Decks are never bought.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::card::{EngagementCard, EngagementCardKind, EngagementStrength};
use crate::{
    FactionTarget, ForceKind, MemberRole, OrganizationMemberId, OrganizationRoster,
    OrganizerInvestigatedWorkplace,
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
    /// The five-digit FIPS code of the county the pool lives in: a fight is dealt only the pools
    /// of its own county (ADR368 as amended 2026-12-18).
    pub county: [u8; 5],
}

/// A household pool City PD runs informants from, as the State's deck reads it (ADR369).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementInformant {
    /// The household pool's principal identity.
    pub household: [u8; 32],
    /// The pool's persons who would inform: every person at the fascist corner and half of those
    /// at the liberal corner ([`ENGAGEMENT_LIBERAL_INFORMANT_SHARE`]).
    pub persons: u64,
    /// All the pool's persons.
    pub of: u64,
    /// The five-digit FIPS code of the county the pool lives in: a fight is dealt only the pools
    /// of its own county (ADR369 as amended 2026-12-18).
    pub county: [u8; 5],
}

/// A household pool a Contact deck deals from: sanctuary for the movement (ADR368), informants
/// for City PD (ADR369).
pub trait EngagementHouseholdPool: Copy + Ord {
    /// The household pool's principal identity.
    fn household(&self) -> [u8; 32];
    /// The pool's persons the card counts.
    fn persons(&self) -> u64;
    /// The five-digit FIPS code of the county the pool lives in.
    fn county(&self) -> [u8; 5];
}

impl EngagementHouseholdPool for EngagementSanctuary {
    fn household(&self) -> [u8; 32] {
        self.household
    }
    fn persons(&self) -> u64 {
        self.persons
    }
    fn county(&self) -> [u8; 5] {
        self.county
    }
}

impl EngagementHouseholdPool for EngagementInformant {
    fn household(&self) -> [u8; 32] {
        self.household
    }
    fn persons(&self) -> u64 {
        self.persons
    }
    fn county(&self) -> [u8; 5] {
        self.county
    }
}

/// The pools of `pools` a deck deals: those with anyone counted, one row a household, the `max`
/// with the most persons (ties by household), in household order.
fn largest_pools<P: EngagementHouseholdPool>(
    pools: impl IntoIterator<Item = P>,
    max: usize,
) -> Vec<P> {
    let mut kept: Vec<P> = pools
        .into_iter()
        .filter(|pool| pool.persons() > 0)
        .collect();
    kept.sort_unstable();
    kept.dedup_by_key(|pool| pool.household());
    kept.sort_unstable_by(|left, right| {
        right
            .persons()
            .cmp(&left.persons())
            .then(left.household().cmp(&right.household()))
    });
    kept.truncate(max);
    kept.sort_unstable();
    kept
}

/// The household pools a fight in `county` is dealt (ADR368 and ADR369 as amended 2026-12-18):
/// those of `pools` living in `county` with anyone counted, one row a household, the `max` with
/// the most persons (ties by household), in household order. A fight in no known county is dealt
/// no household card.
#[must_use]
pub fn engagement_household_pools<P: EngagementHouseholdPool>(
    pools: &[P],
    county: Option<[u8; 5]>,
    max: usize,
) -> Vec<P> {
    let Some(county) = county else {
        return Vec::new();
    };
    largest_pools(
        pools.iter().copied().filter(|pool| pool.county() == county),
        max,
    )
}

/// The most sanctuary cards the movement's deck holds: the pools of the fight's county with the
/// most persons standing with the movement.
///
/// Designed (Amendment AO), on the Director's ruling of 2026-12-18 to cap Sanctuary like the
/// State's informants: the file cards' cap, so the movement's household card adds no number. It
/// facilitates play (a large movement standing in hundreds of pools would otherwise bury the
/// roster's cards under Sanctuary); it does not detract from realism (a fight is hidden by the few
/// households nearest it that open their doors, not by every household that stands with the
/// movement); a principled number would need where in the county each pool's persons live
/// against the fight's hex, which the pools do not carry.
pub const ENGAGEMENT_SANCTUARY_CARDS_MAX: usize = ENGAGEMENT_FILE_CARDS_MAX;

/// The most informant cards the State's deck holds: the pools with the most persons who would
/// inform.
///
/// Designed (Amendment AO): the file cards' cap, so the State's deck adds no number. It
/// facilitates play (the State draws its hand at random from its deck, and a card a pool would
/// crowd the patrols and the file out of the hand); it does not detract from realism (a city
/// detective unit handles a few informants at a time, not one in every pool); a principled number
/// would need City PD's informant caseload, which no source this game holds supplies.
pub const ENGAGEMENT_INFORMANT_CARDS_MAX: usize = ENGAGEMENT_FILE_CARDS_MAX;

/// The share of a pool's persons at the liberal corner who would inform, as a numerator over a
/// denominator: half.
///
/// Designed (Amendment AO), on the Director's ruling of 2026-12-18 that liberals inform but "some
/// won't" (ADR369 R3): every person at the fascist corner counts and half of those at the liberal
/// corner. Half facilitates play (a liberal pool gives the State fewer eyes than a fascist one of
/// its size, and the player can read why); it does not detract from realism (liberals cooperate
/// with the police, and not all of them); a principled share would need observed rates at which
/// people of each political orientation inform on organizers, which no source this game holds
/// supplies.
pub const ENGAGEMENT_LIBERAL_INFORMANT_SHARE: (u64, u64) = (1, 2);

/// The strength a household card gets from the share of its pool it counts.
///
/// Designed (Amendment AO): thin below a third of the pool, solid below two thirds, heavy from two
/// thirds. The bands facilitate play (how much of a household acts reads as one word); they do not
/// detract from realism (a pool where most act weighs more than one where a few do, and a pool is
/// tens of thousands of persons, so a headcount band would read every pool heavy); the principled
/// number would need where in the county the pool's persons live against the fight's hex, which the
/// national pools do not carry.
fn share_strength(persons: u64, of: u64) -> EngagementStrength {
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

/// The strength an informant card gets from the share of its pool who would inform: the
/// sanctuary's bands ([`sanctuary_strength`]), so the State's household card adds no number.
#[must_use]
pub fn informant_strength(persons: u64, of: u64) -> EngagementStrength {
    share_strength(persons, of)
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
    share_strength(persons, of)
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
/// - Each household pool with people standing with the movement, at most
///   [`ENGAGEMENT_SANCTUARY_CARDS_MAX`], those with the most: Eyes (its doors hide the movement),
///   strength by [`sanctuary_strength`], its revolutionary persons. A pool with none is no card.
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
    for household in largest_pools(sanctuary.iter().copied(), ENGAGEMENT_SANCTUARY_CARDS_MAX) {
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

/// One crew of the county's faction, as the deck reads it (ADR481).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementFactionCrew {
    /// The workplace its people come from (`SiteId` bytes).
    pub site: [u8; 32],
    pub people: u64,
    /// Whether the movement has members at the same workplace, whom this crew knows by sight.
    pub beside_ours: bool,
}

/// The county's faction on the other side of the table, where it comes for the movement (ADR481). The police do not
/// come then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementFaction {
    pub target: FactionTarget,
    /// Whether the program it acts for is law and pays.
    pub program_pays: bool,
    /// Its crews, in workplace order.
    pub crews: Vec<EngagementFactionCrew>,
}

/// How many of a faction's people one card stands for.
///
/// Designed (Amendment AO): twelve, on the page of 25 December 2026 that the Director approved ("Build it that way").
/// (1) Gameplay: size shows as cards, so a militia left alone outgrows a table a few cadre can hold. (2) Realism: such a
/// group comes in carloads. (3) Effort to principle: it needs a record of how many come to such attacks, which no source
/// at hand holds.
pub const ENGAGEMENT_FACTION_CARD_PEOPLE: u64 = 12;

/// The most cards of its people a faction's deck holds.
///
/// Designed (Amendment AO): twelve, the bound that page's odds were played with. (1) Gameplay: its hand holds six, so
/// twelve of them already fill it. (2) Realism: not all of a large group comes. (3) Effort to principle: as above.
pub const ENGAGEMENT_FACTION_CARDS_MAX: usize = 12;

/// People of a faction who work at one workplace: the workplace (`SiteId` bytes) and how many.
pub type FactionPeople = ([u8; 32], u64);

/// The people a faction brings, a carload at a time: each load's card and whom it stands for, by workplace. Its largest
/// crews fill the loads first.
#[must_use]
pub fn faction_loads(crews: &[FactionPeople]) -> Vec<(EngagementCard, Vec<FactionPeople>)> {
    let mut crews = crews.to_vec();
    crews.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
    let mut loads: Vec<Vec<FactionPeople>> = Vec::new();
    let mut room = 0;
    for (site, mut people) in crews {
        while people > 0 {
            if room == 0 {
                if loads.len() == ENGAGEMENT_FACTION_CARDS_MAX {
                    break;
                }
                loads.push(Vec::new());
                room = ENGAGEMENT_FACTION_CARD_PEOPLE;
            }
            let aboard = people.min(room);
            if let Some(load) = loads.last_mut() {
                load.push((site, aboard));
            }
            people -= aboard;
            room -= aboard;
        }
    }
    (0_u64..)
        .zip(loads)
        .map(|(index, load)| {
            let people = load.iter().map(|(_, people)| people).sum();
            let card = EngagementCard::derive(
                EngagementCardKind::Militia,
                &index.to_be_bytes(),
                slice_strength(people),
                people,
            );
            (card, load)
        })
        .collect()
}

/// A faction's deck, in card-identity order.
///
/// - One card for every [`ENGAGEMENT_FACTION_CARD_PEOPLE`] of its people, and one for the rest: Street, strength by its
///   people as a slice's is by its households ([`slice_strength`]).
/// - Its offer: Word, solid once the program is law and pays, thin while it is a promise.
/// - One lookout for each crew from a workplace where the movement has members, at most
///   [`ENGAGEMENT_FILE_CARDS_MAX`], the largest first: Eyes, solid.
fn faction_deck(side: &EngagementFaction) -> Vec<EngagementCard> {
    let crews: Vec<FactionPeople> = side
        .crews
        .iter()
        .map(|crew| (crew.site, crew.people))
        .collect();
    let mut deck: Vec<EngagementCard> = faction_loads(&crews)
        .into_iter()
        .map(|(card, _)| card)
        .collect();
    deck.push(EngagementCard::derive(
        EngagementCardKind::MilitiaOffer,
        b"the program",
        if side.program_pays {
            EngagementStrength::Solid
        } else {
            EngagementStrength::Thin
        },
        0,
    ));
    let mut beside: Vec<&EngagementFactionCrew> =
        side.crews.iter().filter(|crew| crew.beside_ours).collect();
    beside.sort_by(|left, right| {
        right
            .people
            .cmp(&left.people)
            .then(left.site.cmp(&right.site))
    });
    deck.extend(
        beside
            .into_iter()
            .take(ENGAGEMENT_FILE_CARDS_MAX)
            .map(|crew| {
                EngagementCard::derive(
                    EngagementCardKind::MilitiaLookout,
                    &crew.site,
                    EngagementStrength::Solid,
                    0,
                )
            }),
    );
    deck.sort_by_key(|card| card.id);
    deck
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
    /// The pools City PD runs informants from, when the State holds the informant (ADR369): at
    /// most [`ENGAGEMENT_INFORMANT_CARDS_MAX`], in household order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub informants: Vec<EngagementInformant>,
    /// The county's faction, where it comes for the movement this period: then the table is its own, and nobody of
    /// the State's sits at it (ADR481).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction: Option<EngagementFaction>,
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
/// - One informant card for each pool City PD runs informants from, at most
///   [`ENGAGEMENT_INFORMANT_CARDS_MAX`]: Eyes, strength by the share who would inform
///   ([`informant_strength`]), its persons who would.
///
/// Where the county's faction comes, the deck is that faction's alone.
#[must_use]
pub fn state_deck(side: &EngagementStateSide) -> Vec<EngagementCard> {
    if let Some(faction) = &side.faction {
        return faction_deck(faction);
    }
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
    deck.extend(informant_cards(&side.informants));
    deck.sort_by_key(|card| card.id);
    deck
}

/// City PD's informant cards: one for each pool with persons who would inform, at most
/// [`ENGAGEMENT_INFORMANT_CARDS_MAX`], those with the most.
fn informant_cards(informants: &[EngagementInformant]) -> impl Iterator<Item = EngagementCard> {
    largest_pools(informants.iter().copied(), ENGAGEMENT_INFORMANT_CARDS_MAX)
        .into_iter()
        .map(|household| {
            let mut card = EngagementCard::derive(
                EngagementCardKind::Informant,
                &household.household,
                informant_strength(household.persons, household.of),
                household.persons,
            );
            card.force = Some(ForceKind::CityPd);
            card
        })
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
