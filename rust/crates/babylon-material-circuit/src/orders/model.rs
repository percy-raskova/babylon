//! The orders themselves. Each row is one act asked of one period's close (ADR323, PF1 to PF3, PF12, PF13, PF18).

use crate::{
    AccountId, FinalDemandPrincipalId, GoodId, OrganizationAccountId, SiteId, StaffingMemberId,
    StaffingPoolId, UnitId,
};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;

/// The orders of one period. Canonical: every list is sorted by its key and holds no key twice (`validate` refuses
/// otherwise). Designed (ADR323): the lists and their keys are this plan's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeriodOrders {
    /// The period the orders are for: the opening's.
    pub period: u64,
    /// Key `(site_id, unit_id)`.
    pub rates: Vec<RateOrder>,
    /// Key `member_id`.
    pub withheld: Vec<WithheldOrder>,
    /// Key `member_id`.
    pub above_rolls: Vec<AboveRollsOrder>,
    /// Key `pool_id`; Part Two (PF12).
    pub floors: Vec<FloorOrder>,
    /// Key `(host_pool, to_member, from_member)`.
    pub moves: Vec<StaffingOrder>,
    /// Key `(organization, household)`.
    pub fund_payments: Vec<FundPaymentOrder>,
    /// Key `(payer, organization)`.
    pub wage_shares: Vec<WageShareOrder>,
    /// Key `(organization, payee)`.
    pub organization_payments: Vec<OrganizationPaymentOrder>,
    /// Key `member_id`; a member is here or in `withheld`, never both (ADR348).
    pub withheld_hours: Vec<WithheldHoursOrder>,
    /// Key `(payer, organization, member_id)`: a group's shares at several workplaces each have a row (ADR360 R5).
    /// A payer and organization are here or in `wage_shares`, never both (ADR348).
    pub share_dues: Vec<ShareDuesOrder>,
    /// Key `(location, good_id, unit_id)` (ADR441).
    pub common_harvests: Vec<CommonHarvestOrder>,
    /// Key `(organization, member_id)` (ADR505).
    pub off_the_job: Vec<OffTheJobOrder>,
}

impl PeriodOrders {
    /// Every list empty.
    #[must_use]
    pub const fn none(period: u64) -> Self {
        Self {
            period,
            rates: Vec::new(),
            withheld: Vec::new(),
            above_rolls: Vec::new(),
            floors: Vec::new(),
            moves: Vec::new(),
            fund_payments: Vec::new(),
            wage_shares: Vec::new(),
            organization_payments: Vec::new(),
            withheld_hours: Vec::new(),
            share_dues: Vec::new(),
            common_harvests: Vec::new(),
            off_the_job: Vec::new(),
        }
    }

    /// Whether no list holds a row.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rates.is_empty()
            && self.withheld.is_empty()
            && self.above_rolls.is_empty()
            && self.floors.is_empty()
            && self.moves.is_empty()
            && self.fund_payments.is_empty()
            && self.wage_shares.is_empty()
            && self.organization_payments.is_empty()
            && self.withheld_hours.is_empty()
            && self.share_dues.is_empty()
            && self.common_harvests.is_empty()
            && self.off_the_job.is_empty()
    }
}

/// PF1: one rate for every row of `(site, unit)` from the first hour of the period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateOrder {
    /// The workplace.
    pub site_id: SiteId,
    /// Its unit of hours.
    pub unit_id: UnitId,
    /// The new rate of an hour, positive.
    pub rate: Currency,
}

/// PF2: the share of a member's hours on the rolls that it withholds this period; `10_000` is all (call 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WithheldOrder {
    /// The member.
    pub member_id: StaffingMemberId,
    /// Basis points of the member's hours.
    pub share_bps: u16,
}

/// PF2, PF12: hours above the rolls this period, paid through `member_id`'s terms (a pair member at the host).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AboveRollsOrder {
    /// The member whose terms pay the hours.
    pub member_id: StaffingMemberId,
    /// The hours offered above the rolls.
    pub hours: u64,
    /// Why.
    pub cause: AboveRollsCause,
}

/// Why hours are offered above the rolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AboveRollsCause {
    /// Struck work taken (PF6).
    StruckWork,
    /// Work asked for named people (PF12).
    Named,
}

/// PF12 (Part Two): the pool's target at this close is at least `persons`; this period's plan pays at least
/// `paid_hours` (idle where there is no work). Gives way to the stop rule's limit. `site_id` and `unit_id` name
/// the pool's own site and its unit of hours (the close knows no pool bindings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FloorOrder {
    /// The pool.
    pub pool_id: StaffingPoolId,
    /// Its site.
    pub site_id: SiteId,
    /// Its unit of hours.
    pub unit_id: UnitId,
    /// The least persons of the target.
    pub persons: u64,
    /// The least hours the plan pays.
    pub paid_hours: u64,
}

