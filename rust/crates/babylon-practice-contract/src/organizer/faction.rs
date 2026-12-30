//! An organization that is not the player's and acts on the county's people for a program of its own (ADR481).
//!
//! Every such organization is one kind of thing with a setting on it (R1 of ADR208: "fascism is parameter values on
//! shared faction machinery"). The one setting built so far is the settler militia. A faction has only its members'
//! hours. Each period it does one act, and it picks that act as the period before closes, so whatever it does has
//! stood on the player's screen for a whole period first.
//!
//! - It recruits those who already took the offer it stands for. Nobody is made to lean by it.
//! - It sets people at a workplace against the movement: those the movement met there and it reaches count as met no
//!   longer.
//! - It attacks: it comes for the organization's aid, or for the organizer. That is a Contact fight with the
//!   faction's own deck on the other side. The police have it on file and do not come (the Director, 25 December
//!   2026: "Take all three").

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use super::{
    OrganizerAidKind, OrganizerChoice, OrganizerConfig, OrganizerEngagement,
    OrganizerEngagementRecord, OrganizerOutcome, OrganizerPeriodJournal,
    OrganizerPeriodJournalEntries, OrganizerRefusal, OrganizerState,
};
use crate::{
    engagement, EngagementBook, EngagementCard, EngagementCardKind, EngagementFaction,
    EngagementFactionCrew, EngagementOutcome, EngagementProgress, EngagementResult,
    EngagementRound, EngagementSide, FactionPeople, MemberRole, OrganizationMemberId,
    COLD_CONTACT_PERIODS, ENGAGEMENT_HAND_MAX, ENGAGEMENT_PLAY_MAX, ENGAGEMENT_UNUSED,
};

/// Whose program a faction acts for (R1 of ADR208).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactionKind {
    /// The settler militia: it acts for the settler program and recruits the people that program is made to.
    FascistVehicle,
}

/// The faction a campaign's county holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerFactionTerms {
    pub kind: FactionKind,
    /// Of its people beaten in a fight, one in this many leaves for good.
    pub beaten_leave_one_in: u64,
    /// The periods the rest of them sit out after that fight.
    pub beaten_out_periods: u64,
    /// It comes for nobody with fewer than this many of its people on the street (the Director's pick: "Wait until it
    /// has 12").
    pub comes_from_people: u64,
    pub break_up: FactionBreakUp,
}

/// What breaks a faction up (ADR507 R7, the Director's pick: "Let it break up").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionBreakUp {
    /// The lost fights that break it up; with none, no loss ever does.
    pub losses: u64,
    /// How many periods the last of them may come after the first.
    pub within_periods: u64,
    /// It breaks up only where fewer than this many of its people are left.
    pub under_people: u64,
    /// The periods after it in which no other forms.
    pub gone_periods: u64,
}

impl FactionBreakUp {
    /// The last period in which one more loss breaks it up, after those of `lost`; none where one more is not enough.
    fn one_more_by(&self, lost: &[u64]) -> Option<u64> {
        let before = usize::try_from(self.losses.checked_sub(1)?).ok()?;
        if before == 0 {
            return Some(u64::MAX);
        }
        let first = lost.len().checked_sub(before)?;
        Some(lost[first].saturating_add(self.within_periods))
    }
}

impl OrganizerFactionTerms {
    /// Whether a beaten faction can lose, rest and break up by these numbers: somebody may leave, nobody rests longer
    /// than a year, its losses fall within one, and another may form within four.
    #[must_use]
    pub const fn sound(&self) -> bool {
        self.beaten_leave_one_in > 0
            && self.beaten_out_periods <= PUBLIC_YEAR
            && self.break_up.losses <= PUBLIC_YEAR
            && self.break_up.within_periods <= PUBLIC_YEAR
            && self.break_up.gone_periods <= 4 * PUBLIC_YEAR
    }
}

/// The periods of a year.
const PUBLIC_YEAR: u64 = 13;

/// A faction's members who work at one workplace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionCrew {
    /// The workplace (`SiteId` bytes).
    pub site: [u8; 32],
    pub people: u64,
}

/// What a win does to the faction it is won against, beyond those who leave it (ADR507).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactionChance {
    /// It has fewer people and stands.
    #[default]
    Thins,
    /// It breaks up if fewer than `under` of its people are left.
    MayBreakUp { under: u64 },
    /// It breaks up.
    BreaksUp,
}

impl FactionChance {
    /// Whether a win leaves the faction standing for certain.
    #[must_use]
    pub const fn stands(&self) -> bool {
        matches!(self, Self::Thins)
    }
}

/// Those of a crew who sit out after a fight they lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionBeaten {
    /// The workplace (`SiteId` bytes).
    pub site: [u8; 32],
    pub people: u64,
    /// The first period they are back on the street in.
    pub back: u64,
}

