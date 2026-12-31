//! The organization's book in the organizer's saved state, the meeting order and the meeting
//! receipt (PER-401).
//!
//! A campaign whose config carries [`OrganizerOrganizationTerms`] keeps an [`OrganizationBook`]:
//! the member roster, the record of acts let slide, the agenda of the next meeting, the
//! invitations the invited households have yet to weigh, and what the organization's fund and
//! contracts brought its members (ADR348). A campaign without the terms keeps no book, and its
//! saved bytes are what they were before the book existed.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use babylon_kernel::clock::TICKS_PER_YEAR;
use serde::{Deserialize, Serialize};

use super::nonnegative_decimal_i128;
use super::OrganizerMembersGive;
use super::StrikeLine;
use super::{
    OrganizerCadreNotice, OrganizerConfig, OrganizerError, OrganizerFullTimeNotice,
    OrganizerFullTimeRow, OrganizerInvestigatedWorkplace, OrganizerLearnerNotice,
    OrganizerLearnerRow, OrganizerPeriodJournal, OrganizerPeriodJournalEntries,
    OrganizerPrisonWork, OrganizerRefusal, OrganizerState, OrganizerStrikeTerms, OrganizerTimeUse,
};
use crate::{
    AgendaItem, AgendaItemId, AgendaItemKey, BenefitKind, Detention, DetentionAgendaItem,
    DetentionAnswer, DocumentableLead, EventId, ForceKind, HouseholdStanding, LiberalAct,
    LiberalActKind, MeetingChoice, MemberRole, MemberSlice, MembershipBenefit, MembershipDecision,
    OrganizationDues, OrganizationMemberId, OrganizationRoster, SlideRecord, SplitPressure,
    TreeNodeId, COLD_CONTACT_PERIODS,
};

/// Designed: the most agenda items one order may name for struggle.
pub const ORGANIZER_MEETING_ORDER_MAX_ITEMS: usize = 32;

/// The Designed terms of the organization's internal life, captured when the campaign opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerOrganizationTerms {
    /// The most whole hours a period one member gives.
    pub member_hours_cap: u64,
    /// The hours a period the organization assigns each cadre and supporter.
    pub member_assignment_hours: u64,
    /// Organizer hours that struggle over one agenda item costs.
    pub struggle_hours_per_item: u64,
    /// The slide count of one member at which the meeting names split pressure.
    pub split_threshold: u32,
    /// Designed (Amendment AO, ADR363 R2): the hours a period each member household of a slice
    /// gives to contacts with its fellow workers at its own workplace. Nothing in a campaign whose
    /// members organize no one; nothing is not written, so such a campaign keeps its bytes.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub member_contact_hours: u64,
    /// Designed (Amendment AO, ADR363 R2): the hours of members' contact that reach one household
    /// at their workplace. Nothing exactly where `member_contact_hours` is nothing.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub member_contact_cost_hours: u64,
    /// The most hours a period the organization can ask of each member household, which then weighs those it gives with
    /// its dues (R261231). Nothing, and not written, where its members give `member_contact_hours` and nobody weighs them.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub member_hours_most: u64,
    /// The hours a period each member household of a slice gives to common land once the members are sent there
    /// (ADR441). Nothing, and not written, where the campaign's country keeps no land of its farms.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub common_land_hours: u64,
    /// The care program the members can be sent to. Not written where the campaign offers none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub care: Option<OrganizerCareTerms>,
}

/// A program that looks after people who go without care: what it gives, and what an hour of the members' comes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCareTerms {
    /// The service it gives (`GoodId` bytes) and its unit (`UnitId` bytes).
    pub good_id: [u8; 32],
    pub unit_id: [u8; 32],
    /// The hours a period each member household of a slice gives it.
    pub hours_per_household: u64,
    /// `units` of the service take `units_take_hours` hours, as at the paid providers.
    pub units: u64,
    pub units_take_hours: u64,
}

impl OrganizerCareTerms {
    /// The units that `hours` come to; none on overflow.
    #[must_use]
    pub fn units_in(&self, hours: u64) -> Option<u64> {
        let units = u128::from(hours) * u128::from(self.units);
        u64::try_from(units.checked_div(u128::from(self.units_take_hours))?).ok()
    }

    const fn is_valid(&self) -> bool {
        self.hours_per_household > 0 && self.units > 0 && self.units_take_hours > 0
    }
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes the field by reference"
)]
const fn is_zero(hours: &u64) -> bool {
    *hours == 0
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes the field by reference"
)]
const fn is_no_money(micros: &i128) -> bool {
    *micros == 0
}

/// Designed by the Director's ruling of 2026-12-15 (ADR363 R1): the steps of pay an organizing
/// demand asks, the smallest ask a call may make.
pub const ORGANIZING_DEMAND_STEPS: u16 = 1;

/// An organizing demand (ADR363 R1): the organization is organizing at `workplace`, which it has
/// investigated, for a rise of [`ORGANIZING_DEMAND_STEPS`] steps of pay. `period` is the period of
/// its last contact there. It counts in each slice's weighing there (PF8) until a call is put
/// there or a year has passed since that contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerOrganizingDemand {
    pub workplace: OrganizerStrikeTerms,
    /// The period of the organization's last contact at the workplace.
    pub period: u64,
}

impl OrganizerOrganizingDemand {
    /// Whether the demand still stands after `period`: its contact was made within the last year.
    #[must_use]
    pub const fn stands_after(&self, period: u64) -> bool {
        self.period <= period && period - self.period < TICKS_PER_YEAR
    }
}

/// The hours one member slice gave to contacts at its workplace in a period (ADR363 R2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMemberContactHours {
    pub member: OrganizationMemberId,
    /// The principal of the household group the slice is of, whose time the hours leave.
    pub household: [u8; 32],
    /// The whole hours the slice's households gave; never nothing.
    pub hours: u64,
}

/// The contacts the member slices at one workplace made in a period (ADR363 R2): the hours each
/// gave, in member order, and the households of their fellow workers those hours reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each says one place the hours went instead of a workplace, and only the one that holds is written"
)]
pub struct OrganizerMemberContacts {
    pub workplace: OrganizerStrikeTerms,
    /// The receipt of these contacts: an invitation they reach names it.
    pub receipt_id: [u8; 32],
    pub hours: Vec<OrganizerMemberContactHours>,
    /// The households reached: the hours given over the hours one household takes, exactly.
    pub households_reached: u64,
    /// Whether the hours went to doors in the home district for the campaign, where they invite
    /// nobody, rather than to the workplace (design B.6). Not written for the workplace.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub at_doors: bool,
    /// The prison the hours went to, and whom there they were given (ADR452): they invite nobody at the workplace.
    /// Not written for the workplace or for doors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_prison: Option<OrganizerPrisonWork>,
    /// Whether the hours went to common land instead (ADR441), where they save soil and grow food, and invite
    /// nobody. Never with `at_doors`, and not written for the workplace.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_common_land: bool,
    /// Whether the hours went to standing at doors the court's officers come to (ADR431), where they reach nobody new.
    /// Not written otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub standing: bool,
    /// Whether the hours went to a care program instead, where they look after people who go without care, and invite
    /// nobody. Not written elsewhere.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub giving_care: bool,
}

impl OrganizerMemberContacts {
    /// Whether these hours are of members who joined where they live and have no workplace (ADR190).
    #[must_use]
    pub fn from_home(&self) -> bool {
        self.workplace.site_id == [0; 32]
    }

