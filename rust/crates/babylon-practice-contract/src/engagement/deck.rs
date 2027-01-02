//! The two decks, drawn from the world as it stands: the movement's from the organizing layer, the
//! State's from its forces and its file. Decks are never bought.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::card::{EngagementCard, EngagementCardKind, EngagementStrength};
use crate::{
    FactionChance, FactionTarget, ForceKind, MemberRole, OrganizationMemberId, OrganizationRoster,
    OrganizerInvestigatedWorkplace, PUBLIC_ACT_MEMORY_PERIODS,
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

/// The most patrols City PD adds for the cadre the movement brings: one for each of the first two (ADR504 R2).
///
/// Set for play, with no source (Amendment AO): one patrol a cadre is a number nobody measured. It facilitates play
/// (two cadre are a real risk and no longer a sure win); it does not detract from realism (a department sends more
/// officers where it meets more of the movement's own); a principled number would need the dispatch records the City PD
/// capture does not hold. It stops at two because a third extra patrol made a third cadre a loss.
pub const ENGAGEMENT_CADRE_PATROLS_MAX: u64 = 2;

/// The most cards of officers from outside the city: one for each act of the movement's the file documents within the
/// year, up to this many (ADR504 R3).
///
/// Designed (Amendment AO): four, the file cards' cap, so the State's side adds no number.
pub const ENGAGEMENT_OUTSIDE_CARDS_MAX: usize = ENGAGEMENT_FILE_CARDS_MAX;

/// The most investigators a fight deals, whatever City PD's visits.
pub const ENGAGEMENT_INVESTIGATORS_MAX: u64 = 2;

/// The whole of a payroll, in basis points.
pub const ENGAGEMENT_PAID_WHOLE_BPS: u16 = 10_000;

/// One case of City PD's file, as the State's side of a fight reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementFileCase {
    pub case_id: [u8; 32],
    /// Whether the case rests on an organizer receipt City PD observed: an act of the movement's (a heavier file).
    pub observed_receipt: bool,
    /// Whether the act the case rests on is one the forces above City PD answer with officers: a street fight or a
    /// called strike (ADR504 R3).
    pub brings_officers: bool,
    /// Whether the case is open (a dossier) or closed (a story the State tells).
    pub open: bool,
    /// The period of the act or notice the case rests on. The case counts through the year that begins with it.
    pub observed_period: u64,
}

impl EngagementFileCase {
    /// The last period the case counts against the movement: the year that begins with its act.
    #[must_use]
    pub const fn last_period(&self) -> u64 {
        self.observed_period
            .saturating_add(PUBLIC_ACT_MEMORY_PERIODS - 1)
    }

    /// Whether the case counts in a fight of `period`.
    #[must_use]
    pub const fn counts_in(&self, period: u64) -> bool {
        period <= self.last_period()
    }
}

/// The officers one force from outside the city can send to a fight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementOutsideForce {
    pub force: ForceKind,
    /// The force's positions, the most officers one card can count.
    pub positions: u64,
    /// The cards the force sends: one for each documented fight or called strike it answers, less those still away from an earlier fight.
    pub cards: u64,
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
    /// What beating it does to it.
    #[serde(default, skip_serializing_if = "FactionChance::stands")]
    pub chance: FactionChance,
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

/// The State's side of a county, as a fight reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementStateSide {
    /// The county's five-digit FIPS code, the source of the patrols' identities.
    pub county: [u8; 5],
    /// The period the engagement is fought in.
    pub period: u64,
    /// City PD's visits a period: one investigator each, at least one.
    pub investigators: u64,
    /// City PD's file, in case order: the cases that count in `period`.
    pub cases: Vec<EngagementFileCase>,
    /// The forces above City PD with officers to send this period, in force order.
    pub outside: Vec<EngagementOutsideForce>,
    /// The share of City PD's payroll the county paid, in basis points: how often its patrols come
    /// ([`Self::answering`]).
    pub paid_bps: u16,
    /// City PD's patrols that the movement beat in the last fight and that are still off the street (ADR508).
    #[serde(default, skip_serializing_if = "none")]
    pub patrols_away: u64,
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