/// What a faction comes for, or that the organization went to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactionTarget {
    /// The aid the organization gives.
    Program(OrganizerAidKind),
    /// The organizer, wherever they work that period.
    Organizer,
    /// Nothing: the organization went to find it (ADR507).
    Sought,
}

/// One period's act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactionAct {
    /// It does nothing: nobody is open to it, or its people are sitting out a fight they lost.
    Wait,
    Recruit,
    SetAgainst {
        site: [u8; 32],
    },
    Attack(FactionTarget),
}

/// The act a faction picked as one period closed, which it carries out in the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionPlan {
    /// The period it is carried out in.
    pub period: u64,
    pub act: FactionAct,
}

/// A member of the player's organization whom a faction beat up: out of fights for [`COLD_CONTACT_PERIODS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionInjury {
    pub member: OrganizationMemberId,
    pub period: u64,
}

/// What a faction is between periods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionBook {
    /// The period it formed in.
    pub formed: u64,
    /// Its members, by workplace; no crew is empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crews: Vec<FactionCrew>,
    /// What it does next.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<FactionPlan>,
    /// The period it last came for somebody in: it does not come again for [`FACTION_ATTACK_PERIODS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub came: Option<u64>,
    /// Those of its members who sit out after a fight they lost: they talk to nobody and nobody finds them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub out: Vec<FactionBeaten>,
    /// The people the movement had met whom it turned back last period, at one workplace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turned_back: Option<FactionCrew>,
    /// The attack it won last period: what it came for is closed to the organization for one period.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broke_up: Option<FactionPlan>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub injuries: Vec<FactionInjury>,
    /// The periods it lost a fight in that can still count toward breaking it up, oldest first (ADR507).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<u64>,
    /// The period it broke up in: it has nobody and does nothing until another may form (ADR507).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded: Option<u64>,
    /// Whether the program it acts for is law and pays, so that what it offers is money and not a promise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub program_pays: bool,
}

impl FactionBook {
    /// All of its members.
    #[must_use]
    pub fn people(&self) -> u64 {
        headcount(&self.crews)
    }

    /// Those of a crew who are not sitting out `period`.
    fn about(&self, crew: &FactionCrew, period: u64) -> u64 {
        self.out
            .iter()
            .filter(|row| row.site == crew.site && row.back > period)
            .fold(crew.people, |left, row| left.saturating_sub(row.people))
    }

    /// Its crews as they are on the street in `period`: nobody who sits it out, and no crew of nobody.
    #[must_use]
    pub fn on_the_street(&self, period: u64) -> Vec<FactionCrew> {
        self.crews
            .iter()
            .map(|crew| FactionCrew {
                site: crew.site,
                people: self.about(crew, period),
            })
            .filter(|crew| crew.people > 0)
            .collect()
    }

    /// The first period it can come for somebody in.
    fn comes_from(&self) -> Option<u64> {
        self.came
            .map(|at| at.saturating_add(FACTION_ATTACK_PERIODS))
    }

    /// What it comes for in `period`, if it comes.
    #[must_use]
    pub fn attack(&self, period: u64) -> Option<FactionTarget> {
        match self.plan {
            Some(FactionPlan {
                period: at,
                act: FactionAct::Attack(target),
            }) if at == period => Some(target),
            _ => None,
        }
    }

    /// The members of the organization still hurt in `period`.
    pub fn hurt(&self, period: u64) -> impl Iterator<Item = OrganizationMemberId> + '_ {
        self.injuries
            .iter()
            .filter(move |row| row.period < period && period - row.period <= COLD_CONTACT_PERIODS)
            .map(|row| row.member)
    }
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
const fn nobody(people: &u64) -> bool {
    *people == 0
}

/// How an attack ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactionAttackEnd {
    /// The organization had called it off or kept away.
    FoundNobody,
    /// The street was held and nobody won it.
    Held,
    /// The faction lost the street.
    Beaten,
    /// The faction won the street.
    BrokeUp,
}

/// One attack, as the journal keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionAttackRecord {
    pub target: FactionTarget,
    pub end: FactionAttackEnd,
    /// Whether the organization met it with a hand of its own, or the organizer stood there alone.
    pub met: bool,
    /// Its people who came.
    pub came: u64,
    /// Those of them who left it for losing.
    pub left: u64,
    /// Those of them who sit out the next period for losing.
    #[serde(default, skip_serializing_if = "nobody")]
    pub out: u64,
    /// Whether it proved the movement: it came for a program, the program stood, and the county didn't read it the
    /// faction's way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub proved: bool,
}

/// What a faction did in one period.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionRecord {
    pub period: u64,
    /// Whether it formed in this period.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub formed: bool,
    pub signed_up: u64,
    pub turned_back: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<FactionAttackRecord>,
    /// Whether it broke up in this period (ADR507).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folded: bool,
}

fn headcount(crews: &[FactionCrew]) -> u64 {
    crews
        .iter()
        .fold(0, |sum, crew| u64::saturating_add(sum, crew.people))
}