    /// Whether the hours were given at the workplace, to talk with the people there.
    #[must_use]
    pub const fn at_work(&self) -> bool {
        !self.at_doors
            && !self.on_common_land
            && !self.standing
            && !self.giving_care
            && self.at_prison.is_none()
    }

    /// The hours the members gave in all; none on overflow.
    #[must_use]
    pub fn hours_given(&self) -> Option<u64> {
        self.hours
            .iter()
            .try_fold(0_u64, |sum, row| sum.checked_add(row.hours))
    }
}

/// What orders a book's invitations: the household's principal, then for a slice its
/// workplace and unit (`SiteId` and `UnitId` bytes).
pub type InvitationKey = ([u8; 32], Option<([u8; 32], [u8; 32])>);

/// An invitation a household has yet to weigh.
///
/// The organization invites a household it reached in a period; the household decides at the
/// next period's resolution, from the receipts closed by then (PF8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationInvitation {
    /// The invited household's principal identity.
    pub household: [u8; 32],
    /// The period the organization reached the household.
    pub invited_period: u64,
    /// The organizer receipt that reached the household.
    pub reached_by: [u8; 32],
    /// The sitting act of the meeting that issued the invitation; a join names it as its cause.
    pub invitation_event: EventId,
    /// The slice of the household's group the invitation reached, where it reached a few of its
    /// households at the organization's workplace (ADR348 R3). An invitation of a whole group has
    /// none and is written as it was before slices existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slice: Option<MemberSlice>,
    /// The care that asks it, where it is invited through the members' program (ADR190): what a carried home got, or
    /// what a home where nobody is paid can count on. Not written for any other invitation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub care: Option<MembershipBenefit>,
}

impl OrganizationInvitation {
    /// The identity the invited household, or slice, would hold as a member.
    #[must_use]
    pub fn member_id(&self, organization: u64) -> OrganizationMemberId {
        OrganizationMemberId::of(organization, self.household, self.slice.as_ref())
    }

    /// The key that orders a book's invitations: the household, then the slice's workplace and
    /// unit (a whole group's invitation first).
    #[must_use]
    pub fn key(&self) -> InvitationKey {
        (
            self.household,
            self.slice.map(|slice| (slice.site_id, slice.unit_id)),
        )
    }
}

/// One benefit the organization brought one member, as its book keeps it for PF8 (ADR348 R5):
/// what its fund paid the member as strike pay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationBrought {
    pub member: OrganizationMemberId,
    pub benefit: MembershipBenefit,
}

/// Designed (ADR323 F6 and the line on Designed figures; design item 17): a contract's term, in
/// periods, from the first period it covers to its last. Source: the United Auto Workers'
/// contracts of 2023 with the three Detroit automakers, ratified in November 2023 and running to
/// April 30, 2028: four and a half years. A period is four weeks (13 a year, `TICKS_PER_YEAR`), so
/// four and a half years is 58.5 periods; the term is held at 58, the whole number nearer the
/// source's own dates (about 4.4 years).
pub const CONTRACT_TERM_PERIODS: u64 = 58;

/// Designed (ADR323 F6; design item 17): bargaining opens this many periods before a contract's
/// end. Source: the same contracts of 2023, whose bargaining opened two months before the old
/// contracts ended; two months is about two four-week periods. Bargaining is open in the
/// contract's last `CONTRACT_BARGAINING_PERIODS` periods.
pub const CONTRACT_BARGAINING_PERIODS: u64 = 2;

/// A contract the organization won (PF11): the rate it asked holds at the workplace and unit
/// from `from_period`, `rise_micros_per_hour` above the rate before the call (ADR348 R5), until
/// `last_period`. Until then the organization calls no stoppage there and pays no strike pay
/// there, and the employer does not cut (ADR323 F6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationContract {
    pub site_id: [u8; 32],
    pub unit_id: [u8; 32],
    /// The first period the won rate holds.
    pub from_period: u64,
    /// The last period the contract covers; renewal moves it on by a term (PF11).
    pub last_period: u64,
    /// The rise of an hour, in micros; positive.
    #[serde(with = "nonnegative_decimal_i128")]
    pub rise_micros_per_hour: i128,
    /// The line the winning call was put under (the Director's ruling of 2026-12-17 on trade-union
    /// strikes), none where it was put under none. Left off the wire when none, so a contract
    /// saved before the line keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<StrikeLine>,
}

impl OrganizationContract {
    /// The contract won at `site_id` and `unit_id`, holding from `from_period` for one term
    /// (`CONTRACT_TERM_PERIODS`). None on overflow.
    #[must_use]
    pub const fn won(
        site_id: [u8; 32],
        unit_id: [u8; 32],
        from_period: u64,
        rise_micros_per_hour: i128,
    ) -> Option<Self> {
        let Some(last_period) = from_period.checked_add(CONTRACT_TERM_PERIODS - 1) else {
            return None;
        };
        Some(Self {
            site_id,
            unit_id,
            from_period,
            last_period,
            rise_micros_per_hour,
            line: None,
        })
    }

    /// The contract, won by a call put under `line`.
    #[must_use]
    pub const fn with_line(self, line: Option<StrikeLine>) -> Self {
        Self { line, ..self }
    }

    /// The workplace the contract covers.
    #[must_use]
    pub const fn workplace(&self) -> OrganizerStrikeTerms {
        OrganizerStrikeTerms {
            site_id: self.site_id,
            unit_id: self.unit_id,
        }
    }

    /// Whether the contract covers `period`: from its first period to its last.
    #[must_use]
    pub const fn covers(&self, period: u64) -> bool {
        self.from_period <= period && period <= self.last_period
    }

    /// The first period of bargaining: `CONTRACT_BARGAINING_PERIODS` before the end, never
    /// before the contract's first period.
    #[must_use]
    pub const fn bargaining_opens(&self) -> u64 {
        let opens = self
            .last_period
            .saturating_add(1)
            .saturating_sub(CONTRACT_BARGAINING_PERIODS);
        if opens < self.from_period {
            self.from_period
        } else {
            opens
        }
    }

    /// The contract as renewed as it stands (PF11): the same rise for one more term. None on
    /// overflow.
    #[must_use]
    pub const fn renewed(self) -> Option<Self> {
        let Some(last_period) = self.last_period.checked_add(CONTRACT_TERM_PERIODS) else {
            return None;
        };
        Some(Self {
            last_period,
            ..self
        })
    }
}

/// The contract of `book` that covers `workplace` in `period` (PF11), if one does.
#[must_use]
pub fn contract_covering(
    book: &OrganizationBook,
    workplace: OrganizerStrikeTerms,
    period: u64,
) -> Option<&OrganizationContract> {
    book.contracts
        .iter()
        .find(|contract| contract.workplace() == workplace && contract.covers(period))
}

