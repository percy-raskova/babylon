//! Leaf implementation for the parent module; public paths stay on the parent.

use super::OrganizerKnownAidPartner;
use super::OrganizerPartnerFacts;
use super::OrganizerReportBasis;
use super::StrikeLine;
use super::{
    OrganizerAidBinding, OrganizerAidOption, OrganizerAidResolutionReceipt, OrganizerAidSupport,
    OrganizerCadreJob, OrganizerCollectionFact, OrganizerCollectionMandate,
    OrganizerCollectionResolution, OrganizerPendingAidPractice,
};
use super::{
    OrganizerHearingConfig, OrganizerHearingNotice, OrganizerHearingOffer, OrganizerHearingReceipt,
    OrganizerHearingReview,
};

use super::collection;
use super::{AgitationBook, OrganizerAgitationNotice, OrganizerAgitationTerms, ReadinessRow};
use super::{
    DoctrineBook, OrganizerDoctrineNotice, OrganizerDoctrinePayment, OrganizerDoctrineReceipt,
    OrganizerDoctrineStudy, OrganizerDoctrineTerms,
};
use super::{FactionBook, FactionRecord, OrganizerFactionNotice, OrganizerFactionTerms};
use super::{
    OrganizationBook, OrganizationContract, OrganizerMeetingNotice, OrganizerMeetingOrder,
    OrganizerMeetingReceipt, OrganizerMemberContacts, OrganizerOrganizationTerms,
    OrganizerOrganizingDemand, OrganizerStateNodeUse,
};
use super::{
    OrganizerBill, OrganizerCampaignPayment, OrganizerElectionBook, OrganizerElectionTerms,
    OrganizerMemberHours, OrganizerMotion, OrganizerProgramme, OrganizerStrikeHelp,
};
use super::{
    OrganizerCountyLandlord, OrganizerCountyLender, OrganizerDoorTerms, OrganizerLandlord,
    OrganizerLender, OrganizerStreet, OrganizerTenantAct, OrganizerWithoutHomes,
};
use super::{OrganizerMembersGive, OrganizerMembersHours};
use super::{OrganizerPrisonNotice, OrganizerPrisonTerms, OrganizerPrisonWork};
use crate::county_review::{ContactPreview, PositionKey};
use crate::{EngagementBook, EngagementOutcome, OrganizerEngagementRecord};
use crate::{OrganizationMemberId, Road};

use serde::{Deserialize, Serialize};
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// Current organizer representation. Older representations are unsupported.
pub const ORGANIZER_SCHEMA_VERSION: u16 = 12;

/// Whole organizer-hours are Designed participant time commitments, not jobs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerContribution {
    pub actor_id: u64,
    pub hours: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerParticipant {
    pub contributor_id: u64,
    pub label: String,
    pub available_hours: u64,
    pub commitments: Vec<OrganizerContribution>,
    pub concern: String,
    pub objection: String,
    pub review_condition: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerPartnerPolicy {
    Participate,
    Refuse,
    NoResponse,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerPartner {
    pub actor_id: u64,
    pub authority_id: [u8; 16],
    pub label: String,
    pub policy: OrganizerPartnerPolicy,
    pub permits_work_report: bool,
    pub permits_maintenance_report: bool,
}

/// Captured identity only; the material host validates household existence and units.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerHouseholdBinding {
    pub contributor_id: u64,
    pub principal_id: [u8; 32],
}

/// Required captured source of time; no implicit fixed supply for household work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OrganizerTimeBindingMode {
    FixedTimeControl,
    Household {
        bindings: Vec<OrganizerHouseholdBinding>,
    },
}

/// Captured scenario content. All quantities and political actors are Designed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerConfig {
    pub schema_version: u16,
    pub campaign_id: [u8; 16],
    pub controlled_actor_id: u64,
    pub input_authority_id: [u8; 16],
    pub organization_label: String,
    pub workplace_id: u64,
    pub workplace_process_id: [u8; 32],
    pub workplace_label: String,
    pub workplace_partner: OrganizerPartner,
    pub neighborhood_partner: OrganizerPartner,
    pub participants: Vec<OrganizerParticipant>,
    pub time_binding: OrganizerTimeBindingMode,
    #[serde(deserialize_with = "collection::required_terms")]
    pub collection: Option<OrganizerCollectionMandate>,
    pub aid_bindings: Vec<OrganizerAidBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hearing: Option<OrganizerHearingConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<OrganizerReviewConfig>,
    /// Where the organization may call a stoppage (PF10). Present only in a campaign that weighs the pay fight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strike: Option<OrganizerStrikeTerms>,
    /// The Designed terms of the organization's internal life (PER-401). Present only in a campaign that keeps
    /// a member roster and holds the monthly meeting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organization: Option<OrganizerOrganizationTerms>,
    /// The Designed terms of agitation (PER-56). Present only in a campaign whose organizer may agitate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agitation: Option<OrganizerAgitationTerms>,
    /// The dues the organization's member households pay it (PF3). Present only in a campaign whose members pay
    /// dues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dues: Option<OrganizerDuesTerms>,
    /// Present only in a campaign whose organization plays the doctrine tree (PER-403).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doctrine: Option<OrganizerDoctrineTerms>,
    /// The county's election terms (ADR364): present only in a campaign whose county holds
    /// elections the organization may run in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub election: Option<OrganizerElectionTerms>,
    /// The jails and prisons the members' hours may go to (ADR452): present only in a campaign whose world holds
    /// any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prisons: Option<OrganizerPrisonTerms>,
    /// The workplaces of the organization's county besides its own where it may organize and investigate,
    /// captured when the campaign opens, in site and unit order (ADR360 R2). An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub county_workplaces: Vec<OrganizerCountyWorkplace>,
    /// The landlords of the organization's county whose tenants it may meet, captured when the campaign opens, in
    /// identity order (ADR430). An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub county_landlords: Vec<OrganizerCountyLandlord>,
    /// The faction that acts on the county's people for a program of its own (ADR481). Present only in a campaign
    /// whose county holds one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction: Option<OrganizerFactionTerms>,
    /// The lenders the county's owners owe their home loans to (ADR431). Not written where there are none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub county_lender: Option<OrganizerCountyLender>,
    /// What it takes to hold a door in the county (ADR431). Not written where it has no landlords.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub county_doors: Option<OrganizerDoorTerms>,
    pub inquiry_hours: u64,
    pub contact_hours: u64,
    pub partner_response_hours: u64,
    pub initial_agreement_through_period: u64,
    pub contact_renewal_periods: u64,
    pub content_digest: [u8; 32],
    pub initial_observations: Vec<OrganizerObservation>,
}

/// The county review the organizer may reach one household for: the county, the first period a
/// session runs, and the digest of the county's configuration the session rules are bound to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerReviewConfig {
    pub county_geoid: String,
    pub first_session_period: u64,
    pub county_config_digest: [u8; 32],
}

/// The workplace where the organization has members and may call a stoppage (PF10, ADR237): the site of the
/// controlled actor's own work and its unit of hours, captured when the campaign opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStrikeTerms {
    pub site_id: [u8; 32],
    pub unit_id: [u8; 32],
}