/// The people at one workplace, as a faction finds them when a period closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FactionPlace {
    /// The workplace (`SiteId` bytes).
    pub site: [u8; 32],
    /// Everyone at work there.
    pub workers: u64,
    /// Those of them who took the offer it stands for, and whom that offer is worth more to than a member's dues.
    pub open: u64,
    /// Those of the people the offer is made to whom the movement met there in the last year.
    pub met: u64,
}

/// The county as a faction finds it when a period closes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FactionGround {
    /// In workplace order.
    pub places: Vec<FactionPlace>,
    /// Whether the program it acts for is law and pays.
    pub program_pays: bool,
}

impl FactionGround {
    fn at(&self, site: &[u8; 32]) -> Option<&FactionPlace> {
        self.places
            .binary_search_by(|place| place.site.cmp(site))
            .ok()
            .map(|index| &self.places[index])
    }
}

/// The people whom `people` members talk with in a period at the campaign's rate (R2 of ADR363): the same hours and
/// the same cost as the organization's own members.
fn talked_with(config: &OrganizerConfig, people: u64) -> u64 {
    config
        .organization
        .as_ref()
        .filter(|terms| terms.member_contact_cost_hours > 0)
        .map_or(0, |terms| {
            people.saturating_mul(terms.member_contact_hours) / terms.member_contact_cost_hours
        })
}

/// Whom each crew would sign up at its own workplace. Its members talk with anyone who works beside them, and of
/// those they reach, the ones join who took the offer and have not joined yet.
fn joining(
    config: &OrganizerConfig,
    book: &FactionBook,
    ground: &FactionGround,
    period: u64,
) -> Vec<u64> {
    book.crews
        .iter()
        .map(|crew| {
            ground.at(&crew.site).map_or(0, |place| {
                let reached = talked_with(config, book.about(crew, period)).min(place.workers);
                let open = place.open.saturating_sub(crew.people);
                let joins =
                    u128::from(reached) * u128::from(open) / u128::from(place.workers.max(1));
                u64::try_from(joins).unwrap_or(open).min(open)
            })
        })
        .collect()
}

/// The workplace where the faction's founder signs somebody up next: the one with the most people open to it for each
/// one it already has there, itself included; ties by workplace. The founder leads every attack, so while its beaten sit
/// out, so does the founder.
fn next_place(book: &FactionBook, ground: &FactionGround, period: u64) -> Option<[u8; 32]> {
    if book.out.iter().any(|row| row.back > period) {
        return None;
    }
    let has = |site: &[u8; 32]| {
        book.crews
            .iter()
            .find(|crew| crew.site == *site)
            .map_or(0, |crew| crew.people)
    };
    let mut best: Option<(&FactionPlace, u64)> = None;
    for place in &ground.places {
        let there = has(&place.site);
        if place.open <= there {
            continue;
        }
        let better = best.is_none_or(|(held, crew)| {
            u128::from(place.open) * (u128::from(crew) + 1)
                > u128::from(held.open) * (u128::from(there) + 1)
        });
        if better {
            best = Some((place, there));
        }
    }
    best.map(|(place, _)| place.site)
}

/// Sign people up: each crew at its own workplace, and the founder one person wherever most are open to it.
fn sign_up(
    config: &OrganizerConfig,
    book: &mut FactionBook,
    ground: &FactionGround,
    period: u64,
) -> u64 {
    let joins = joining(config, book, ground, period);
    let mut signed: u64 = joins.iter().sum();
    for (crew, joins) in book.crews.iter_mut().zip(joins) {
        crew.people += joins;
    }
    if let Some(site) = next_place(book, ground, period) {
        signed += 1;
        match book.crews.binary_search_by(|crew| crew.site.cmp(&site)) {
            Ok(index) => book.crews[index].people += 1,
            Err(index) => book.crews.insert(index, FactionCrew { site, people: 1 }),
        }
    }
    signed
}

/// Whom a crew would turn back at its own workplace: the workplace with the most, ties by workplace.
fn turning_back(
    config: &OrganizerConfig,
    book: &FactionBook,
    ground: &FactionGround,
    period: u64,
) -> Option<FactionCrew> {
    book.crews
        .iter()
        .filter_map(|crew| {
            let met = ground.at(&crew.site)?.met;
            let people = talked_with(config, book.about(crew, period)).min(met);
            (people > 0).then_some(FactionCrew {
                site: crew.site,
                people,
            })
        })
        .max_by(|left, right| {
            left.people
                .cmp(&right.people)
                .then(right.site.cmp(&left.site))
        })
}

/// The people the organization's own work reached in a period: those its members talked with at work, and the
/// organizer's one.
fn movement_reached(entries: &OrganizerPeriodJournalEntries) -> u64 {
    let members = entries.meeting.as_ref().map_or(0, |meeting| {
        meeting
            .member_contacts
            .iter()
            .filter(|row| !row.at_doors)
            .map(|row| row.households_reached)
            .sum::<u64>()
    });
    members.saturating_add(u64::from(out_working(entries)))
}