/// The organization's own record: who its members are and what its meetings left open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationBook {
    pub roster: OrganizationRoster,
    pub slide_record: SlideRecord,
    /// The items the next period's meeting takes up, in key order.
    pub agenda: Vec<AgendaItem>,
    /// The invitations issued in the state's period, in household order.
    pub pending_invitations: Vec<OrganizationInvitation>,
    /// The detentions of members the next period's meeting answers, in member order (ADR344 R1).
    /// An empty list is not written, so a book with no detention keeps its bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub detentions: Vec<DetentionAgendaItem>,
    /// The detained members whose contacts and agreements are still quiet next period, in
    /// member order. An empty list is not written, so a book with none keeps its bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cold: Vec<ColdContacts>,
    /// What the organization's fund paid each member within the last year, in member, period and
    /// receipt order (ADR348 R5). An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub brought: Vec<OrganizationBrought>,
    /// The contracts the organization has won, in workplace, unit and period order (ADR348 R5).
    /// An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contracts: Vec<OrganizationContract>,
    /// The workplaces and units besides the organization's own where a household group on its roster
    /// whole is paid a wage with hours on the rolls as the period opens, in site and unit order
    /// (ADR349 R10). The close writes them from the economy after the meeting; an empty list is not
    /// written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub whole_member_workplaces: Vec<OrganizerStrikeTerms>,
    /// The county workplaces the organization has investigated, each with the last period it did, in
    /// site and unit order (ADR360 R7). The meeting writes them from its period's receipts; an empty
    /// list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub investigated_workplaces: Vec<OrganizerInvestigatedWorkplace>,
    /// The organizing demands that stand, in site and unit order (ADR363 R1). The meeting writes
    /// them from its period's receipts; an empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub organizing_demands: Vec<OrganizerOrganizingDemand>,
}

/// The contacts and agreements one detained member carried, quiet since the detention began.
///
/// For [`COLD_CONTACT_PERIODS`] periods from `from_period` the organization gets no hours
/// through `household` for a visit or any other practice, however soon the member is free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColdContacts {
    pub member: OrganizationMemberId,
    /// The member's household, whose hours carry the member's ties.
    pub household: [u8; 32],
    /// The first period of the detention.
    pub from_period: u64,
}

impl ColdContacts {
    /// Whether the member's ties are quiet in `period`.
    #[must_use]
    pub const fn quiet(&self, period: u64) -> bool {
        self.from_period <= period && period - self.from_period < COLD_CONTACT_PERIODS
    }
}

/// The part of an order that decides the next meeting: the agenda items to struggle over and
/// the detained members to pay support for.
///
/// Every due item the order does not name slides, and every detention it does not name is
/// absorbed. An empty order is not written, so a command without one keeps the bytes and the
/// commitment identity it had before meetings existed; an order that names no detention keeps
/// the bytes it had before detentions existed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMeetingOrder {
    pub struggle: BTreeSet<AgendaItemId>,
    /// The detained members the meeting pays support for (ADR344 R1), by roster identity.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub support: BTreeSet<OrganizationMemberId>,
    /// The member the organization names to begin a year of work toward cadre (ADR503): at most one a period.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub train: Option<OrganizationMemberId>,
    /// The cadre the organization takes off the job and feeds from the next period on (ADR505).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub full_time: BTreeSet<OrganizationMemberId>,
    /// The cadre it feeds no longer, who look for work in the next period (ADR505).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub back_to_work: BTreeSet<OrganizationMemberId>,
    /// The hours a period each member household gives from this meeting on (R261231): one row, or none to leave them as
    /// they stand.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members_give: Vec<OrganizerMembersGive>,
}

impl OrganizerMeetingOrder {
    /// Whether the order names no item, no detention, nobody to learn and nobody to take off the job or send back.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.struggle.is_empty()
            && self.support.is_empty()
            && self.train.is_none()
            && self.full_time.is_empty()
            && self.back_to_work.is_empty()
            && self.members_give.is_empty()
    }
}

/// One agenda item as the organizer sees it before the meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMeetingNoticeItem {
    /// The name an order gives the item.
    pub id: AgendaItemId,
    pub member: OrganizationMemberId,
    pub kind: LiberalActKind,
}

/// One member's slides so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMemberSlides {
    pub member: OrganizationMemberId,
    pub slides: u32,
}

/// One detention of a member as the organizer sees it (ADR344 R1).
///
/// An order pays support by naming `member` while `answer` is absent; the meeting of
/// `meeting_period` then writes the answer, and paid support moves `release_period` earlier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerDetentionNotice {
    pub member: OrganizationMemberId,
    /// The first period the member is held.
    pub from_period: u64,
    /// The periods the detention was drawn to last.
    pub periods: u64,
    /// The first period the member is free again, as the answer so far leaves it.
    pub release_period: u64,
    /// Whether the member is held in the view's period.
    pub held: bool,
    /// The period of the meeting that answers the detention.
    pub meeting_period: u64,
    /// The price of support, in micros.
    #[serde(with = "nonnegative_decimal_i128")]
    pub support_micros: i128,
    /// The meeting's answer; absent until the meeting sits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<DetentionAnswer>,
    /// The force that holds the member; absent for City PD, so a notice of a City PD detention
    /// keeps the bytes it had before the other forces (ADR347 E.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force: Option<ForceKind>,
    /// The federal notice (ADR347 C.7): why no support can be paid for this detention. The
    /// meeting can only absorb it, and an order that names the member buys nothing. Absent
    /// where the force that holds the member allows support.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_support: Option<DetentionSupportBar>,
}

impl OrganizerDetentionNotice {
    /// The force that holds the member.
    #[must_use]
    pub const fn force_kind(&self) -> ForceKind {
        match self.force {
            Some(kind) => kind,
            None => ForceKind::CityPd,
        }
    }

    /// The slug of the State tree node that opened the act: detain-known-organizers for City
    /// PD, the fusion center for the state force and federal charges for the federal force.
    #[must_use]
    pub const fn node(&self) -> &'static str {
        self.force_kind().detention_node()
    }
}

/// Why the organization can pay no support for a detention (ADR347 C.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DetentionSupportBar {
    /// A federal detention. Federal law orders one only where no condition, bail included,
    /// would assure the person's appearance (18 U.S.C. 3142(e)(1)), and bars a financial
    /// condition that results in detention (3142(c)(2)).
    FederalDetention,
}

impl DetentionSupportBar {
    /// What bars support for a detention by `force`, or None where the force allows it.
    #[must_use]
    pub const fn of(force: ForceKind) -> Option<Self> {
        if force.allows_support() {
            None
        } else {
            Some(Self::FederalDetention)
        }
    }
}

/// One detained member's quiet ties as the organizer sees them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerColdContactsNotice {
    pub member: OrganizationMemberId,
    /// The member's household, whose hours carry the member's ties.
    pub household: [u8; 32],
    /// The first period of the detention.
    pub from_period: u64,
    /// The first period the ties are open again.
    pub thaw_period: u64,
}

/// A node of the State's tree City PD has used on the organization, and the first period it did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStateNodeUse {
    pub node: TreeNodeId,
    pub first_period: u64,
}