/// A workplace of the organization's county where it may organize (ADR360 R2): the site and unit, and the
/// label the economy's opening gives the site. Geography is fixed, so the campaign captures it when it opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCountyWorkplace {
    pub workplace: OrganizerStrikeTerms,
    pub label: String,
}

/// A workplace the organization has investigated (ADR360 R7), and the last period it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerInvestigatedWorkplace {
    pub workplace: OrganizerStrikeTerms,
    pub period: u64,
}

/// An employer's cut of pay at a workplace of the organization's county at the close (ADR323, PF4): the rate of an
/// hour in the period that closed and from the next one, who it is paid to, and the rate the campaign opened with.
/// A cut is public record, so the view carries it wherever in the county it falls (the events design, E4). The
/// practice contract holds no money; the world that moves pay discloses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerPayCut {
    pub workplace: OrganizerStrikeTerms,
    /// The rate of an hour in the period that closed, in micros.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub old_rate_micros_per_hour: i128,
    /// The rate of an hour from the next period, in micros.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub new_rate_micros_per_hour: i128,
    /// The rate of an hour there as the campaign opened, in micros.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub opening_rate_micros_per_hour: i128,
    /// The people at work there for that wage as the next period opens.
    pub workers: u64,
}

/// The cuts of pay at one close (ADR323, PF4), as the news of the period reads them: each one in the
/// organization's county, and the rest of the country counted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerPayCuts {
    /// The cuts at the workplaces of the organization's county, its own among them, in site and unit order.
    pub county: Vec<OrganizerPayCut>,
    /// The other workplaces of the counties that cut pay.
    pub elsewhere_workplaces: u64,
    /// The people at work at those for a wage as the next period opens.
    pub elsewhere_workers: u64,
}

/// The dues of the organization's member households (PF3; the Director's ruling of 2026-12-10): each pays the
/// organization's account this share of its pay of each period, in basis points, 1 to `10_000`. Designed: the
/// campaign's capture writes the share. The contract holds no money and moves none; the world that weighs the pay
/// fight orders the payments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerDuesTerms {
    pub share_bps: u16,
}

/// Designed (PF10, call 11; the Director's ruling of 2026-12-09): the most steps of pay the organization may ask
/// with one call. Eight steps are 20% at the national 250 basis points a step. A union asks for one.
pub const ORGANIZER_MAX_ASKED_STEPS: u16 = 8;

/// The organization's own record of a call standing at a workplace (PF10): what is asked, in steps of pay, the
/// period the call was put, the workplace, none for the organization's own (ADR349), and the line it was put
/// under, none where the organization held no line that opens the strike (the Director's ruling of 2026-12-17
/// on trade-union strikes: the line held when the call was put). The call itself carries no figure (ADR234).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStrikeCall {
    pub asked_steps: u16,
    pub called_period: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workplace: Option<OrganizerStrikeTerms>,
    /// Left off the wire when none, so a call saved before the line keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<StrikeLine>,
}

/// What the organization's own households are paid at its workplace as a period opens (PF3, PF10): the rate of an
/// hour there and their people's hours there in the period. A step of pay is a share of the rate, so what a call
/// asks is money on these hours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStrikePay {
    pub rate_micros_per_hour: u64,
    pub member_hours: u64,
}

/// What the organizer sees of the call at its workplace: the campaign offers one, and the call standing, if any.
/// The practice contract holds no money, so `pay` is absent until the world that weighs the fight discloses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStrikeNotice {
    pub call: Option<OrganizerStrikeCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pay: Option<OrganizerStrikePay>,
    /// The fund behind the call: present where the campaign's members pay dues or the world discloses the
    /// fund's money.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fund: Option<OrganizerStrikeFund>,
}

/// What the organizer sees of the strike fund (PF3): the account the organization's collections and its
/// members' dues fill and strike pay is paid from. The practice contract holds no money, so `flows` is absent
/// until the world that weighs the fight discloses it, and `closed` until the world reads the receipts of the
/// period that closed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStrikeFund {
    /// The share of its pay each member household pays in dues, in basis points. Absent where the campaign
    /// takes no dues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dues_share_bps: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flows: Option<OrganizerStrikeFundFlows>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<OrganizerStrikeFundClosed>,
}

/// The forecast of a call put now at one workplace (ADR349 R5), read by the weighings' own code under the
/// premises the record states: each group's cash, hours on the rolls and rate held as the period opens; the ask on
/// the mean hours the workplace's waged people worked over its last thirteen periods with no hours withheld there
/// (ADR349 R11), and no forecast where it has none; a period with
/// every waged hour there withheld loses the workplace its usual profit and the wear of its machines (ADR406), or,
/// where owners or unpaid family work there too and keep working, the part of both that the waged hours make by
/// hours on the rolls (ADR363 R3.3); one with only some withheld is struck, its cost shown both where it costs what a full stoppage does and
/// where it makes the usual profit; the fund keeps its cash as the period opens and takes nothing more; one year
/// ahead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStrikeForecast {
    /// The workplace and its unit of hours.
    pub workplace: OrganizerStrikeTerms,
    /// The rate of an hour there, in micros.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub rate_micros_per_hour: i128,
    /// The hours its waged people have on the rolls in a period.
    pub hours: u64,
    /// W: the strikers' pay a period, those hours at their rates, in micros.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub strikers_pay_micros: i128,
    /// L: what a period with every waged hour there withheld costs its employer on PF7's count (its usual
    /// profit and its machines' wear, ADR406; where owners or unpaid family work there too, the waged part of them,
    /// as the struck close counts it, ADR363 R3.3), in micros.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub lost_profit_micros: i128,
    /// The part of L that is the workplace's usual profit, in micros; the rest is its idle machines' wear.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub lost_usual_profit_micros: i128,
    /// The finished goods the workplace holds as the period opens, in basis points of what it sent in the period
    /// that closed (ADR406 R3): it sells from them while its people are out, and L starts as they run out. Absent
    /// where it makes nothing that can be held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_goods_bps: Option<u64>,
    /// The unstruck periods L is the mean of, at most a year's.
    pub unstruck_periods: u32,
    /// What stoppages there have cost the employer within the year already, in micros.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub employer_count_micros: i128,
    /// The forecast of each ask, from one step to the most a call may ask.
    pub asks: Vec<OrganizerStrikeAskForecast>,
}

/// The forecast of one ask at a workplace (ADR349 R5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStrikeAskForecast {
    /// The steps of pay asked.
    pub asked_steps: u16,
    /// A year of what is asked on the mean hours the workplace worked over its last thirteen periods with no hours
    /// withheld there (ADR349 R11), in micros.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub year_of_ask_micros: i128,
    /// The periods of full stoppage after which the employer gives way; none where a year of them would not
    /// make it.
    pub periods_needed: Option<u32>,
    /// The periods of the year with any hours withheld there, PF7's struck periods, with no strike pay.
    pub struck_without_fund: u32,
    /// The same with the fund's cash as the period opens.
    pub struck_with_fund: u32,
    /// Each household group, member share or rest of a group that decides there, and how long it stays out.
    pub deciders: Vec<OrganizerStrikeDeciderForecast>,
    /// Each period of the year with the fund behind the call: the hours withheld and the employer's count.
    pub periods: Vec<OrganizerStrikePeriodForecast>,
    /// The period of the call at whose close the employer gives way with the fund; none where it does not within the
    /// year.
    pub wins_after: Option<u32>,
}