/// Whether the organizer was out working in the period, and so could be found.
fn out_working(entries: &OrganizerPeriodJournalEntries) -> bool {
    entries.receipts.iter().any(|receipt| {
        !receipt.standing_work && receipt.hours_spent > 0 && receipt.choice != OrganizerChoice::Hold
    })
}

/// The aid the organization gave in the period or still has on its way: what a faction finds to come for.
fn program(
    state: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
) -> Option<OrganizerAidKind> {
    let underway = state.pending_aid.iter().map(|row| row.gift.kind);
    let given = entries
        .aid_receipts
        .iter()
        .filter(|row| {
            matches!(
                row.practice.outcome,
                OrganizerOutcome::AidPracticeCompleted | OrganizerOutcome::AidPracticeUncompleted
            )
        })
        .map(|row| row.authorization.gift.kind);
    underway.chain(given).min()
}

/// Those of the organization who fight in the street: the organizer and the cadre.
fn street(state: &OrganizerState) -> u64 {
    state.organization.as_ref().map_or(0, |book| {
        let people = book
            .roster
            .members()
            .filter(|member| matches!(member.role, MemberRole::Organizer | MemberRole::Cadre))
            .count();
        u64::try_from(people).unwrap_or(u64::MAX)
    })
}

/// Pick the act of the next period. It comes for a program where there is one, it has the people to come with, it
/// outnumbers those who would stand there and [`FACTION_ATTACK_PERIODS`] have passed since it last came. Otherwise it
/// does what reaches the most people for its hours, and an attack on the organizer reaches as many as the organization's
/// own work did.
fn pick(
    config: &OrganizerConfig,
    state: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
    book: &FactionBook,
    ground: &FactionGround,
) -> FactionAct {
    let next = entries.period.saturating_add(1);
    let there = headcount(&book.on_the_street(next));
    let least = config
        .faction
        .as_ref()
        .map_or(0, |terms| terms.comes_from_people);
    let may_attack = book.comes_from().is_none_or(|from| next >= from)
        && config.agitation.is_some()
        && there >= least
        && there > street(state)
        && street(state) > 0;
    if may_attack {
        if let Some(kind) = program(state, entries) {
            return FactionAct::Attack(FactionTarget::Program(kind));
        }
    }
    let recruits = joining(config, book, ground, next).iter().sum::<u64>()
        + u64::from(next_place(book, ground, next).is_some());
    let turned = turning_back(config, book, ground, next);
    let set_against = turned.map_or(0, |crew| crew.people);
    let most = recruits.max(set_against);
    if may_attack && movement_reached(entries) > most {
        return FactionAct::Attack(FactionTarget::Organizer);
    }
    match turned {
        Some(crew) if set_against > recruits => FactionAct::SetAgainst { site: crew.site },
        _ if recruits == 0 => FactionAct::Wait,
        _ => FactionAct::Recruit,
    }
}

/// The faction's side of a fight in `period`, where it comes for something then: its crews, the largest first.
#[must_use]
pub fn faction_side(state: &OrganizerState, period: u64) -> Option<EngagementFaction> {
    let target = state.faction.as_ref()?.attack(period)?;
    side_for(state, period, target)
}

/// The faction's side of a fight in `period` that the organization goes to it for (ADR507). None where the county has no
/// faction, where all of its people sit the period out, and where it comes for us itself then: that is
/// [`faction_side`]'s fight.
#[must_use]
pub fn sought_side(state: &OrganizerState, period: u64) -> Option<EngagementFaction> {
    let book = state.faction.as_ref()?;
    if book.attack(period).is_some() {
        return None;
    }
    side_for(state, period, FactionTarget::Sought).filter(|side| !side.crews.is_empty())
}

/// What winning a fight in `period` does to the county's faction as a whole, by the numbers of `config` (ADR507).
#[must_use]
pub fn faction_chance(
    config: &OrganizerConfig,
    state: &OrganizerState,
    period: u64,
) -> FactionChance {
    let Some((terms, book)) = config.faction.zip(state.faction.as_ref()) else {
        return FactionChance::Thins;
    };
    let under = terms.break_up.under_people;
    let people = book.people();
    let most_leave =
        headcount(&book.on_the_street(period)).div_ceil(terms.beaten_leave_one_in.max(1));
    if !one_more_breaks_it_up(terms, book, period) || people.saturating_sub(most_leave) >= under {
        FactionChance::Thins
    } else if people < under {
        FactionChance::BreaksUp
    } else {
        FactionChance::MayBreakUp { under }
    }
}

fn side_for(
    state: &OrganizerState,
    period: u64,
    target: FactionTarget,
) -> Option<EngagementFaction> {
    let book = state.faction.as_ref()?;
    let ours: BTreeSet<[u8; 32]> = state
        .organization
        .iter()
        .flat_map(|book| book.roster.members())
        .filter_map(|member| member.slice.map(|slice| slice.site_id))
        .collect();
    Some(EngagementFaction {
        target,
        program_pays: book.program_pays,
        chance: FactionChance::Thins,
        crews: book
            .on_the_street(period)
            .iter()
            .map(|crew| EngagementFactionCrew {
                site: crew.site,
                people: crew.people,
                beside_ours: ours.contains(&crew.site),
            })
            .collect(),
    })
}