/// What the organizer sees of the next meeting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMeetingNotice {
    /// The items the next meeting takes up, in key order.
    pub items: Vec<OrganizerMeetingNoticeItem>,
    pub struggle_hours_per_item: u64,
    /// The organizer's standing hours a period. What is really free is known only when the period
    /// resolves: the meeting struggles while the household's free hours last.
    pub hours_available: u64,
    /// The members with at least one slide, in member order.
    pub slides: Vec<OrganizerMemberSlides>,
    pub split_threshold: u32,
    pub member_count: u32,
    /// The detentions of members the next meeting answers, and those a meeting has answered
    /// that still hold, in member order (ADR344 R1). An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub detentions: Vec<OrganizerDetentionNotice>,
    /// The detained members whose ties are quiet in the view's period or the next, in member
    /// order. An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cold: Vec<OrganizerColdContactsNotice>,
    /// The members that are slices of a household group (ADR348), in member order: each a
    /// handful of the group's households at one workplace. An empty list is not written, so a
    /// notice of a roster of whole groups keeps its bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slices: Vec<OrganizerSliceNotice>,
    /// The members who left at the meeting of the view's period, in the order the meeting took
    /// their decisions. An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<OrganizerLeaverNotice>,
    /// The organization's cadre, in member order. An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cadre: Vec<OrganizerCadreNotice>,
    /// The members learning, the longest first, each with what is still missing (ADR503). An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub learners: Vec<OrganizerLearnerNotice>,
    /// The cadre off the job, and those on it again who were off it in the period that closed, in member order
    /// (ADR505). An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub full_time: Vec<OrganizerFullTimeNotice>,
    /// The cadre the organization can take off the job now, in member order (ADR505). An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub can_go_full_time: Vec<OrganizationMemberId>,
    /// The members the organization can name to learn now, in member order: none while every place beside the organizer
    /// and the cadre is taken. An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub can_learn: Vec<OrganizationMemberId>,
}

/// One member who left at the period's meeting, with the two sides of its weighing that the
/// meeting's receipt keeps (PF8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerLeaverNotice {
    pub member: OrganizationMemberId,
    /// The slice that left, or none where a whole household group did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slice: Option<MemberSlice>,
    /// A year of the member's dues at its pay of the period.
    #[serde(with = "nonnegative_decimal_i128")]
    pub year_of_dues_micros: i128,
    /// What the organization brought the member within the last year.
    #[serde(with = "nonnegative_decimal_i128")]
    pub brought_micros: i128,
}

/// One member slice as the organizer sees it (ADR348 R8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerSliceNotice {
    pub member: OrganizationMemberId,
    /// The principal of the household group the slice is of.
    pub household: [u8; 32],
    pub site_id: [u8; 32],
    pub unit_id: [u8; 32],
    /// The group's households the slice holds; each is one worker at the workplace.
    pub households: u64,
    /// The period of the meeting at which the slice joined.
    pub joined_period: u64,
}

/// Why the meeting answered an item as it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerMeetingChoiceBasis {
    /// The order named the item for struggle and the hours paid for it.
    Ordered,
    /// The order did not name the item, so it slid.
    NotOrdered,
    /// The order named the item, but the organizer's free hours ran out before it, so it slid.
    HoursShort,
}

/// The meeting's answer to one agenda item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMeetingChoiceRow {
    pub item: AgendaItemId,
    pub key: AgendaItemKey,
    /// The item's liberal-act outcome, the first cause of the choice.
    pub act_event: EventId,
    pub choice: MeetingChoice,
    pub basis: OrganizerMeetingChoiceBasis,
}

/// One household's decision on its invitation or its membership, with what it weighed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMembershipRow {
    pub household: [u8; 32],
    /// The slice that decided, where a slice of the household's group did (ADR348). A whole
    /// group's row has none and is written as it was before slices existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slice: Option<MemberSlice>,
    pub decision: MembershipDecision,
    /// The digest of the household's own decision: the root of a join's or a leave's outcome.
    pub decision_receipt: [u8; 32],
    /// The earlier event that put the weighing to the household.
    pub prompted_by: EventId,
    /// The household's pay this period net of the wage tax to come, as its labor receipts show
    /// it; a slice's share of its group's.
    #[serde(with = "nonnegative_decimal_i128")]
    pub pay_per_period_micros: i128,
    /// What the organization brought the household within the last year, as PF8 counts it.
    #[serde(with = "nonnegative_decimal_i128")]
    pub brought_micros: i128,
    /// What membership would bring it within the coming year. Like the next two, written only where a household weighs
    /// the hours it gives (R261231).
    #[serde(
        default,
        with = "nonnegative_decimal_i128",
        skip_serializing_if = "is_no_money"
    )]
    pub would_bring_micros: i128,
    /// What one hour a period from each of its households comes to at its own pay after tax.
    #[serde(
        default,
        with = "nonnegative_decimal_i128",
        skip_serializing_if = "is_no_money"
    )]
    pub hour_micros: i128,
    /// The hours a period each of its households gives, as it weighed them.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hours_given: u64,
    /// The homes of a slice that joined where it lives which leave because they went short and the program did not
    /// come (ADR190): all of them where it leaves.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub let_down: u64,
}

impl OrganizerMembershipRow {
    /// What the hours it gives come to in a period; none on overflow.
    #[must_use]
    pub fn hours_given_micros(&self) -> Option<i128> {
        self.hour_micros.checked_mul(self.hours_given.into())
    }
}

/// Why the meeting answered a detention as it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerDetentionAnswerBasis {
    /// The order named the member and the organization's money paid the support.
    Ordered,
    /// The order did not name the member, so the organization absorbed the loss.
    NotOrdered,
    /// The order named the member, but the organization's money did not cover the support.
    FundsShort,
    /// The order named the member, but the member was already free at the meeting.
    NotHeld,
    /// The order named the member, but the force that holds them allows no support (ADR347
    /// C.7).
    NoSupport,
}

/// The meeting's answer to one detention of a member (ADR344 R1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerDetentionAnswerRow {
    /// The detention as it came to the meeting, before the answer.
    pub item: DetentionAgendaItem,
    pub answer: DetentionAnswer,
    pub basis: OrganizerDetentionAnswerBasis,
}

/// One member's assigned hours of the period and the hours its household had free for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerAssignedWorkRow {
    pub member: OrganizationMemberId,
    pub assigned_hours: u64,
    pub delivered_hours: u64,
}

/// What the organization's internal life wrote in one period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMeetingReceipt {
    pub receipt_id: [u8; 32],
    pub period: u64,
    /// The digest of the order that decided the meeting: the accepted commitment, or the
    /// period's standing-work receipt when no order was accepted.
    pub decision_digest: [u8; 32],
    /// The ordinal of the sitting act in the period's events; the choices, the membership
    /// outcomes, the liberal-act outcomes and the split pressures follow it in that order.
    pub first_ordinal: u32,
    /// The answer to each due item, in key order.
    pub choices: Vec<OrganizerMeetingChoiceRow>,
    /// Organizer hours the struggle spent.
    pub hours_spent: u64,
    /// The household hours the struggle debited.
    pub time_use: Vec<OrganizerTimeUse>,
    /// The public traces the slid acts left, for City PD's case work to read.
    pub leads: Vec<DocumentableLead>,
    pub split_pressures: Vec<SplitPressure>,
    /// Each invited household's and each member's decision, invitations first.
    pub membership: Vec<OrganizerMembershipRow>,
    /// The invitations issued to the households the organization reached this period.
    pub invitations: Vec<OrganizationInvitation>,
    /// Each assigned member's hours, in member order.
    pub assigned_work: Vec<OrganizerAssignedWorkRow>,
    /// The liberal acts recognized this period; they are the next meeting's agenda.
    pub acts: Vec<LiberalAct>,
    /// The answer to each detention due at this meeting, in member order (ADR344 R1). An empty
    /// list is not written, so a receipt of a meeting with no detention keeps its bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub detentions: Vec<OrganizerDetentionAnswerRow>,
    /// The contacts the member slices made at their own workplaces, in site and unit order
    /// (ADR363 R2). An empty list is not written, so a receipt of a meeting whose members made
    /// none keeps its bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub member_contacts: Vec<OrganizerMemberContacts>,
    /// What the turn did for each member learning to be cadre, in member order (ADR503). An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub learners: Vec<OrganizerLearnerRow>,
    /// What the period was for each cadre off the job, in member order (ADR505). An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub full_time: Vec<OrganizerFullTimeRow>,
    /// The hours the order set for each member household from this meeting on (R261231). An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members_give: Vec<OrganizerMembersGive>,
    /// The hours the members had left once everybody where they work was talked with, whether they went to doors with
    /// them or kept them (R261231). None is not written.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hours_left_over: u64,
}