/// One decider at a workplace under one ask (ADR349 R5, PF5): a household group deciding whole, a member share of
/// one, or the rest of a group beside its share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStrikeDeciderForecast {
    /// The household group (`FinalDemandPrincipalId` bytes).
    pub household: [u8; 32],
    /// The households of the member share that decides; absent for a group deciding whole, or for the rest of a
    /// group beside its share.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members: Option<u64>,
    /// Its hours on the rolls there a period.
    pub hours: u64,
    /// The periods of the year it stays out with no strike pay.
    pub out_without_fund: u32,
    /// The periods of the year it stays out with the fund's cash as the period opens.
    pub out_with_fund: u32,
}

/// One period of a call run with the fund behind it (ADR349 R5): the hours withheld, and the employer's count at
/// its close.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStrikePeriodForecast {
    /// The hours withheld at the workplace in the period.
    pub withheld_hours: u64,
    /// What stoppages there have cost the employer within the year at its close, in micros: each struck period costs
    /// what the hours withheld in it stop.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub count_micros: i128,
}

/// What the strike fund took and paid in the period that closed (PF3), from that period's committed receipts:
/// the dues its member households paid out of their wages and the strike pay it paid them. The register keeps
/// no receipt of a closed period, so the world discloses these only where it holds the period's receipts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStrikeFundClosed {
    /// The period the receipts are of: the period that closed.
    pub period: u64,
    /// The member households whose dues took money in the period.
    pub dues_households: u32,
    /// The dues taken in the period, in micros.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub dues_micros: i128,
    /// The member households paid strike pay in the period.
    pub strike_pay_households: u32,
    /// The strike pay paid in the period, in micros.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub strike_pay_micros: i128,
}

/// The strike fund's money as a period opens (PF3): what it holds, and what the last close's weighings ordered
/// for the period. Dues are a share of wages yet to be paid, so the orders name the households that pay and
/// no amount; strike pay is ordered in money.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStrikeFundFlows {
    /// The period the orders are for: the period that opens.
    pub period: u64,
    /// The fund's cash as the period opens, in micros.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub cash_micros: i128,
    /// The member households ordered to pay dues in the period.
    pub dues_households: u32,
    /// The member households ordered strike pay in the period.
    pub strike_pay_households: u32,
    /// The strike pay ordered for the period, in micros.
    #[serde(with = "super::nonnegative_decimal_i128")]
    pub strike_pay_micros: i128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerInquiry {
    WorkLost,
    MaintenanceReceived,
    /// Investigate a workplace of the organization's county that is not its own (ADR360 R7): the organizer
    /// alone, on the inquiry hours, learns what a call there would cost the employer and the strikers, and the
    /// book keeps the workplace as investigated.
    Workplace(OrganizerStrikeTerms),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerChoice {
    Inquiry(OrganizerInquiry),
    Collect,
    LocalAid,
    RemoteAid,
    Reinforce,
    Hold,
    PauseStanding,
    ResumeStanding,
    InviteToHearing(OrganizerHearingOffer),
    /// Reach one household in the named position before the county's next review session.
    ReviewContact(PositionKey),
    /// Call a stoppage at a workplace where the organization has members and write what is asked, in steps
    /// of pay (PF10, ADR349). `workplace` is none for the organization's own workplace, and names another
    /// workplace where its roster holds a member slice or a whole member group is paid a wage (R10).
    CallStrike {
        asked_steps: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        workplace: Option<OrganizerStrikeTerms>,
    },
    /// Withdraw the call standing at the workplace (PF10).
    WithdrawStrike,
    /// Organize at a workplace of the organization's county that is not its own (ADR360): the organizer alone,
    /// on the contact hours, makes a contact there whose reach invites slices of the household groups paid a wage
    /// there (ADR348 R3).
    OrganizeAt {
        workplace: OrganizerStrikeTerms,
    },
    /// Agitate at the hex `site`, an H3 cell index, among the class the campaign addresses (PER-56).
    Agitate {
        site: u64,
    },
    /// Declare the doctrine node `node` names by its 32-byte identity, the one its adoption act carries
    /// (PER-403).
    DeclareDoctrine {
        node: [u8; 32],
    },
    /// Declare a campaign for the next election of the county's body whose filing is open, and the
    /// bills it pledges (ADR364 R8; elections and government design B.6).
    DeclareCampaign {
        programme: OrganizerProgramme,
    },
    /// File `member` of the roster for `seat` of the county's body on `road`: in a party's primary
    /// by the filing period, paying the filing fee from the organization's own account (MCL
    /// 46.411), or without party affiliation by the qualifying period, with a qualifying petition
    /// and no fee (MCL 168.590, 168.590c; ADR364 R17).
    FileCandidacy {
        seat: u16,
        member: OrganizationMemberId,
        road: Road,
    },
    /// Canvass at the doors of the hex `site`, an H3 cell index: the neighbourhood's.
    Canvass {
        site: u64,
    },
    /// Send the members' contact hours to doors in the home district, to common land, to a strike, or back to their
    /// workplaces: a standing order.
    SendMembers {
        to: OrganizerMemberHours,
    },
    /// Send the members' contact hours to a jail or a prison, or bring them back with none (ADR452): a standing
    /// order.
    SendToPrison {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        work: Option<OrganizerPrisonWork>,
    },
    /// Move a bill from a seat the organization holds.
    MoveBill {
        bill: OrganizerBill,
    },
    /// Meet the tenants of a landlord of the county, the organizer alone, on the contact hours: homes join the
    /// tenants' committee (ADR430).
    MeetTenants {
        landlord: u64,
    },
    /// Call a rent strike: the committee at that landlord withholds its rent together (ADR430).
    CallRentStrike {
        landlord: u64,
    },
    /// End the rent strike at that landlord: the rent put aside is paid over (ADR430).
    EndRentStrike {
        landlord: u64,
    },
    /// Meet the owners who are behind on their home loans, the organizer alone, on the contact hours: homes join
    /// the owners' committee (ADR431).
    MeetOwners {
        lender: u64,
    },
    /// Stand at the doors the court's officers come to next, a landlord's or the lenders', with the members' contact
    /// hours: each removal the officers are outnumbered at is called off (ADR431).
    StandAtDoors {
        at: u64,
    },
    /// Take in households that sleep outside or in a shelter, with the hours the members have for contacts: they
    /// stay with members until they find a home of their own (ADR432).
    TakeIn,
    /// Fight an engagement at the hex `site` with a hand sealed from the movement's deck (Contact,
    /// the combat card duel; the Director's ruling of 2026-12-17).
    Engage(OrganizerEngagement),
}

/// The engagement an organizer commits: where, the hand it loaded out and sealed, and how it plays.
///
/// The hand names cards of the movement's deck by position, the deck as the period opens in card-identity
/// order; `deck` is that deck's digest, so a hand sealed against one deck cannot be played against another.
/// The plays are the movement's acts in order, each a hand position or [`crate::ENGAGEMENT_PASS`]; with
/// `auto`, the engine plays the hand by its own rule and `plays` is empty (every byte
/// [`crate::ENGAGEMENT_UNUSED`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerEngagement {
    /// The H3 cell index of the hex the engagement is fought at.
    pub site: u64,
    /// The digest of the movement's deck the hand was sealed from.
    pub deck: [u8; 32],
    /// Deck positions of the sealed hand; unused slots are [`crate::ENGAGEMENT_UNUSED`].
    pub hand: [u8; crate::ENGAGEMENT_HAND_MAX],
    /// The movement's acts; unused slots are [`crate::ENGAGEMENT_UNUSED`].
    pub plays: [u8; crate::ENGAGEMENT_PLAY_MAX],
    /// Whether the fight is handed to the engine.
    pub auto: bool,
    /// Whether the organization goes to the county's faction, and not to the State (ADR507).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seeks_faction: bool,
}