/// Whether nobody of the organization stood where the faction came in the closed period.
fn kept_away(target: FactionTarget, entries: &OrganizerPeriodJournalEntries) -> bool {
    match target {
        FactionTarget::Program(kind) => !entries.aid_receipts.iter().any(|row| {
            row.authorization.gift.kind == kind
                && row.practice.outcome != OrganizerOutcome::NoQualifyingSupport
        }),
        FactionTarget::Organizer => !out_working(entries),
        FactionTarget::Sought => false,
    }
}

/// Whether the faction's attack in the closed period finds the organizer alone: it came, nobody met it with a hand of
/// their own, and what it came for was there.
#[must_use]
pub fn faction_finds_organizer(
    opening: &OrganizerState,
    entries: &OrganizerPeriodJournalEntries,
) -> bool {
    opening
        .faction
        .as_ref()
        .and_then(|book| book.attack(entries.period))
        .is_some_and(|target| fight(entries).is_none() && !kept_away(target, entries))
}

/// The engagement an organizer fights whom the faction finds alone: the organizer's own card, played by the engine.
/// None where the deck holds no organizer.
#[must_use]
pub fn organizer_alone(site: u64, deck: &[EngagementCard]) -> Option<OrganizerEngagement> {
    let position = deck
        .iter()
        .position(|card| card.kind == EngagementCardKind::Organizer)?;
    let mut hand = [ENGAGEMENT_UNUSED; ENGAGEMENT_HAND_MAX];
    hand[0] = u8::try_from(position).ok()?;
    Some(OrganizerEngagement {
        site,
        deck: super::engagement_deck_digest(deck),
        hand,
        plays: [ENGAGEMENT_UNUSED; ENGAGEMENT_PLAY_MAX],
        auto: true,
        seeks_faction: false,
    })
}

/// The fight of the period that the organization saw through, where it had one.
fn fight(entries: &OrganizerPeriodJournalEntries) -> Option<&EngagementProgress> {
    let progress = entries.engagement.as_ref()?.progress.as_ref()?;
    let result = progress.result()?;
    (result.outcome != EngagementOutcome::Aborted).then_some(progress)
}

/// How a finished duel ended for the faction that came.
fn end_of(progress: &EngagementProgress) -> FactionAttackEnd {
    let won = progress
        .rounds
        .iter()
        .any(|(round, won)| *round == EngagementRound::Contact && *won);
    match progress.result().map(|result| result.outcome) {
        Some(EngagementOutcome::Blown) => FactionAttackEnd::BrokeUp,
        Some(EngagementOutcome::Aborted) | None => FactionAttackEnd::FoundNobody,
        Some(EngagementOutcome::Clean | EngagementOutcome::Costly) if won => {
            FactionAttackEnd::Beaten
        }
        Some(EngagementOutcome::Clean | EngagementOutcome::Costly) => FactionAttackEnd::Held,
    }
}

/// How many periods apart a faction's attacks are at the least.
///
/// Designed (Amendment AO): five, as on the same page. (1) Gameplay: meeting it each time costs about a tenth of the
/// player's periods, so there is still a year to organize in. (2) Realism: such groups turn out now and then and not
/// every month. (3) Effort to principle: it needs dated attacks of one group over some years, which no source at hand
/// holds.
pub const FACTION_ATTACK_PERIODS: u64 = 5;

/// Beat the people of `crews` whose cards were on the table in `period`: one in so many leave for good by `terms`, the odd
/// one with them, and the rest sit out the periods after it. Returns how many left.
fn beat(
    book: &mut FactionBook,
    terms: OrganizerFactionTerms,
    crews: &[FactionCrew],
    progress: &EngagementProgress,
    period: u64,
) -> u64 {
    let on_the_table: BTreeSet<[u8; 32]> = progress
        .turns
        .iter()
        .filter(|turn| turn.side == EngagementSide::State)
        .filter_map(|turn| turn.card)
        .map(|card| card.id)
        .collect();
    let crews: Vec<FactionPeople> = crews.iter().map(|crew| (crew.site, crew.people)).collect();
    let mut beaten: BTreeMap<[u8; 32], u64> = BTreeMap::new();
    for (card, load) in engagement::faction_loads(&crews) {
        if on_the_table.contains(&card.id) {
            for (site, people) in load {
                *beaten.entry(site).or_default() += people;
            }
        }
    }
    let left = beaten
        .values()
        .sum::<u64>()
        .div_ceil(terms.beaten_leave_one_in);
    let mut gone: Vec<([u8; 32], u64, u64)> = beaten
        .iter()
        .map(|(site, people)| {
            let one_in = terms.beaten_leave_one_in;
            (*site, people / one_in, people % one_in)
        })
        .collect();
    let mut odd = left - gone.iter().map(|(_, whole, _)| whole).sum::<u64>();
    gone.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    for (site, whole, _) in gone {
        let one = u64::from(odd > 0);
        odd -= one;
        if let Some(crew) = book.crews.iter_mut().find(|crew| crew.site == site) {
            crew.people -= whole + one;
        }
        if let Some(people) = beaten.get_mut(&site) {
            *people -= whole + one;
        }
    }
    book.crews.retain(|crew| crew.people > 0);
    let back = period
        .saturating_add(terms.beaten_out_periods)
        .saturating_add(1);
    book.out.extend(
        beaten
            .into_iter()
            .filter(|(_, people)| *people > 0 && terms.beaten_out_periods > 0)
            .map(|(site, people)| FactionBeaten { site, people, back }),
    );
    left
}