/// The opening book of a config with organization terms: the organizer alone, nothing open.
pub(super) fn opening_book(
    config: &OrganizerConfig,
) -> Result<Option<OrganizationBook>, OrganizerError> {
    let Some(terms) = &config.organization else {
        return Ok(None);
    };
    let roster = crate::organization_roster::opening_roster_of(config, terms.member_hours_cap)
        .map_err(|_| OrganizerError::InvalidConfig)?;
    Ok(Some(OrganizationBook {
        roster,
        slide_record: SlideRecord::new(),
        agenda: vec![],
        pending_invitations: vec![],
        detentions: vec![],
        cold: vec![],
        brought: vec![],
        contracts: vec![],
        whole_member_workplaces: vec![],
        investigated_workplaces: vec![],
        organizing_demands: vec![],
    }))
}

/// Check the Designed terms and that the config can open a roster under them.
pub(super) fn validate_terms(config: &OrganizerConfig) -> Result<(), OrganizerError> {
    let Some(terms) = &config.organization else {
        return Ok(());
    };
    if terms.member_hours_cap == 0
        || terms.member_assignment_hours == 0
        || terms.member_assignment_hours > terms.member_hours_cap
        || terms.struggle_hours_per_item == 0
        || terms.split_threshold == 0
        // Members' contact hours and the hours one household takes are written together.
        || (terms.member_contact_hours == 0) != (terms.member_contact_cost_hours == 0)
        // Only members who can give hours to contacts have them to give to the land.
        || (terms.common_land_hours > 0 && terms.member_contact_hours == 0)
        // The hours they give as the campaign opens are ones they can be asked for.
        || (terms.member_hours_most > 0
            && !(1..=terms.member_hours_most).contains(&terms.member_contact_hours))
        || terms.member_hours_most > terms.member_hours_cap
        || terms
            .care
            .is_some_and(|care| !care.is_valid() || terms.member_contact_hours == 0)
    {
        return Err(OrganizerError::InvalidConfig);
    }
    opening_book(config).map(|_| ())
}

/// Whether the book's rows are those of a period that has met (`Met`) or of a period whose
/// practice resolved and whose meeting is still to sit (`Pending`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum BookStage {
    Met,
    Pending,
}

/// Check the book's own rows against the state's period.
///
/// Between the practice resolution and the meeting of one period the state's period has
/// advanced while the book is still the opening's, so its agenda is due in the state's own
/// period and its invitations are a period old. A state is valid at either stage, never at a
/// mixture; [`validate_met_book`] holds a stored state to the later one.
pub(super) fn validate_book_shape(state: &OrganizerState) -> Result<(), OrganizerError> {
    let Some(book) = &state.organization else {
        return Ok(());
    };
    if book.agenda.len() > super::contract::MAX_ORGANIZER_ROWS
        || book.pending_invitations.len() > super::contract::MAX_ORGANIZER_ROWS
        || book.detentions.len() > super::contract::MAX_ORGANIZER_ROWS
        || book.cold.len() > super::contract::MAX_ORGANIZER_ROWS
        || book.brought.len() > super::contract::MAX_ORGANIZER_ROWS
        || book.contracts.len() > super::contract::MAX_ORGANIZER_ROWS
        || book.whole_member_workplaces.len() > super::contract::MAX_ORGANIZER_ROWS
        || book.investigated_workplaces.len() > super::contract::MAX_ORGANIZER_ROWS
        || book.organizing_demands.len() > super::contract::MAX_ORGANIZER_ROWS
        || book.roster.len() > super::contract::MAX_ORGANIZER_ROWS
    {
        return Err(OrganizerError::SizeLimit);
    }
    if book_stage(state, book, BookStage::Met).is_err() {
        book_stage(state, book, BookStage::Pending)?;
    }
    Ok(())
}

/// Hold a stored state's book to the stage after its period's meeting.
pub(super) fn validate_met_book(state: &OrganizerState) -> Result<(), OrganizerError> {
    match &state.organization {
        Some(book) => book_stage(state, book, BookStage::Met),
        None => Ok(()),
    }
}

fn book_stage(
    state: &OrganizerState,
    book: &OrganizationBook,
    expected: BookStage,
) -> Result<(), OrganizerError> {
    let (raised_period, invited_period) = match expected {
        BookStage::Met => (state.period.checked_add(1), Some(state.period)),
        BookStage::Pending => (Some(state.period), state.period.checked_sub(1)),
    };
    let mut last_key = None;
    for item in &book.agenda {
        let key = item.key();
        let on_roster = book
            .roster
            .member(key.member)
            .is_some_and(|member| member.role != MemberRole::Organizer);
        if Some(item.raised_period()) != raised_period
            || !on_roster
            || last_key.is_some_and(|last| last >= key)
        {
            return Err(OrganizerError::InvalidState);
        }
        last_key = Some(key);
    }
    let mut last_key = None;
    for invitation in &book.pending_invitations {
        let organization = book.roster.organization();
        // A group a member whole is never invited, whole or in part.
        let whole = OrganizationMemberId::derive(organization, invitation.household);
        let slice_fits = invitation.slice.is_none_or(|slice| {
            slice.is_well_formed()
                && slice.apart.is_none()
                && slice.invited_period == invitation.invited_period
        });
        if Some(invitation.invited_period) != invited_period
            || invitation.invited_period == 0
            || invitation.household == [0; 32]
            || invitation.reached_by == [0; 32]
            || !slice_fits
            || !super::through_a_program::care_is_valid(invitation)
            || book.roster.member(whole).is_some()
            || book
                .roster
                .member(invitation.member_id(organization))
                .is_some()
            || last_key.is_some_and(|last| last >= invitation.key())
        {
            return Err(OrganizerError::InvalidState);
        }
        last_key = Some(invitation.key());
    }
    // A detention comes to the meeting of the period after it began, as a liberal act does.
    let mut last_member = None;
    for item in &book.detentions {
        let held = &item.detention;
        if Some(item.meeting_period) != raised_period
            || held.from_period.checked_add(1) != Some(item.meeting_period)
            || held.organization_id != book.roster.organization()
            || held.participant_id == book.roster.organizer().id.to_bytes()
            || held.supported_at.is_some()
            || held.periods == 0
            || item.support_micros < 0
            || (!held.force_kind().allows_support() && item.support_micros != 0)
            || last_member.is_some_and(|last| last >= held.participant_id)
        {
            return Err(OrganizerError::InvalidState);
        }
        last_member = Some(held.participant_id);
    }
    // The book keeps a member's cold ties only while they are quiet in its period or the next.
    let mut last_cold = None;
    for row in &book.cold {
        let quiet = row.quiet(state.period)
            || state
                .period
                .checked_add(1)
                .is_some_and(|next| row.quiet(next));
        if !quiet
            || row.household == [0; 32]
            || row.member == book.roster.organizer().id
            || row.member != OrganizationMemberId::derive(book.roster.organization(), row.household)
            || last_cold.is_some_and(|last| last >= row.member)
        {
            return Err(OrganizerError::InvalidState);
        }
        last_cold = Some(row.member);
    }
    // The book's own period: the state's after the meeting, the one before it while pending.
    let book_period = match expected {
        BookStage::Met => Some(state.period),
        BookStage::Pending => state.period.checked_sub(1),
    }
    .ok_or(OrganizerError::InvalidState)?;
    validate_brought(book_period, book)?;
    validate_contracts(book_period, book)
}