/// PF13 and PF12: persons moved for good at this close's staffing, from `from_member`'s reserve into
/// `to_member` (the host's member of the same household). `PlaceTaken` also displaces as many struck persons of
/// the host's own striking members. One slot may be both ends: the persons are called back from that member's own
/// reserve. The same pool with two different members is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaffingOrder {
    /// The pool that takes the persons on.
    pub host_pool: StaffingPoolId,
    /// The member of the host that holds them.
    pub to_member: StaffingMemberId,
    /// The pool whose reserve they leave.
    pub from_pool: StaffingPoolId,
    /// The member whose reserve they leave.
    pub from_member: StaffingMemberId,
    /// How many persons.
    pub persons: u64,
    /// Whether a place is taken or people are taken on.
    pub kind: StaffingOrderKind,
}

/// What a staffing order does besides moving persons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaffingOrderKind {
    /// PF13: displaces as many struck persons.
    PlaceTaken,
    /// PF12: only moves.
    TakenOn,
}

/// PF3: strike pay, relief or a refund of PF18: organization to household, at the period's opening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FundPaymentOrder {
    /// The paying organization.
    pub organization: OrganizationAccountId,
    /// The household paid.
    pub household: FinalDemandPrincipalId,
    /// A positive amount.
    pub amount: Currency,
}

/// An organization pays an account that is not a household's or an organization's (PER-385): bail to the
/// county's public account, a purchase from a business. At the period's opening, before any payment from a fund.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrganizationPaymentOrder {
    /// The paying organization.
    pub organization: OrganizationAccountId,
    /// The account paid: a workplace's, a company's or a public account.
    pub payee: AccountId,
    /// A positive amount.
    pub amount: Currency,
}

/// PF3, PF18: dues or paying in: `share_bps` of the payer's wages of this period, net of its wage tax to come,
/// household to organization, when wages are paid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WageShareOrder {
    /// The paying household.
    pub payer: FinalDemandPrincipalId,
    /// The organization paid.
    pub organization: OrganizationAccountId,
    /// Basis points, 1 to `10_000`.
    pub share_bps: u16,
}

/// PF2 for a member share (ADR348 R6): the hours of a member's on the rolls that it withholds this period, exactly;
/// all of them where it has fewer. The share of a household group's people that are an organization's members can
/// stop without the rest of the group, so its hours are not a whole share of the group's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WithheldHoursOrder {
    /// The member.
    pub member_id: StaffingMemberId,
    /// The hours withheld, at least one.
    pub hours: u64,
}

/// PF3 for a member share (ADR348 R6): `share_bps` of the pay of `hours` of the hours `member_id` offers this
/// period, net of the payer's wage tax to come, household to organization, when wages are paid. The hours are the
/// share's own; the pay of the member's other hours is the rest of its group's, which owes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShareDuesOrder {
    /// The paying household group.
    pub payer: FinalDemandPrincipalId,
    /// The organization paid.
    pub organization: OrganizationAccountId,
    /// The group's member at the workplace whose hours the share works.
    pub member_id: StaffingMemberId,
    /// The share's hours there, at least one.
    pub hours: u64,
    /// Basis points, 1 to `10_000`.
    pub share_bps: u16,
}

/// Goods grown on common land (ADR441), handed to the households of the place where they were grown: first to those
/// that would go without the good this period, by what each is short of, and what is over to all that need it, by
/// their need. Nobody pays and nobody is paid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommonHarvestOrder {
    /// Where the households live.
    pub location: EconomicLocation,
    /// The good grown.
    pub good_id: GoodId,
    /// Its unit.
    pub unit_id: UnitId,
    /// How much was grown, at least one unit.
    pub quantity: u64,
    /// The hours of work that grew it, which stay in the food as any work stays in what it makes.
    pub hours: u64,
}

/// People of an organization who are off the job (ADR505): the hours of `member_id`'s on the rolls that they do not
/// work this period, for which the workplace owes them nothing, and the keep the organization pays their household at
/// the opening, nothing for those who are looking for work. It is no strike: nothing is asked of the employer, and no count of a strike reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OffTheJobOrder {
    /// The organization they are members of, which pays the keep.
    pub organization: OrganizationAccountId,
    /// Who they are on the organization's own roster, so that two of one group's people are two orders.
    pub person: [u8; 32],
    /// The household group's member at the workplace whose hours they were.
    pub member_id: StaffingMemberId,
    /// Their hours there, at least one; all of the member's where it has fewer.
    pub hours: u64,
    /// What the organization pays their household, never less than nothing.
    pub keep: Currency,
}