/// Settle the fight of the closed period with those of its people in `crews`: `alone` is the fight of an organizer it
/// found alone.
fn settle_fight(
    book: &mut FactionBook,
    terms: OrganizerFactionTerms,
    crews: &[FactionCrew],
    target: FactionTarget,
    entries: &OrganizerPeriodJournalEntries,
    alone: Option<&OrganizerEngagementRecord>,
) -> FactionAttackRecord {
    let met = fight(entries);
    let period = entries.period;
    if target != FactionTarget::Sought {
        book.came = Some(period);
    }
    let progress = met.or_else(|| alone.and_then(|record| record.progress.as_ref()));
    let mut record = FactionAttackRecord {
        target,
        end: progress.map_or(FactionAttackEnd::FoundNobody, end_of),
        met: met.is_some(),
        came: progress.map_or(0, |progress| {
            progress
                .state_hand
                .iter()
                .filter(|card| card.kind == EngagementCardKind::Militia)
                .map(|card| card.people)
                .sum()
        }),
        left: 0,
        out: 0,
        proved: proves(target)
            && progress
                .and_then(EngagementProgress::result)
                .is_some_and(EngagementResult::came_through),
    };
    match record.end {
        FactionAttackEnd::Beaten => {
            let rested: u64 = book.out.iter().map(|row| row.people).sum();
            record.left = progress.map_or(0, |progress| beat(book, terms, crews, progress, period));
            record.out = book.out.iter().map(|row| row.people).sum::<u64>() - rested;
        }
        FactionAttackEnd::BrokeUp if target != FactionTarget::Sought => {
            book.broke_up = Some(FactionPlan {
                period: period.saturating_add(1),
                act: FactionAct::Attack(target),
            });
        }
        // Where we went to it, it had come for nothing that it could close.
        FactionAttackEnd::FoundNobody | FactionAttackEnd::Held | FactionAttackEnd::BrokeUp => {}
    }
    if let Some(record) = entries.engagement.as_ref().filter(|_| met.is_some()) {
        let hurt = record.members_beaten();
        book.injuries.extend(
            hurt.into_iter()
                .map(|member| FactionInjury { member, period }),
        );
    }
    record
}

/// Whether beating off this attack proves the movement as coming through a State operation does: it came for a program
/// and the program stood (the Director, 25 December 2026: "Take all three").
pub(super) const fn proves(target: FactionTarget) -> bool {
    matches!(target, FactionTarget::Program(_))
}

/// Whether losing in `period` is the loss that breaks the faction of `book` up, where few enough of it are left.
fn one_more_breaks_it_up(terms: OrganizerFactionTerms, book: &FactionBook, period: u64) -> bool {
    terms
        .break_up
        .one_more_by(&book.lost)
        .is_some_and(|by| period <= by)
}

/// The first period another faction can form in, where the one of `book` broke up.
fn folded_until(terms: OrganizerFactionTerms, book: &FactionBook) -> Option<u64> {
    book.folded.map(|at| {
        at.saturating_add(terms.break_up.gone_periods)
            .saturating_add(1)
    })
}

/// What is left of `book` once it breaks up in `period`: whom it hurt, and nobody of its own.
fn folded(book: FactionBook, period: u64) -> FactionBook {
    FactionBook {
        crews: Vec::new(),
        plan: None,
        came: None,
        out: Vec::new(),
        turned_back: None,
        broke_up: None,
        lost: Vec::new(),
        folded: Some(period),
        ..book
    }
}

/// Whether the fight that the faction of `book` lost in `period` breaks it up, with those who are left of it by then. One
/// that stands remembers the loss.
fn breaks_up(terms: OrganizerFactionTerms, book: &mut FactionBook, period: u64) -> bool {
    if one_more_breaks_it_up(terms, book, period) && book.people() < terms.break_up.under_people {
        return true;
    }
    if terms.break_up.losses > 1 {
        book.lost.push(period);
    }
    false
}