/// The book keeps what the fund paid each member on the roster within the year that ends at its
/// period, each benefit strike pay of a period it has closed, in member, period and receipt order.
pub(super) fn validate_brought(
    book_period: u64,
    book: &OrganizationBook,
) -> Result<(), OrganizerError> {
    let mut last = None;
    for row in &book.brought {
        let benefit = &row.benefit;
        let key = (row.member, benefit.period, benefit.source_receipt);
        let within_year = benefit.period <= book_period
            && book_period - benefit.period < babylon_kernel::clock::TICKS_PER_YEAR;
        if book.roster.member(row.member).is_none()
            || !matches!(
                benefit.kind,
                BenefitKind::StrikePay | BenefitKind::CareGiven
            )
            || benefit.money_micros <= 0
            || benefit.source_receipt == [0; 32]
            || !within_year
            || last.is_some_and(|last| last >= key)
        {
            return Err(OrganizerError::InvalidState);
        }
        last = Some(key);
    }
    Ok(())
}

/// The book's won contracts each name a workplace and unit, hold from a period after the opening
/// and no later than the one after the book's, end no earlier than they begin, and rise by a
/// positive amount, in workplace, unit and period order.
fn validate_contracts(book_period: u64, book: &OrganizationBook) -> Result<(), OrganizerError> {
    let mut last = None;
    for row in &book.contracts {
        let key = (row.site_id, row.unit_id, row.from_period);
        if row.site_id == [0; 32]
            || row.unit_id == [0; 32]
            || row.from_period == 0
            || row.last_period < row.from_period
            || book_period
                .checked_add(1)
                .is_none_or(|next| row.from_period > next)
            || row.rise_micros_per_hour <= 0
            || last.is_some_and(|last| last >= key)
        {
            return Err(OrganizerError::InvalidState);
        }
        last = Some(key);
    }
    Ok(())
}

/// The workplaces of the book's whole members each name a site and unit, never the organization's
/// own workplace, in strictly increasing site and unit order; a campaign that offers no call keeps
/// none.
fn whole_member_workplaces_valid(config: &OrganizerConfig, book: &OrganizationBook) -> bool {
    let Some(own) = config.strike else {
        return book.whole_member_workplaces.is_empty();
    };
    let mut last = None;
    book.whole_member_workplaces.iter().all(|row| {
        let key = (row.site_id, row.unit_id);
        let valid = row.site_id != [0; 32]
            && row.unit_id != [0; 32]
            && *row != own
            && last.is_none_or(|last| last < key);
        last = Some(key);
        valid
    })
}

/// The workplaces the book has investigated are each a county workplace the config captured, in
/// strictly increasing site and unit order, each investigated no later than the state's period.
fn investigated_workplaces_valid(
    config: &OrganizerConfig,
    state: &OrganizerState,
    book: &OrganizationBook,
) -> bool {
    let mut last = None;
    book.investigated_workplaces.iter().all(|row| {
        let key = (row.workplace.site_id, row.workplace.unit_id);
        let valid = super::strike_workplace::county_workplace(config, row.workplace).is_some()
            && row.period <= state.period
            && last.is_none_or(|last| last < key);
        last = Some(key);
        valid
    })
}

/// The book's organizing demands each stand at a workplace it has investigated, in strictly
/// increasing site and unit order, each from a contact no later than the state's period
/// (ADR363 R1).
fn organizing_demands_valid(state: &OrganizerState, book: &OrganizationBook) -> bool {
    let mut last = None;
    book.organizing_demands.iter().all(|row| {
        let key = (row.workplace.site_id, row.workplace.unit_id);
        let valid = book
            .investigated_workplaces
            .iter()
            .any(|known| known.workplace == row.workplace)
            && row.period <= state.period
            && last.is_none_or(|last| last < key);
        last = Some(key);
        valid
    })
}

/// The meeting's record of its members' contacts (ADR363 R2): one row a workplace, in site and
/// unit order, in a campaign whose members give contact hours; each row's givers in member
/// order, each giving hours; and the households reached exactly the hours given over the hours
/// one household takes, or none where the members stood at doors.
fn member_contacts_valid(
    terms: &OrganizerOrganizationTerms,
    contacts: &[OrganizerMemberContacts],
) -> bool {
    let mut last = None;
    contacts.iter().all(|row| {
        // Hours left over from talking at a workplace are a row of their own at doors, after it (R261231).
        let key = (row.workplace.site_id, row.workplace.unit_id, row.at_doors);
        let mut last_member = None;
        let ordered = row.hours.iter().all(|given| {
            let valid = given.hours > 0
                && given.household != [0; 32]
                && last_member.is_none_or(|last| last < given.member);
            last_member = Some(given.member);
            valid
        });
        let valid = terms.member_contact_cost_hours > 0
            && row.receipt_id != [0; 32]
            && [
                row.at_doors,
                row.at_prison.is_some(),
                row.on_common_land,
                row.giving_care,
            ]
            .into_iter()
            .filter(|elsewhere| *elsewhere)
            .count()
                <= 1
            && (terms.common_land_hours > 0 || !row.on_common_land)
            && (terms.care.is_some() || !row.giving_care)
            && ordered
            && !row.hours.is_empty()
            && if row.standing {
                row.households_reached == 0 && !row.at_doors && row.hours_given().is_some()
            } else {
                row.households_reached > 0
                    && row.hours_given()
                        == row
                            .households_reached
                            .checked_mul(terms.member_contact_cost_hours)
            }
            && last.is_none_or(|last| last < key);
        last = Some(key);
        valid
    })
}