impl EngagementStateSide {
    /// The State's side as it comes to the fight of `key` (ADR504 R2). A county that pays City PD for a part of its
    /// hours has a shift on duty for that part of its fights: the dice say whether this one has it. The shift comes whole
    /// or not at all, so a fight against the police gets easier point by point with what they are not paid, and is a sure
    /// one only against police who are paid nothing.
    #[must_use]
    pub fn answering(&self, key: [u8; 32]) -> Self {
        let mut side = self.clone();
        if (1..ENGAGEMENT_PAID_WHOLE_BPS).contains(&self.paid_bps) {
            let on_duty = super::duel::shift_draw(key, ENGAGEMENT_PAID_WHOLE_BPS) < self.paid_bps;
            side.paid_bps = if on_duty {
                ENGAGEMENT_PAID_WHOLE_BPS
            } else {
                0
            };
        }
        side
    }
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
const fn none(patrols: &u64) -> bool {
    *patrols == 0
}

/// A State card's source: the county, the period and an index.
fn state_source(side: &EngagementStateSide, index: u64) -> Vec<u8> {
    let mut source = Vec::with_capacity(21);
    source.extend_from_slice(&side.county);
    source.extend_from_slice(&side.period.to_be_bytes());
    source.extend_from_slice(&index.to_be_bytes());
    source
}

/// City PD's patrols that come when it means to send `sent`: none where the county pays it nothing, and never those that
/// the movement beat last period (ADR508).
const fn on_the_street(side: &EngagementStateSide, sent: u64) -> u64 {
    if side.paid_bps == 0 {
        0
    } else {
        sent.saturating_sub(side.patrols_away)
    }
}

/// City PD's patrols numbered `numbers`, of [`ENGAGEMENT_PATROL_OFFICERS`] each.
fn patrols(side: &EngagementStateSide, numbers: Range<u64>) -> Vec<EngagementCard> {
    numbers
        .map(|index| {
            let mut card = EngagementCard::derive(
                EngagementCardKind::Patrol,
                &state_source(side, index),
                EngagementStrength::Solid,
                ENGAGEMENT_PATROL_OFFICERS,
            );
            card.force = Some(ForceKind::CityPd);
            card
        })
        .collect()
}

/// The officers the State draws its six cards from, in card-identity order.
///
/// - City PD's own patrols, [`ENGAGEMENT_PATROLS`] of them: Street, solid, [`ENGAGEMENT_PATROL_OFFICERS`] each, none where
///   the county pays City PD nothing. Where it pays a part, [`EngagementStateSide::answering`] says whether they come.
/// - The officers from outside the city: for each card a force sends, Street, heavy, its positions up to
///   [`ENGAGEMENT_RESERVE_PEOPLE_MAX`].
///
/// What the police know lies on top of these ([`state_on_top`]), so knowing more never costs them an officer.
///
/// Where the county's faction comes, the deck is that faction's alone.
#[must_use]
pub fn state_deck(side: &EngagementStateSide) -> Vec<EngagementCard> {
    if let Some(faction) = &side.faction {
        return faction_deck(faction);
    }
    let mut deck = patrols(side, 0..on_the_street(side, ENGAGEMENT_PATROLS));
    for sent in &side.outside {
        if sent.force == ForceKind::CityPd || sent.positions == 0 {
            continue;
        }
        for index in 0..sent.cards {
            let mut source = state_source(side, index);
            source.push(match sent.force {
                ForceKind::CityPd => 0,
                ForceKind::StatePolice => 1,
                ForceKind::Federal => 2,
            });
            let mut card = EngagementCard::derive(
                EngagementCardKind::Qrf,
                &source,
                EngagementStrength::Heavy,
                sent.positions.min(ENGAGEMENT_RESERVE_PEOPLE_MAX),
            );
            card.force = Some(sent.force);
            deck.push(card);
        }
    }
    deck.sort_by_key(|card| card.id);
    deck
}

/// The cards the State holds on top of the six it draws, in card-identity order, against a hand with `cadre` cadre.
///
/// - One more patrol for each of the first [`ENGAGEMENT_CADRE_PATROLS_MAX`] cadre the movement brings.
/// - One investigator a visit City PD may make, at least one and at most [`ENGAGEMENT_INVESTIGATORS_MAX`]: Eyes, solid.
/// - One dossier an open case that counts, at most [`ENGAGEMENT_FILE_CARDS_MAX`], those that document an act first and
///   the latest first: Eyes, heavy where the case documents an act, else solid.
/// - One narrative for the closed cases that count, however many they are: Word, solid.
/// - One heavy narrative when the ultra-left check opens the Word against the movement.
/// - One informant card for each pool City PD runs informants from, at most
///   [`ENGAGEMENT_INFORMANT_CARDS_MAX`]: Eyes, strength by the share who would inform
///   ([`informant_strength`]), its persons who would.
///
/// Where the county's faction comes, the State isn't there and nothing lies on top. Where the organization went to it
/// (ADR507), the story that the movement picked the fight does: Word, solid, and heavy for an organization that keeps
/// picking them.
#[must_use]
pub fn state_on_top(side: &EngagementStateSide, cadre: u64) -> Vec<EngagementCard> {
    if let Some(faction) = &side.faction {
        return if faction.target == FactionTarget::Sought {
            vec![EngagementCard::derive(
                EngagementCardKind::Narrative,
                b"they came to us",
                if side.ultra_left {
                    EngagementStrength::Heavy
                } else {
                    EngagementStrength::Solid
                },
                0,
            )]
        } else {
            Vec::new()
        };
    }
    let answering = ENGAGEMENT_PATROLS + cadre.min(ENGAGEMENT_CADRE_PATROLS_MAX);
    let extra = on_the_street(side, answering) - on_the_street(side, ENGAGEMENT_PATROLS);
    let mut cards = patrols(side, ENGAGEMENT_PATROLS..ENGAGEMENT_PATROLS + extra);
    for index in 0..side.investigators.clamp(1, ENGAGEMENT_INVESTIGATORS_MAX) {
        let mut card = EngagementCard::derive(
            EngagementCardKind::Investigator,
            &state_source(side, index),
            EngagementStrength::Solid,
            1,
        );
        card.force = Some(ForceKind::CityPd);
        cards.push(card);
    }
    let mut counting: Vec<EngagementFileCase> = side
        .cases
        .iter()
        .copied()
        .filter(|case| case.counts_in(side.period))
        .collect();
    counting.sort_by_key(|case| {
        (
            Reverse(case.observed_receipt),
            Reverse(case.observed_period),
            case.case_id,
        )
    });
    for case in counting
        .iter()
        .filter(|case| case.open)
        .take(ENGAGEMENT_FILE_CARDS_MAX)
    {
        let strength = if case.observed_receipt {
            EngagementStrength::Heavy
        } else {
            EngagementStrength::Solid
        };
        cards.push(EngagementCard::derive(
            EngagementCardKind::Dossier,
            &case.case_id,
            strength,
            0,
        ));
    }
    if let Some(story) = counting.iter().find(|case| !case.open) {
        cards.push(EngagementCard::derive(
            EngagementCardKind::Narrative,
            &story.case_id,
            EngagementStrength::Solid,
            0,
        ));
    }
    if side.ultra_left {
        let mut source = Vec::with_capacity(13);
        source.extend_from_slice(&side.county);
        source.extend_from_slice(&side.period.to_be_bytes());
        cards.push(EngagementCard::derive(
            EngagementCardKind::Narrative,
            &source,
            EngagementStrength::Heavy,
            0,
        ));
    }
    cards.extend(informant_cards(&side.informants));
    cards.sort_by_key(|card| card.id);
    cards
}

/// The cards each of `forces` sends for `acts` documented acts, at most [`ENGAGEMENT_OUTSIDE_CARDS_MAX`] in all: the
/// first act brings the first force, the second the second, and so on in turn (ADR504 R3). `away` is what each force has
/// out from an earlier fight, which it cannot send again yet.
#[must_use]
pub fn outside_forces(
    forces: &[(ForceKind, u64)],
    acts: usize,
    away: impl Fn(ForceKind) -> u64,
) -> Vec<EngagementOutsideForce> {
    let acts = acts.min(ENGAGEMENT_OUTSIDE_CARDS_MAX);
    forces
        .iter()
        .enumerate()
        .map(|(turn, (force, positions))| {
            let answered = (0..acts).filter(|act| act % forces.len() == turn).count();
            EngagementOutsideForce {
                force: *force,
                positions: *positions,
                cards: u64::try_from(answered)
                    .unwrap_or(0)
                    .saturating_sub(away(*force)),
            }
        })
        .filter(|sent| sent.cards > 0 && sent.positions > 0)
        .collect()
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