/// The county's faction as it closes a period.
enum Opened {
    Stands(FactionBook),
    Forms(FactionBook),
    /// There is none: nobody is open to it, or the last one broke up too lately, and its book says when.
    Nothing(Option<FactionBook>),
}

/// The faction of `book` with whoever it hurt long enough ago well again, or the one that forms in `period`.
fn opened(
    terms: OrganizerFactionTerms,
    book: Option<FactionBook>,
    ground: &FactionGround,
    period: u64,
) -> Opened {
    let mut hurt = Vec::new();
    if let Some(mut book) = book {
        book.injuries
            .retain(|row| period.saturating_sub(row.period) < COLD_CONTACT_PERIODS);
        match folded_until(terms, &book) {
            None => return Opened::Stands(book),
            Some(until) if period < until => return Opened::Nothing(Some(book)),
            // Whoever the last one hurt is no better for another one forming.
            Some(_) => hurt = book.injuries,
        }
    }
    if ground.places.iter().all(|place| place.open == 0) {
        return Opened::Nothing(None);
    }
    Opened::Forms(FactionBook {
        formed: period,
        crews: Vec::new(),
        plan: Some(FactionPlan {
            period,
            act: FactionAct::Recruit,
        }),
        came: None,
        out: Vec::new(),
        turned_back: None,
        broke_up: None,
        injuries: hurt,
        lost: Vec::new(),
        folded: None,
        program_pays: false,
    })
}

/// Close one period of the county's faction: carry out the act it had picked, let go those whom its offer no longer
/// holds, and pick the next. `next` is the organization's state after its own period, whose faction is still the
/// opening's; `alone` is the fight of an organizer it found alone.
pub fn close_faction(
    config: &OrganizerConfig,
    next: &mut OrganizerState,
    entries: &mut OrganizerPeriodJournalEntries,
    ground: &FactionGround,
    alone: Option<&OrganizerEngagementRecord>,
) {
    let Some(terms) = config.faction else {
        return;
    };
    let period = entries.period;
    let mut record = FactionRecord {
        period,
        formed: false,
        signed_up: 0,
        turned_back: 0,
        attack: None,
        folded: false,
    };
    let mut book = match opened(terms, next.faction.take(), ground, period) {
        Opened::Stands(book) => book,
        Opened::Forms(book) => {
            record.formed = true;
            book
        }
        Opened::Nothing(gone) => {
            next.faction = gone;
            return;
        }
    };
    book.program_pays = ground.program_pays;
    book.turned_back = None;
    book.broke_up = None;
    let on_the_street = book.on_the_street(period);
    match book.plan.take().filter(|plan| plan.period == period) {
        Some(FactionPlan {
            act: FactionAct::Recruit,
            ..
        }) => record.signed_up = sign_up(config, &mut book, ground, period),
        Some(FactionPlan {
            act: FactionAct::SetAgainst { .. },
            ..
        }) => {
            book.turned_back = turning_back(config, &book, ground, period);
            record.turned_back = book.turned_back.map_or(0, |crew| crew.people);
        }
        Some(FactionPlan {
            act: FactionAct::Attack(target),
            ..
        }) => {
            // An organizer who holds a program alone proves the movement as a crowd would.
            let attack = settle_fight(&mut book, terms, &on_the_street, target, entries, alone);
            if attack.proved {
                let engagement = next.engagement.get_or_insert_with(EngagementBook::default);
                engagement.proven.get_or_insert(period);
            }
            record.attack = Some(attack);
        }
        _ => {}
    }
    // Where the organization went to it, its people did what they had picked and lost or held the street besides.
    let sought = entries
        .engagement
        .as_ref()
        .is_some_and(|fight| fight.faction == Some(FactionTarget::Sought));
    if sought && fight(entries).is_some() {
        let target = FactionTarget::Sought;
        record.attack = Some(settle_fight(
            &mut book,
            terms,
            &on_the_street,
            target,
            entries,
            None,
        ));
    }
    // Those who have sat it out are back for the next.
    book.out.retain(|row| row.back > period.saturating_add(1));
    // It holds nobody whom the offer no longer holds.
    for crew in &mut book.crews {
        let open = ground.at(&crew.site).map_or(0, |place| place.open);
        crew.people = crew.people.min(open);
    }
    book.crews.retain(|crew| crew.people > 0);
    // It breaks up before it picks anything more (ADR507).
    let beaten = record
        .attack
        .is_some_and(|attack| attack.end == FactionAttackEnd::Beaten);
    if beaten && breaks_up(terms, &mut book, period) {
        record.folded = true;
        next.faction = Some(folded(book, period));
        entries.faction = Some(record);
        return;
    }
    book.lost
        .retain(|at| at.saturating_add(terms.break_up.within_periods) > period);
    let act = pick(config, next, entries, &book, ground);
    book.plan = Some(FactionPlan {
        period: period.saturating_add(1),
        act,
    });
    next.faction = Some(book);
    entries.faction = Some(record);
}