/// Check that the state keeps a book exactly when the config has terms, and that the book is
/// this organization's under these terms.
pub(super) fn validate_book_pair(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<(), OrganizerError> {
    match (&config.organization, &state.organization) {
        (None, None) => Ok(()),
        (Some(terms), Some(book)) => {
            if book.roster.organization() != config.controlled_actor_id
                || book.roster.hours_cap() != terms.member_hours_cap
                || (state.period == 0 && opening_book(config)?.as_ref() != Some(book))
                || !whole_member_workplaces_valid(config, book)
                || !investigated_workplaces_valid(config, state, book)
                || !organizing_demands_valid(state, book)
            {
                return Err(OrganizerError::InvalidState);
            }
            Ok(())
        }
        _ => Err(OrganizerError::InvalidState),
    }
}

/// The refusal of an order's meeting part: too many items, a campaign with no book, or an item
/// that is not on the next meeting's agenda.
pub(super) fn order_refusal(
    config: &OrganizerConfig,
    state: &OrganizerState,
    order: &OrganizerMeetingOrder,
) -> Option<OrganizerRefusal> {
    if order.is_empty() {
        return None;
    }
    let known: BTreeSet<AgendaItemId> = state
        .organization
        .iter()
        .flat_map(|book| &book.agenda)
        .map(|item| AgendaItemId::of(&item.key()))
        .collect();
    let detained: BTreeSet<[u8; 32]> = state
        .organization
        .iter()
        .flat_map(|book| &book.detentions)
        .map(|item| item.detention.participant_id)
        .collect();
    (order.struggle.len() > ORGANIZER_MEETING_ORDER_MAX_ITEMS
        || order.struggle.iter().any(|id| !known.contains(id))
        || order.support.len() > ORGANIZER_MEETING_ORDER_MAX_ITEMS
        || order
            .support
            .iter()
            .any(|member| !detained.contains(&member.to_bytes()))
        || order.full_time.len() > ORGANIZER_MEETING_ORDER_MAX_ITEMS
        || order.back_to_work.len() > ORGANIZER_MEETING_ORDER_MAX_ITEMS)
        .then_some(OrganizerRefusal::InvalidCommand)
        .or_else(|| super::cadre::order_refusal(state, order))
        .or_else(|| super::full_time::order_refusal(state, order))
        .or_else(|| super::members_hours::order_refusal(config, order))
}

/// What the organizer sees of the next meeting, where the campaign keeps a book.
pub(super) fn notice(
    config: &OrganizerConfig,
    state: &OrganizerState,
    journal: &OrganizerPeriodJournal,
) -> Result<Option<OrganizerMeetingNotice>, OrganizerError> {
    let (Some(terms), Some(book)) = (&config.organization, &state.organization) else {
        return Ok(None);
    };
    Ok(Some(OrganizerMeetingNotice {
        items: book
            .agenda
            .iter()
            .map(|item| {
                let key = item.key();
                OrganizerMeetingNoticeItem {
                    id: AgendaItemId::of(&key),
                    member: key.member,
                    kind: key.kind,
                }
            })
            .collect(),
        struggle_hours_per_item: terms.struggle_hours_per_item,
        hours_available: book.roster.organizer().available_hours,
        slides: book
            .roster
            .members()
            .map(|member| OrganizerMemberSlides {
                member: member.id,
                slides: book.slide_record.slides(member.id),
            })
            .filter(|row| row.slides > 0)
            .collect(),
        split_threshold: terms.split_threshold,
        member_count: u32::try_from(book.roster.len()).map_err(|_| OrganizerError::Arithmetic)?,
        detentions: detention_notices(state, book, journal)?,
        cold: book
            .cold
            .iter()
            .map(|row| {
                Ok(OrganizerColdContactsNotice {
                    member: row.member,
                    household: row.household,
                    from_period: row.from_period,
                    thaw_period: row
                        .from_period
                        .checked_add(COLD_CONTACT_PERIODS)
                        .ok_or(OrganizerError::Arithmetic)?,
                })
            })
            .collect::<Result<_, OrganizerError>>()?,
        slices: book
            .roster
            .members()
            .filter_map(|member| {
                member.slice.map(|slice| OrganizerSliceNotice {
                    member: member.id,
                    household: member.household,
                    site_id: slice.site_id,
                    unit_id: slice.unit_id,
                    households: slice.households,
                    joined_period: member.joined_period,
                })
            })
            .collect(),
        left: leaver_notices(config, state, book, journal)?,
        cadre: book
            .roster
            .members()
            .filter(|member| member.role == MemberRole::Cadre)
            .map(|member| OrganizerCadreNotice {
                member: member.id,
                since: member.cadre_since,
            })
            .collect(),
        learners: super::cadre::learner_notices(
            book,
            journal
                .latest()
                .filter(|entries| entries.period == state.period),
        ),
        full_time: super::full_time::notices(
            &book.roster,
            journal
                .latest()
                .filter(|entries| entries.period == state.period),
        ),
        can_go_full_time: book
            .roster
            .members()
            .map(|member| member.id)
            .filter(|member| super::can_go_full_time(&book.roster, *member))
            .collect(),
        can_learn: book
            .roster
            .members()
            .map(|member| member.id)
            .filter(|member| super::can_name_learner(&book.roster, *member))
            .collect(),
    }))
}

/// Who left at the meeting of the state's period, as its receipt has it.
fn leaver_notices(
    config: &OrganizerConfig,
    state: &OrganizerState,
    book: &OrganizationBook,
    journal: &OrganizerPeriodJournal,
) -> Result<Vec<OrganizerLeaverNotice>, OrganizerError> {
    let dues = OrganizationDues::try_new(config.dues.map_or(0, |dues| dues.share_bps))
        .map_err(|_| OrganizerError::InvalidConfig)?;
    journal
        .latest()
        .filter(|entries| entries.period == state.period)
        .and_then(|entries| entries.meeting.as_ref())
        .into_iter()
        .flat_map(|receipt| &receipt.membership)
        .filter(|row| row.decision == MembershipDecision::Leave || row.let_down > 0)
        .map(|row| {
            // Of homes that were let down only those that go are named (ADR190).
            let gone = row.slice.map(|slice| MemberSlice {
                households: if row.let_down > 0 {
                    row.let_down
                } else {
                    slice.households
                },
                ..slice
            });
            Ok(OrganizerLeaverNotice {
                member: OrganizationMemberId::of(
                    book.roster.organization(),
                    row.household,
                    row.slice.as_ref(),
                ),
                slice: gone,
                year_of_dues_micros: dues
                    .year_owed_by(&HouseholdStanding {
                        household: row.household,
                        pay_per_period_micros: row.pay_per_period_micros,
                        hours_given_micros: row
                            .hours_given_micros()
                            .ok_or(OrganizerError::Arithmetic)?,
                        struck_work_taken: None,
                    })
                    .map_err(|_| OrganizerError::Arithmetic)?,
                brought_micros: row.brought_micros,
            })
        })
        .collect()
}

/// Each detention a meeting has answered, as the answer left it, with the item it answered.
fn answered_detentions(
    journal: &OrganizerPeriodJournal,
) -> impl Iterator<
    Item = (
        &OrganizerDetentionAnswerRow,
        Result<Detention, OrganizerError>,
    ),
> {
    journal
        .periods
        .iter()
        .filter_map(|entries| entries.meeting.as_ref())
        .flat_map(|receipt| &receipt.detentions)
        .map(|row| {
            let after = row
                .item
                .answer(row.answer)
                .map(|(after, _)| after)
                .map_err(|_| OrganizerError::InvalidState);
            (row, after)
        })
}

fn detention_notice(
    item: &DetentionAgendaItem,
    standing: &Detention,
    answer: Option<DetentionAnswer>,
    period: u64,
) -> Result<OrganizerDetentionNotice, OrganizerError> {
    Ok(OrganizerDetentionNotice {
        member: OrganizationMemberId::from_bytes(standing.participant_id),
        from_period: standing.from_period,
        periods: standing.periods,
        release_period: standing
            .release_period()
            .map_err(|_| OrganizerError::Arithmetic)?,
        held: standing
            .holds(period)
            .map_err(|_| OrganizerError::Arithmetic)?,
        meeting_period: item.meeting_period,
        support_micros: item.support_micros,
        answer,
        force: standing.force,
        no_support: DetentionSupportBar::of(standing.force_kind()),
    })
}

/// The detentions the organizer sees: those the next meeting answers, and those a meeting has
/// answered that still hold in the state's period, in member order.
fn detention_notices(
    state: &OrganizerState,
    book: &OrganizationBook,
    journal: &OrganizerPeriodJournal,
) -> Result<Vec<OrganizerDetentionNotice>, OrganizerError> {
    let mut notices = book
        .detentions
        .iter()
        .map(|item| detention_notice(item, &item.detention, None, state.period))
        .collect::<Result<Vec<_>, _>>()?;
    for (row, after) in answered_detentions(journal) {
        let notice = detention_notice(&row.item, &after?, Some(row.answer), state.period)?;
        if notice.held {
            notices.push(notice);
        }
    }
    notices.sort_by_key(|notice| (notice.member, notice.from_period));
    Ok(notices)
}

/// The nodes of the State's tree the organization's own record shows the forces have used on
/// it, in the tree's order: a detention of a member is the act its force's node opens,
/// detain-known-organizers for City PD (ADR344 R1), the fusion center for the state force and
/// federal charges for the federal force (ADR347 C.8). Each node is dated from the first
/// detention its force made.
///
/// The record is the book's detentions and cold ties and every meeting's answers. A cold tie
/// does not say which force left it: it is read with the detention of the same member and
/// start that the book or a meeting's answer holds, and a tie that stands alone is City PD's.
pub(super) fn state_nodes_used(
    state: &OrganizerState,
    journal: &OrganizerPeriodJournal,
) -> Result<Vec<OrganizerStateNodeUse>, OrganizerError> {
    let book = state.organization.as_ref();
    let detentions: Vec<Detention> = book
        .into_iter()
        .flat_map(|book| &book.detentions)
        .map(|item| item.detention)
        .chain(answered_detentions(journal).map(|(row, _)| row.item.detention))
        .collect();
    let cold = book.into_iter().flat_map(|book| &book.cold).map(|row| {
        let force = detentions
            .iter()
            .find(|held| {
                held.participant_id == row.member.to_bytes() && held.from_period == row.from_period
            })
            .map_or(ForceKind::CityPd, Detention::force_kind);
        (force, row.from_period)
    });
    // Force order is the order of the nodes in the tree: nodes 2, 5 and 6.
    let mut first = BTreeMap::<ForceKind, u64>::new();
    for (force, from_period) in detentions
        .iter()
        .map(|held| (held.force_kind(), held.from_period))
        .chain(cold)
    {
        first
            .entry(force)
            .and_modify(|period| *period = (*period).min(from_period))
            .or_insert(from_period);
    }
    first
        .into_iter()
        .map(|(force, first_period)| {
            Ok(OrganizerStateNodeUse {
                node: TreeNodeId::new(force.detention_node())
                    .map_err(|_| OrganizerError::InvalidState)?,
                first_period,
            })
        })
        .collect()
}

/// Check a meeting receipt's detention answers: one per held member in member order, each
/// either paid as ordered or absorbed for a stated reason.
fn validate_detention_answers(
    config: &OrganizerConfig,
    period: u64,
    rows: &[OrganizerDetentionAnswerRow],
) -> Result<(), OrganizerError> {
    let mut last_member = None;
    for row in rows {
        let held = &row.item.detention;
        let paid = matches!(
            (row.answer, row.basis),
            (
                DetentionAnswer::PaySupport,
                OrganizerDetentionAnswerBasis::Ordered
            )
        );
        let absorbed = row.answer == DetentionAnswer::Absorb
            && row.basis != OrganizerDetentionAnswerBasis::Ordered;
        if !(paid || absorbed)
            || (!held.force_kind().allows_support() && (paid || row.item.support_micros != 0))
            || row.item.meeting_period != period
            || held.organization_id != config.controlled_actor_id
            || held.supported_at.is_some()
            || row.item.support_micros < 0
            || last_member.is_some_and(|last| last >= held.participant_id)
        {
            return Err(OrganizerError::InvalidState);
        }
        last_member = Some(held.participant_id);
    }
    Ok(())
}

/// Check one period's meeting receipt against the config's terms.
pub(super) fn validate_meeting_receipt(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
) -> Result<(), OrganizerError> {
    let Some(receipt) = &entries.meeting else {
        return Ok(());
    };
    let terms = config
        .organization
        .as_ref()
        .ok_or(OrganizerError::InvalidState)?;
    if receipt.choices.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt.membership.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt.invitations.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt.assigned_work.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt.acts.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt.detentions.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt.learners.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt.full_time.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt.member_contacts.len() > super::contract::MAX_ORGANIZER_ROWS
        || receipt
            .member_contacts
            .iter()
            .any(|row| row.hours.len() > super::contract::MAX_ORGANIZER_ROWS)
    {
        return Err(OrganizerError::SizeLimit);
    }
    if !super::members_hours::receipt_is_valid(terms, receipt)
        || !member_contacts_valid(terms, &receipt.member_contacts)
        || !super::cadre::rows_valid(entries.period, &receipt.learners)
        || !super::full_time::rows_valid(&receipt.full_time)
    {
        return Err(OrganizerError::InvalidState);
    }
    validate_detention_answers(config, entries.period, &receipt.detentions)?;
    let struggles = receipt
        .choices
        .iter()
        .filter(|row| row.choice == MeetingChoice::Struggle)
        .count();
    let struggle_hours = u64::try_from(struggles)
        .ok()
        .and_then(|count| count.checked_mul(terms.struggle_hours_per_item))
        .ok_or(OrganizerError::Arithmetic)?;
    let debited = receipt.time_use.iter().try_fold(0_u64, |sum, row| {
        sum.checked_add(row.hours).ok_or(OrganizerError::Arithmetic)
    })?;
    let mut last_key = None;
    for row in &receipt.choices {
        let ordered = matches!(
            (row.choice, row.basis),
            (
                MeetingChoice::Struggle,
                OrganizerMeetingChoiceBasis::Ordered
            ) | (
                MeetingChoice::LetSlide,
                OrganizerMeetingChoiceBasis::NotOrdered | OrganizerMeetingChoiceBasis::HoursShort
            )
        );
        if !ordered
            || row.item != AgendaItemId::of(&row.key)
            || last_key.is_some_and(|last| last >= row.key)
        {
            return Err(OrganizerError::InvalidState);
        }
        last_key = Some(row.key);
    }
    if receipt.period != entries.period
        || receipt.receipt_id == [0; 32]
        || receipt.decision_digest == [0; 32]
        || receipt.hours_spent != struggle_hours
        || debited != receipt.hours_spent
        || receipt.time_use.len() > 1
        || receipt.time_use.iter().any(|row| {
            row.hours == 0 || row.contributor_id == 0 || row.actor_id != config.controlled_actor_id
        })
        || receipt
            .acts
            .iter()
            .any(|act| act.period() != entries.period)
        || receipt.invitations.iter().any(|row| {
            row.invited_period != entries.period
                || row.household == [0; 32]
                || row.reached_by == [0; 32]
                || row.slice.is_some_and(|slice| {
                    !slice.is_well_formed() || slice.invited_period != entries.period
                })
        })
        || receipt.membership.iter().any(|row| {
            row.household == [0; 32]
                || row.decision_receipt == [0; 32]
                || row.slice.is_some_and(|slice| !slice.is_well_formed())
        })
        || receipt
            .assigned_work
            .iter()
            .any(|row| row.assigned_hours != terms.member_assignment_hours)
    {
        return Err(OrganizerError::InvalidState);
    }
    Ok(())
}