/// Exact selected material request, authenticated with its practice kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OrganizerAllocation {
    None,
    Aid {
        food_quantity: u64,
        #[serde(with = "super::nonnegative_decimal_i128")]
        cash_micros: i128,
    },
    Collection {
        #[serde(with = "super::nonnegative_decimal_i128")]
        target_cash_micros: i128,
    },
}

impl OrganizerAllocation {
    pub(super) fn matches_choice(self, choice: OrganizerChoice) -> bool {
        match (choice, self) {
            (OrganizerChoice::Collect, Self::Collection { target_cash_micros }) => {
                target_cash_micros > 0
            }
            (
                OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid,
                Self::Aid {
                    food_quantity,
                    cash_micros,
                },
            ) => cash_micros >= 0 && (food_quantity > 0 || cash_micros > 0),
            (
                OrganizerChoice::Collect | OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid,
                Self::None,
            )
            | (_, Self::Collection { .. } | Self::Aid { .. }) => false,
            (_, Self::None) => true,
        }
    }
}

/// A command binds a ruling to the exact current campaign and contracts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCommand {
    pub campaign_id: [u8; 16],
    pub actor_id: u64,
    pub authority_id: [u8; 16],
    pub expected_period: u64,
    pub content_digest: [u8; 32],
    pub resource_digest: [u8; 32],
    pub nonce: [u8; 16],
    pub choice: OrganizerChoice,
    pub allocation: OrganizerAllocation,
    /// What the order decides for the next meeting. An empty order is not written, so a command without one
    /// keeps its bytes and its commitment identity.
    #[serde(default, skip_serializing_if = "OrganizerMeetingOrder::is_empty")]
    pub meeting: OrganizerMeetingOrder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCommitment {
    pub command: OrganizerCommand,
    pub resolves_period: u64,
    pub commitment_id: [u8; 32],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerRefusal {
    WrongCampaign,
    WrongAuthority,
    StalePeriod,
    ContentChanged,
    ResourceContractChanged,
    InsufficientCommittedTime,
    StandingWorkPaused,
    StandingWorkAlreadyActive,
    InvalidCommand,
    CollectionUnavailable,
    CollectionCashRefused,
    AidUnavailable,
    HearingUnavailable,
    /// The campaign has no county review, or its first session is still too far off.
    ReviewUnavailable,
    AidReceivingRefused,
    PendingAidConflict,
    /// This household hour identity was already debited in the witnessed period.
    HouseholdTimeAlreadySpent,
    /// The campaign does not weigh the pay fight, so the organization cannot call at its workplace.
    StrikeUnavailable,
    /// A call already stands at the workplace: one demand at a time (PF10).
    StrikeAlreadyCalled,
    /// No call stands to withdraw.
    NoStrikeCalled,
    /// The campaign has no agitation terms, so the organizer cannot agitate.
    AgitationUnavailable,
    /// The campaign has no agitation terms or no organization book, so the organization cannot
    /// fight an engagement (Contact).
    EngagementUnavailable,
    /// The county's faction broke up this aid last period: the people who come for it stay away for one (ADR481).
    AidBrokenUp,
    /// All of the county's faction sits the period out after a fight it lost, or it has nobody: we'd find nobody.
    FactionOffTheStreet,
    /// The county's faction beat the organizer up last period, who is laid up for one (ADR481).
    OrganizerHurt,
    /// The workplace's hex will not hold a unit of readiness for each step the call asks (PER-56).
    ReadinessShort,
    /// The campaign does not play the doctrine tree, so the organization cannot declare a node.
    DoctrineUnavailable,
    /// The organization already holds the node.
    DoctrineAlreadyHeld,
    /// Nothing in play reads the node yet, so no hour can be spent on it (ADR411 N1).
    DoctrineNotOpen,
    /// The organization does not hold a node this one requires.
    DoctrineRequirementMissing,
    /// The organization holds a node that excludes this one.
    DoctrineExcluded,
    /// The node's adoption costs money, and the organization has no account of its own to pay it
    /// from (PER-409).
    DoctrineFundsShort,
    /// No node the organization holds opens this act.
    DoctrineLineMissing,
    /// The organization has no member at the workplace the call names: no member slice, and no whole member
    /// group paid a wage there (ADR349 R1, R10).
    StrikeWorkplaceWithoutMembers,
    /// The campaign invites no slice at a workplace: it offers no call, keeps no book or takes no dues
    /// (ADR348 R4), or captured no workplace of its county (ADR360 R2).
    OrganizeAtUnavailable,
    /// The workplace named is not one of the county's workplaces the campaign captured: it lies outside the
    /// county, or it pays no wage (ADR360 R2).
    NotACountyWorkplace,
    /// The campaign has no election terms, or no election of the game is left to run in.
    CampaignUnavailable,
    /// The organization has declared no campaign that stands: none, or its count is past.
    NoCampaign,
    /// A campaign stands until its count: one at a time.
    CampaignStanding,
    /// Filing on the road for the campaign's election has closed: the filing period for a party's
    /// primary (MCL 168.163), the qualifying period without party affiliation (MCL 168.590c).
    PastFilingPeriod,
    /// The qualifying petition holds fewer signatures than it needs: the campaign has reached
    /// fewer households of the district (ADR364 R17).
    PetitionShort,
    /// The organization has no account of its own to pay the filing fee from.
    FilingFeeUncovered,
    /// No member of the roster to name: the filing names someone who is not a member, or no member
    /// slice gives contact hours to send.
    NoMemberToName,
    /// The organization already stands a candidate for the seat in this election.
    CandidacyStands,
    /// The organization holds no seat of the body to move a bill from.
    NoSeat,
    /// The campaign's world holds no jail and no prison to send the members' hours to.
    PrisonWorkUnavailable,
    /// A contract the organization won covers the workplace in the period the call would resolve:
    /// until its last period the organization calls no stoppage there (PF11, ADR323 F6).
    StrikeUnderContract,
    /// The campaign captured no landlord of its county (ADR430).
    TenantsUnavailable,
    /// The landlord named is not one of the county's the campaign captured, or stands for many small ones.
    NotACountyLandlord,
    /// No owner is behind on a home loan (ADR431).
    NobodyBehind,
    /// Nobody there is about to be put out (ADR431).
    NoDoorsToHold,
    /// Nobody of the county is outside or in a shelter (ADR432).
    NobodyToTakeIn,
    /// No home of that landlord is in the tenants' committee, so nobody would withhold rent.
    NoOrganizedTenants,
    /// A rent strike already stands at that landlord.
    RentStrikeStands,
    /// No rent strike stands at that landlord to end.
    NoRentStrike,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerPreview {
    pub choice: OrganizerChoice,
    pub allocation: OrganizerAllocation,
    pub current_period: u64,
    pub resolves_period: u64,
    pub available_hours: u64,
    pub required_hours: u64,
    pub replaces_standing_work: bool,
    pub refusal: Option<OrganizerRefusal>,
    pub observations: Vec<OrganizerObservation>,
    /// What a review contact would do to the county's next session. Present only on a runtime
    /// preview of a contact for a campaign with a county review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ContactPreview>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerPauseReason {
    Explicit,
    InsufficientCommittedTime,
    InsufficientAvailableTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStandingWork {
    pub partner_actor_id: u64,
    pub authorized: bool,
    pub paused_reason: Option<OrganizerPauseReason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerAgreement {
    pub actor_id: u64,
    pub partner_actor_id: u64,
    pub valid_from_period: u64,
    pub valid_through_period: u64,
    pub source_product_id: Option<[u8; 32]>,
}

impl OrganizerAgreement {
    /// Whether this is an agreement with `partner_actor_id` that holds in `period`.
    pub(super) const fn holds_with(&self, partner_actor_id: u64, period: u64) -> bool {
        self.partner_actor_id == partner_actor_id
            && self.valid_from_period <= period
            && period <= self.valid_through_period
    }
}

impl OrganizerState {
    /// Whether the organization's agreement with `partner_actor_id` holds in `period`. Every agreement of the state
    /// is the controlled organization's own.
    #[must_use]
    pub fn in_agreement(&self, partner_actor_id: u64, period: u64) -> bool {
        self.agreements
            .iter()
            .any(|row| row.holds_with(partner_actor_id, period))
    }
}

/// The entire permitted workplace record surface. No provider-private fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerWorkplaceFacts {
    pub period: u64,
    pub workplace_id: u64,
    pub performed_labor_hours: u64,
    pub output_kg: u64,
    pub maintenance_enabled_batches: u64,
    pub maintenance_consumed_batches: u64,
    pub maintenance_expired_batches: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OrganizerReport {
    Partner {
        evidence_class: OrganizerReportBasis,
        facts: OrganizerPartnerFacts,
    },
    ReducedWork {
        previous_labor_hours: u64,
        performed_labor_hours: u64,
    },
    Work {
        performed_labor_hours: u64,
        output_kg: u64,
        previous_labor_hours: Option<u64>,
        previous_output_kg: Option<u64>,
    },
    Maintenance {
        enabled_batches: u64,
        consumed_batches: u64,
        expired_batches: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerObservation {
    pub observation_id: [u8; 32],
    pub actor_id: u64,
    pub subject_id: u64,
    pub source_actor_id: u64,
    pub observed_period: u64,
    pub acquired_period: u64,
    pub receipt_id: Option<[u8; 32]>,
    pub report: OrganizerReport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerPartnerResponse {
    Participated,
    Refused,
    NoResponse,
    UnableToParticipate,
    NotRequested,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerOutcome {
    EvidenceObtained,
    EvidenceWithheld,
    ContactCompleted,
    ContactUncompleted,
    CollectionCompleted,
    CollectionRefused,
    AidScheduled,
    AidAwaitingSupport,
    NoQualifyingSupport,
    AidResponseRetained,
    AidPracticeCompleted,
    AidPracticeUncompleted,
    InsufficientTime,
    StandingPaused,
    StandingResumed,
    HearingInvitationIssued,
    ReviewContactMade,
    StrikeCalled,
    StrikeWithdrawn,
    /// The organizer agitated at its site: readiness rose there and at the hexes around it.
    AgitationHeld,
    /// The organization declared the node: it holds it from this period.
    DoctrineDeclared,
    /// The period's hours went toward the node without completing it: the organization keeps them
    /// and does not hold the node yet (the Director's ruling of 2026-12-12).
    DoctrineStudied,
    /// A requirement of the node lapsed before the declaration resolved, or the node is not open yet and
    /// an earlier build took the order, so nothing was declared.
    DoctrineNotDeclared,
    /// The organization's account could not pay the node's money price from what the period left
    /// it, so nothing was declared and nothing was spent (PER-409).
    DoctrineFundsShort,
    NoAuthorizedPractice,
    /// The organizer made a contact at another workplace of its county (ADR360 R1).
    WorkplaceContactMade,
    /// The organizer investigated a workplace of its county; the book keeps it as investigated (ADR360 R7).
    WorkplaceInvestigated,
    /// The organization declared its campaign and programme.
    CampaignDeclared,
    /// The organization filed a member for a seat and owes the fee.
    CandidacyFiled,
    /// The organization's account could not pay the filing fee from what the period left it, so
    /// nothing was filed and nothing spent.
    FilingFeeShort,
    /// The organizer canvassed at the neighbourhood's doors.
    CanvassMade,
    /// The members' contact hours go where the order sends them from this period.
    MembersSent,
    /// The organization moved a bill from its seat.
    BillMoved,
    /// The organization fought an engagement; the period's journal carries the duel and its result.
    Engaged,
    /// The organizer met the tenants of a landlord (ADR430).
    TenantsMet,
    /// The organizer met owners who are behind on their loans: homes joined their committee (ADR431).
    OwnersMet,
    /// The organizer stood at the doors with the members who gave hours (ADR431).
    DoorsHeld,
    /// The members took in households without a home (ADR432).
    TakenIn,
    RentStrikeCalled,
    RentStrikeEnded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerContactProduct {
    pub product_id: [u8; 32],
    pub receipt_id: [u8; 32],
    pub actor_id: u64,
    pub partner_actor_id: u64,
    pub produced_period: u64,
}

/// Compact current learned-authority index, one row per subject/source/report.
///
/// Exact observations remain in the permanent journal; this row keeps only the
/// causal value a later inquiry needs without retaining the observation vector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerLearnedAuthority {
    pub observation_id: [u8; 32],
    pub receipt_id: Option<[u8; 32]>,
    pub subject_id: u64,
    pub source_actor_id: u64,
    pub observed_period: u64,
    pub acquired_period: u64,
    pub report: OrganizerReport,
}

impl OrganizerLearnedAuthority {
    /// Rebuild the exact observation this compact row stands for.
    #[must_use]
    pub fn observation(&self, actor_id: u64) -> OrganizerObservation {
        OrganizerObservation {
            observation_id: self.observation_id,
            actor_id,
            subject_id: self.subject_id,
            source_actor_id: self.source_actor_id,
            observed_period: self.observed_period,
            acquired_period: self.acquired_period,
            receipt_id: self.receipt_id,
            report: self.report.clone(),
        }
    }

    /// Stable report kind, used to deduplicate the current index.
    #[must_use]
    pub const fn report_kind(&self) -> u8 {
        self.report.kind_index()
    }
}

impl OrganizerReport {
    pub(super) const fn kind_index(&self) -> u8 {
        match self {
            OrganizerReport::Partner { facts, .. } => facts.report_kind(),
            OrganizerReport::Work { .. } => 0,
            OrganizerReport::ReducedWork { .. } => 1,
            OrganizerReport::Maintenance { .. } => 2,
        }
    }
}

/// Exact household-hour debit witness for the last resolved period.
///
/// The contribution-use identities are the same identities the material time
/// book charges, so a replay that would spend an already-committed household
/// hour can be refused even after the original receipts leave live state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerPeriodTimeWitness {
    pub period: u64,
    pub contribution_use_ids: Vec<[u8; 32]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerTimeUse {
    pub contributor_id: u64,
    pub actor_id: u64,
    pub hours: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerReceipt {
    pub receipt_id: [u8; 32],
    pub commitment_id: Option<[u8; 32]>,
    pub actor_id: u64,
    pub period: u64,
    pub choice: OrganizerChoice,
    pub standing_work: bool,
    pub outcome: OrganizerOutcome,
    pub hours_spent: u64,
    pub partner_actor_id: Option<u64>,
    pub partner_response: OrganizerPartnerResponse,
    pub observation_ids: Vec<[u8; 32]>,
    pub contact_product_id: Option<[u8; 32]>,
    pub time_use: Vec<OrganizerTimeUse>,
}

/// Causal current authority. Historical evidence lives in the period journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerState {
    pub schema_version: u16,
    pub period: u64,
    pub standing: OrganizerStandingWork,
    pub agreements: Vec<OrganizerAgreement>,
    pub pending_aid: Vec<OrganizerPendingAidPractice>,
    pub contact_products: Vec<OrganizerContactProduct>,
    /// Durable compact anti-double-spend tombstones; creations may be gone.
    pub consumed_product_ids: Vec<[u8; 32]>,
    pub last_workplace_facts: Option<OrganizerWorkplaceFacts>,
    pub learned_authority_index: Vec<OrganizerLearnedAuthority>,
    pub last_period_time_witness: Option<OrganizerPeriodTimeWitness>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_hearing_review: Option<OrganizerHearingReview>,
    /// The call standing at the workplace, until it is withdrawn or won.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strike_call: Option<OrganizerStrikeCall>,
    /// The calls at the other workplaces the standing strike has spread to, in the order they were put (ADR506). An
    /// empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strike_spread: Vec<OrganizerStrikeCall>,
    /// The period the standing strike began, where the call that began it was won and the strike goes on elsewhere
    /// (ADR506). Not written while the first call stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strike_began: Option<u64>,
    /// The organization's roster, slide record, agenda and open invitations, present exactly where the config
    /// has organization terms (PER-401).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organization: Option<OrganizationBook>,
    /// The readiness agitation has raised and later acts have not used, present exactly where the config
    /// has agitation terms (PER-56).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agitation: Option<AgitationBook>,
    /// The organization's declared line and its dated adoptions, present exactly where the config plays
    /// the doctrine tree (PER-403).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doctrine: Option<DoctrineBook>,
    /// The organization's campaign and the seats it holds, present exactly where the config has
    /// election terms (ADR364).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub election: Option<OrganizerElectionBook>,
    /// The prison the members' contact hours go to, while the order stands (ADR452).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prison_work: Option<OrganizerPrisonWork>,
    /// What the organization's engagements left: captured materiel, the periods it fought and the
    /// reserves the State spent against it (Contact). Absent until the first engagement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engagement: Option<EngagementBook>,
    /// Whether the members' contact hours go to common land, by the standing order that sent them (ADR441).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub members_on_common_land: bool,
    /// Whether the members' contact hours go to a care program, by the standing order that sent them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub members_giving_care: bool,
    /// The workplace whose strike the members' contact hours go to, by the standing order that sent them (ADR506).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members_at_strike: Option<OrganizerStrikeTerms>,
    /// The hours a period each member household gives, as the last order set them (R261231): at most one row while the
    /// members' hours all go one way. Not written until an order sets them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members_give: Vec<OrganizerMembersGive>,
    /// What the organization did at a landlord's homes in the period that closed, which the next collection of
    /// rent reads (ADR430).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tenant_act: Option<OrganizerTenantAct>,
    /// What the public sees of each captured landlord as the period closed, in identity order (ADR430).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub landlords: Vec<OrganizerLandlord>,
    /// The county's faction: its members, what it does next and what its last fights left (ADR481). Absent until it
    /// forms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction: Option<FactionBook>,
    /// What the organization can see of its county's street economy as the period closed (ADR490).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub street: Option<OrganizerStreet>,
    /// What the public sees of the county's home loans as the period closed (ADR431).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lender: Option<OrganizerLender>,
    /// The county's households without a home as the period closed (ADR432).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub without_homes: Option<OrganizerWithoutHomes>,
}

/// Exact evidence produced by one resolved organizer period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerPeriodJournalEntries {
    pub period: u64,
    pub observations: Vec<OrganizerObservation>,
    pub receipts: Vec<OrganizerReceipt>,
    pub collection_receipts: Vec<OrganizerCollectionResolution>,
    pub aid_receipts: Vec<OrganizerAidResolutionReceipt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hearing: Option<OrganizerHearingReceipt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hearing_review: Option<OrganizerHearingReview>,
    /// What the organization's meeting, its members and the households it invited did this period (PER-401).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting: Option<OrganizerMeetingReceipt>,
    /// The upkeep the held doctrine nodes took this period and the nodes that lapsed (PER-403).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doctrine: Option<OrganizerDoctrineReceipt>,
    /// The money the organization owes for the node it declared this period, which the tick moves
    /// out of its account (PER-409). Present exactly where a declaration with a money price
    /// succeeded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doctrine_payment: Option<OrganizerDoctrinePayment>,
    /// The hours the period's declaration paid toward a node it studied, present for a study period
    /// and for an adoption that completes earlier study.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doctrine_study: Option<OrganizerDoctrineStudy>,
    /// The fee the organization owes for the candidacy it filed this period, which the tick moves
    /// out of its account to the county's. Present exactly where a filing succeeded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub campaign_payment: Option<OrganizerCampaignPayment>,
    /// The bill the organization moved from its seat this period, for the body's vote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<OrganizerMotion>,
    /// The engagement the organization fought this period: the duel as it was played and what it
    /// cost (Contact). Present exactly where an engagement resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engagement: Option<OrganizerEngagementRecord>,
    /// What the county's faction did this period (ADR481).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction: Option<FactionRecord>,
}

impl OrganizerPeriodJournalEntries {
    /// Whether the organization fought the State in the street this period: an engagement was fought and not called
    /// off.
    #[must_use]
    pub fn fought_in_the_street(&self) -> bool {
        self.engagement
            .as_ref()
            .and_then(OrganizerEngagementRecord::result)
            .is_some_and(|result| result.outcome != EngagementOutcome::Aborted)
    }

    /// Empty evidence for the supplied period.
    #[must_use]
    pub const fn new(period: u64) -> Self {
        Self {
            period,
            observations: vec![],
            receipts: vec![],
            collection_receipts: vec![],
            aid_receipts: vec![],
            hearing: None,
            hearing_review: None,
            meeting: None,
            doctrine: None,
            doctrine_payment: None,
            doctrine_study: None,
            campaign_payment: None,
            motion: None,
            engagement: None,
            faction: None,
        }
    }

    /// Ordinary and aid-resolution receipts in production order.
    pub fn receipts(&self) -> impl Iterator<Item = &OrganizerReceipt> {
        self.receipts
            .iter()
            .chain(self.aid_receipts.iter().map(|row| &row.practice))
    }

    /// Every hour a body gave so far this period: to its acts, the hearing, the upkeep of the line held and the meeting.
    pub(super) fn time_uses(&self) -> impl Iterator<Item = &OrganizerTimeUse> {
        self.receipts()
            .flat_map(|receipt| &receipt.time_use)
            .chain(self.hearing.iter().flat_map(|hearing| &hearing.time_use))
            .chain(self.doctrine.iter().flat_map(|upkeep| &upkeep.time_use))
            .chain(self.meeting.iter().flat_map(|meeting| &meeting.time_use))
    }

    /// Whether this period's evidence is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.observations.is_empty()
            && self.receipts.is_empty()
            && self.collection_receipts.is_empty()
            && self.aid_receipts.is_empty()
            && self.hearing.is_none()
            && self.hearing_review.is_none()
            && self.meeting.is_none()
            && self.doctrine.is_none()
            && self.doctrine_payment.is_none()
            && self.doctrine_study.is_none()
            && self.campaign_payment.is_none()
            && self.motion.is_none()
            && self.engagement.is_none()
            && self.faction.is_none()
    }

    /// Merge two evidence sets for the same period in causal execution order.
    ///
    /// # Errors
    ///
    /// Returns [`OrganizerError::PeriodMismatch`] when the periods differ.
    pub fn extend(&mut self, other: Self) -> Result<(), OrganizerError> {
        if self.period != other.period
            || (self.hearing.is_some() && other.hearing.is_some())
            || (self.hearing_review.is_some() && other.hearing_review.is_some())
            || (self.meeting.is_some() && other.meeting.is_some())
            || (self.doctrine.is_some() && other.doctrine.is_some())
            || (self.doctrine_payment.is_some() && other.doctrine_payment.is_some())
            || (self.doctrine_study.is_some() && other.doctrine_study.is_some())
            || (self.campaign_payment.is_some() && other.campaign_payment.is_some())
            || (self.motion.is_some() && other.motion.is_some())
        {
            return Err(OrganizerError::PeriodMismatch);
        }
        self.observations.extend(other.observations);
        self.receipts.extend(other.receipts);
        self.collection_receipts.extend(other.collection_receipts);
        self.aid_receipts.extend(other.aid_receipts);
        self.hearing = self.hearing.take().or(other.hearing);
        self.hearing_review = self.hearing_review.take().or(other.hearing_review);
        self.meeting = self.meeting.take().or(other.meeting);
        self.doctrine = self.doctrine.take().or(other.doctrine);
        self.doctrine_payment = self.doctrine_payment.take().or(other.doctrine_payment);
        self.doctrine_study = self.doctrine_study.take().or(other.doctrine_study);
        self.campaign_payment = self.campaign_payment.take().or(other.campaign_payment);
        self.motion = self.motion.take().or(other.motion);
        Ok(())
    }
}

/// Retained organizer evidence ordered by strictly increasing period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerPeriodJournal {
    pub periods: Vec<OrganizerPeriodJournalEntries>,
}

impl OrganizerPeriodJournal {
    /// Empty journal window.
    #[must_use]
    pub const fn empty() -> Self {
        Self { periods: vec![] }
    }

    /// The hours the members gave to common land in the latest period (ADR441); none where they gave none there.
    #[must_use]
    pub fn common_land_hours(&self) -> u64 {
        self.hours_in_the_latest(|made| made.on_common_land)
    }

    /// The hours the members gave to a care program in the latest period; none where they gave it none.
    #[must_use]
    pub fn care_hours(&self) -> u64 {
        self.hours_in_the_latest(|made| made.giving_care)
    }

    fn hours_in_the_latest(&self, of: impl Fn(&OrganizerMemberContacts) -> bool) -> u64 {
        let meeting = self.latest().and_then(|last| last.meeting.as_ref());
        meeting
            .iter()
            .flat_map(|meeting| &meeting.member_contacts)
            .filter(|made| of(made))
            .filter_map(OrganizerMemberContacts::hours_given)
            .sum()
    }

    /// Append one resolved period, refusing to rewrite an existing period.
    ///
    /// # Errors
    ///
    /// Returns [`OrganizerError::PeriodMismatch`] when the new period does not
    /// extend the strictly increasing retained sequence.
    pub fn append(&mut self, entries: OrganizerPeriodJournalEntries) -> Result<(), OrganizerError> {
        if self
            .periods
            .last()
            .is_some_and(|row| row.period >= entries.period)
        {
            return Err(OrganizerError::PeriodMismatch);
        }
        self.periods.push(entries);
        Ok(())
    }

    /// Latest retained period evidence.
    #[must_use]
    pub fn latest(&self) -> Option<&OrganizerPeriodJournalEntries> {
        self.periods.last()
    }
}

/// One resolved organizer period: compact causal authority plus exact evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedOrganizerPeriod {
    pub state: OrganizerState,
    pub journal: OrganizerPeriodJournalEntries,
}

impl std::ops::Deref for ResolvedOrganizerPeriod {
    type Target = OrganizerState;

    fn deref(&self) -> &OrganizerState {
        &self.state
    }
}

/// Designed presentation bounds; canonical organizer history remains complete.
pub const ORGANIZER_RECENT_RECEIPTS: usize = 8;

pub const ORGANIZER_RECENT_OBSERVATIONS: usize = 8;

/// The runtime/client response surface deliberately omits hidden input state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerView {
    pub period: u64,
    pub actor_id: u64,
    pub authority_id: [u8; 16],
    pub organization_label: String,
    pub workplace_id: u64,
    pub workplace_label: String,
    pub workplace_partner_id: u64,
    pub workplace_partner_label: String,
    pub neighborhood_partner_id: u64,
    pub neighborhood_partner_label: String,
    pub available_hours: u64,
    pub inquiry_hours: u64,
    pub contact_hours: u64,
    /// The captured venue publishes an actually completed workplace contact.
    pub public_workplace_contact: bool,
    /// Whether the workplace partner may say what maintenance the workplace got. Where it may not, the
    /// question has no answer in this campaign and nobody offers it. A `false` is not written.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reports_maintenance: bool,
    pub content_digest: [u8; 32],
    pub resource_digest: [u8; 32],
    pub standing: OrganizerStandingWork,
    pub agreements: Vec<OrganizerAgreement>,
    /// Derived count of all actor observations in the canonical register.
    pub total_observation_count: u32,
    pub observations: Vec<OrganizerObservation>,
    /// Derived count of all actor ordinary receipts in the canonical register.
    pub total_receipt_count: u32,
    pub receipts: Vec<OrganizerReceipt>,
    pub positions: Vec<OrganizerPosition>,
    pub aid_partners: Vec<OrganizerKnownAidPartner>,
    pub aid_options: Vec<OrganizerAidOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hearing: Option<OrganizerHearingNotice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hearing_receipt: Option<OrganizerHearingReceipt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hearing_review: Option<OrganizerHearingReview>,
    /// The call of a stoppage, present exactly where the campaign weighs the pay fight (ADR323 PF10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strike: Option<OrganizerStrikeNotice>,
    /// The next meeting, present exactly where the campaign keeps an organization book (PER-401).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting: Option<OrganizerMeetingNotice>,
    /// The order that sends the members' hours to a prison, present exactly where the campaign's world holds one
    /// (ADR452).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prison_work: Option<OrganizerPrisonNotice>,
    /// What members who work elsewhere can do for the standing strike, present exactly while one stands (ADR506).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strike_help: Option<OrganizerStrikeHelp>,
    /// The hours its members give and what they weigh, present exactly where the organization can ask for others
    /// (R261231).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members_hours: Option<OrganizerMembersHours>,
    /// Agitation's terms and readiness, present exactly where the campaign has agitation terms (PER-56).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agitation: Option<OrganizerAgitationNotice>,
    /// Every stock of readiness the organization's agitation holds, in `(cell, target)` order (PER-56). An
    /// empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agitation_readiness: Vec<ReadinessRow>,
    /// The nodes of the State's tree City PD has used on the organization, in the tree's order, each with the
    /// first period it did (ADR344 R3). Never the State's holding: a node it holds and has not used on the
    /// organization is not named. An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub state_nodes_used: Vec<OrganizerStateNodeUse>,
    /// The organization's declared line: the held nodes with their adoption periods, and the hours
    /// their upkeep takes. Present exactly where the campaign plays the doctrine tree (PER-403).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doctrine: Option<OrganizerDoctrineNotice>,
    /// The workplaces besides its own where the organization may call a stoppage: each workplace and unit
    /// where its roster holds a member slice or a whole member group is paid a wage, in site and unit order
    /// (ADR349 R1, R10). An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_strike_workplaces: Vec<OrganizerStrikeTerms>,
    /// The calls at the workplaces the standing strike has spread to, in the order they were put (ADR506). An empty
    /// list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strike_spread: Vec<OrganizerStrikeCall>,
    /// The forecast of a call at each workplace where the organization may call, its own first (ADR349 R5).
    /// The practice contract holds no money, so the list is empty until the world that weighs the fight
    /// discloses it from the period that closed. An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strike_forecast: Vec<OrganizerStrikeForecast>,
    /// The workplaces of the organization's county where it may organize and investigate, with their labels
    /// (ADR360 R2). An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub county_workplaces: Vec<OrganizerCountyWorkplace>,
    /// The county workplaces the organization has investigated, in site and unit order (ADR360 R7). An empty
    /// list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub investigated_workplaces: Vec<OrganizerInvestigatedWorkplace>,
    /// The forecast of a call at each county workplace where the organization may not call yet, in site and
    /// unit order (ADR360 R7). The known view shows one only where the organization has investigated; god
    /// mode shows every one. Empty until the world that weighs the fight discloses it. An empty list is not
    /// written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub county_forecast: Vec<OrganizerStrikeForecast>,
    /// What the job of each cadre who came out of a crew gives them in a period, in member order (ADR505). The
    /// contract leaves it empty; the session fills it from the register and the closed period's receipts, as it does
    /// the forecasts. An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cadre_jobs: Vec<OrganizerCadreJob>,
    /// The organizing demands that stand, in site and unit order (ADR363 R1): where a slice weighs a
    /// rise of one step of pay as what membership would bring before any call. An empty list is not
    /// written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub organizing_demands: Vec<OrganizerOrganizingDemand>,
    /// The contracts the organization has won (ADR348 R5), in workplace, unit and period order: what a call won
    /// and the periods it holds. Left off the wire where the campaign keeps no book or has won none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub won_contracts: Vec<OrganizationContract>,
    /// The landlords of the county whose tenants the organization may meet, with their names (ADR430).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub county_landlords: Vec<OrganizerCountyLandlord>,
    /// What the public sees of each of them as the last period closed (ADR430). Empty before the first close.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub landlords: Vec<OrganizerLandlord>,
    /// What it can see of the county's street economy as the last period closed (ADR490). Absent before the first
    /// close and in a campaign without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub street: Option<OrganizerStreet>,
    /// The county's home lenders, and what the public sees of its home loans as the last period closed (ADR431).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub county_lender: Option<OrganizerCountyLender>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub county_doors: Option<OrganizerDoorTerms>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lender: Option<OrganizerLender>,
    /// The county's households without a home as the last period closed (ADR432).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub without_homes: Option<OrganizerWithoutHomes>,
    /// The cuts of pay at the close (ADR323, PF4). Absent until the world that moves pay discloses them from the
    /// period that closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pay_cuts: Option<OrganizerPayCuts>,
    /// The members' work on common land, present exactly where the campaign's members can tend some (ADR441).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub common_land: Option<OrganizerCommonLand>,
    /// The members' care program, present exactly where the campaign's members can run one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub care: Option<OrganizerCare>,
    /// The county's faction: where it is, what it comes for next and what it last did (ADR481). Absent until it
    /// forms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction: Option<OrganizerFactionNotice>,
}

/// The organization's own knowledge of its members' work on common land (ADR441).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCommonLand {
    /// Whether the order that sends the members there stands.
    pub ordered: bool,
    /// The hours they gave it in the period that closed.
    pub hours: u64,
    /// Whether the roster holds a member who can go.
    pub members: bool,
}

/// The organization's own knowledge of its members' care program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCare {
    /// Whether the order that sends the members there stands.
    pub ordered: bool,
    /// The hours they gave it in the period that closed.
    pub hours: u64,
    /// Whether the roster holds a member who can go.
    pub members: bool,
}

impl OrganizerView {
    /// Resolve only a report from its known subject and its disclosed source.
    #[must_use]
    pub fn knows_report_subject(&self, observation: &OrganizerObservation) -> bool {
        match &observation.report {
            OrganizerReport::Partner { .. } => {
                observation.subject_id == observation.source_actor_id
                    && self
                        .aid_partners
                        .iter()
                        .any(|p| p.actor_id == observation.subject_id)
            }
            _ => {
                observation.subject_id == self.workplace_id
                    && observation.source_actor_id == self.workplace_partner_id
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerPosition {
    pub contributor_id: u64,
    pub label: String,
    pub promised_hours: u64,
    pub concern: String,
    pub objection: String,
    pub review_condition: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerError {
    UnsupportedSchema,
    InvalidConfig,
    InvalidState,
    InvalidCommitment,
    CollectionSupportMissing,
    CollectionSupportMismatch,
    AidSupportMissing,
    AidSupportMismatch,
    Arithmetic,
    PeriodMismatch,
    Refused(OrganizerRefusal),
    ResourceAllocation,
    TimeBindingMismatch,
    TimeCapacityMissing,
    TimeCapacityDuplicate,
    TimeCapacityScope,
    TimeUnitMismatch,
    TimePeriodMismatch,
    Codec,
    NonCanonical,
    SizeLimit,
}

impl std::fmt::Display for OrganizerError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "organizer contract: {self:?}")
    }
}

impl std::error::Error for OrganizerError {}

/// Borrowed material evidence for this exact resolving period.
/// Collection is an original acknowledgment, not another time allocator.
#[derive(Debug, Clone, Copy)]
pub struct OrganizerMaterialSupport<'a> {
    pub aid: &'a [OrganizerAidSupport],
    pub collection: Option<&'a OrganizerCollectionFact>,
    /// The money the organization's own account can pay toward this period's acts, in micros: its
    /// balance after the close paid the period's strike pay from it (PER-409). A doctrine
    /// declaration pays from it first; the meeting's detention support is then given the same
    /// figure and pays from what the declaration left. Zero where the host moves no money for the
    /// organization.
    pub funds_micros: i128,
}