/// The refusal of an act that an attack closed: aid the people who come for it stay away from for a period, and any
/// act of an organizer who is laid up for one.
pub(super) fn refusal(
    state: &OrganizerState,
    choice: OrganizerChoice,
    resolves_period: u64,
) -> Option<OrganizerRefusal> {
    let broke_up = state
        .faction
        .as_ref()?
        .broke_up
        .filter(|plan| plan.period == resolves_period)?;
    match broke_up.act {
        FactionAct::Attack(FactionTarget::Program(kind)) => {
            (super::aid::aid_kind(choice) == Some(kind)).then_some(OrganizerRefusal::AidBrokenUp)
        }
        FactionAct::Attack(FactionTarget::Organizer) => (!matches!(
            choice,
            OrganizerChoice::Hold | OrganizerChoice::PauseStanding
        ))
        .then_some(OrganizerRefusal::OrganizerHurt),
        _ => None,
    }
}

/// What the organizer knows of one of the faction's crews.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerFactionCrewNotice {
    pub site: [u8; 32],
    /// How many, known only where the organization has investigated the workplace or has members in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<u64>,
}

/// The county's faction as the organizer sees it. What it comes for next always shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerFactionNotice {
    pub kind: FactionKind,
    pub formed: u64,
    /// It comes for nobody with fewer people than this.
    pub comes_from_people: u64,
    pub crews: Vec<OrganizerFactionCrewNotice>,
    /// What it comes for in the coming period.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coming: Option<FactionTarget>,
    /// The first period it can come for us again in, where that is later than the coming one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back_from: Option<u64>,
    /// What is closed to the organization in the coming period because the faction won.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broke_up: Option<FactionTarget>,
    /// The members it hurt who are still out of fights in the coming period.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hurt: Vec<OrganizationMemberId>,
    /// What it did in the period that closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<FactionRecord>,
    /// Where one more loss would break it up, by when and with how few of it left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close: Option<FactionClose>,
    /// Where it broke up, the first period another can form in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone_until: Option<u64>,
}

/// How close a faction is to breaking up: one loss away (ADR507).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionClose {
    /// The last period a win breaks it up in.
    pub by: u64,
    /// It breaks up only with fewer than this many people left.
    pub under: u64,
}

/// The notice of the county's faction; none before it forms.
pub(super) fn notice(
    config: &OrganizerConfig,
    state: &OrganizerState,
    journal: &OrganizerPeriodJournal,
) -> Option<OrganizerFactionNotice> {
    let (terms, book) = config.faction.as_ref().zip(state.faction.as_ref())?;
    let known: BTreeSet<[u8; 32]> = state
        .organization
        .iter()
        .flat_map(|book| {
            let investigated = book
                .investigated_workplaces
                .iter()
                .map(|row| row.workplace.site_id);
            let ours = book
                .roster
                .members()
                .filter_map(|member| member.slice.map(|slice| slice.site_id));
            investigated.chain(ours)
        })
        .collect();
    let coming = state.period.saturating_add(1);
    Some(OrganizerFactionNotice {
        kind: terms.kind,
        formed: book.formed,
        comes_from_people: terms.comes_from_people,
        crews: book
            .crews
            .iter()
            .map(|crew| OrganizerFactionCrewNotice {
                site: crew.site,
                people: known.contains(&crew.site).then_some(crew.people),
            })
            .collect(),
        coming: book.attack(coming),
        back_from: book.comes_from().filter(|from| *from > coming),
        broke_up: book.broke_up.and_then(|plan| match plan.act {
            FactionAct::Attack(target) if plan.period == coming => Some(target),
            _ => None,
        }),
        hurt: book.hurt(coming).collect(),
        last: journal
            .latest()
            .filter(|entries| entries.period == state.period)
            .and_then(|entries| entries.faction),
        close: terms
            .break_up
            .one_more_by(&book.lost)
            .filter(|by| !book.lost.is_empty() && *by >= coming)
            .map(|by| FactionClose {
                by,
                under: terms.break_up.under_people,
            }),
        gone_until: folded_until(*terms, book).filter(|until| *until > coming),
    })
}

/// Whether a stored book is one this module could have written.
pub(super) fn sound(book: &FactionBook, period: u64) -> bool {
    book.formed <= period
        && book.crews.iter().all(|crew| crew.people > 0)
        && book
            .crews
            .windows(2)
            .all(|pair| pair[0].site < pair[1].site)
        // While a period closes, the act of that very period still stands until the faction carries it out.
        && book.plan.is_none_or(|plan| plan.period >= period)
        && book.came.is_none_or(|at| at <= period)
        && book.out.iter().all(|row| row.people > 0)
        && book.injuries.iter().all(|row| row.period <= period)
        && book.lost.iter().all(|at| *at <= period)
        && book.lost.windows(2).all(|pair| pair[0] < pair[1])
        && book.folded.is_none_or(|at| {
            at <= period && book.crews.is_empty() && book.plan.is_none() && book.out.is_empty()
        })
}
