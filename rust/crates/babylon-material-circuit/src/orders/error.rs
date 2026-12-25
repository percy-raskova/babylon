//! Why orders are refused. A typed enum of its own: `MaterialCircuitError`'s code table is not touched.

use crate::{
    AccountId, FinalDemandPrincipalId, GoodId, MaterialCircuitError, OrganizationAccountId, SiteId,
    StaffingMemberId, StaffingPoolId, UnitId,
};
use babylon_kernel::currency::Currency;
use std::fmt::{Display, Formatter, Result as FmtResult};

/// The kinds of order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderKind {
    /// `RateOrder`.
    Rate,
    /// `WithheldOrder`.
    Withheld,
    /// `AboveRollsOrder`.
    AboveRolls,
    /// `FloorOrder`.
    Floor,
    /// `StaffingOrder`.
    Staffing,
    /// `FundPaymentOrder`.
    FundPayment,
    /// `WageShareOrder`.
    WageShare,
    /// `OrganizationPaymentOrder`.
    OrganizationPayment,
}

/// Why the orders of a period are refused. Nothing is changed when one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeriodOrderError {
    /// The orders are for another period than the opening's.
    WrongPeriod {
        /// The orders' period.
        orders: u64,
        /// The opening's.
        opening: u64,
    },
    /// The state holds no money.
    NotMonetary,
    /// A list is out of its key order or holds a key twice.
    NotCanonical,
    /// A figure overflowed.
    Arithmetic,
    /// No such workplace.
    UnknownSite(SiteId),
    /// A rate that is not positive.
    RateNotPositive {
        /// The workplace.
        site_id: SiteId,
    },
    /// The workplace pays no wage in that unit.
    NoWageAt {
        /// The workplace.
        site_id: SiteId,
        /// The unit.
        unit_id: UnitId,
    },
    /// No such member.
    UnknownMember(StaffingMemberId),
    /// A share outside 0 to `10_000`.
    ShareOutOfRange {
        /// The member.
        member_id: StaffingMemberId,
        /// The share.
        share_bps: u16,
    },
    /// The member is not paid a wage.
    NotAWage {
        /// The member.
        member_id: StaffingMemberId,
    },
    /// Hours withheld exactly, or a member share's dues, of no hour (ADR348).
    NoHours {
        /// The member.
        member_id: StaffingMemberId,
    },
    /// A member share's dues through a member that is not the payer's (ADR348).
    NotThePayers {
        /// The member.
        member_id: StaffingMemberId,
        /// The payer named.
        payer: FinalDemandPrincipalId,
    },
    /// Struck work at a workplace nobody stopped.
    StruckWorkWithoutStoppage {
        /// The workplace.
        site_id: SiteId,
    },
    /// Struck work filled past the hours withheld.
    FillPassesWithheld {
        /// The workplace.
        site_id: SiteId,
        /// Hours withheld.
        withheld: u64,
        /// Hours filled.
        filled: u64,
    },
    /// A payee that withholds at that site takes its struck work (PF6).
    OwnPeopleStopped {
        /// The member.
        member_id: StaffingMemberId,
    },
    /// Moves or floors in a catalog without the seekers.
    StaffingWithoutSeekers,
    /// No account for that organization.
    UnknownOrganization(OrganizationAccountId),
    /// No such household.
    UnknownHousehold(FinalDemandPrincipalId),
    /// A payment that is not positive.
    PaymentNotPositive,
    /// An organization's payment to an account that is a household's or an organization's, or that the book
    /// does not hold.
    PayeeNotPayable(AccountId),
    /// An organization ordered to pay more than it holds.
    FundShort {
        /// The organization.
        organization: OrganizationAccountId,
        /// Its cash at the opening.
        cash: Currency,
        /// What its orders sum to.
        ordered: Currency,
    },
    /// A share of wages outside 1 to `10_000`.
    WageShareOutOfRange {
        /// The payer.
        payer: FinalDemandPrincipalId,
        /// The share.
        share_bps: u16,
    },
    /// A move from a reserve that holds fewer persons.
    MoveFromNoReserve {
        /// The member.
        from_member: StaffingMemberId,
        /// Its reserve.
        reserve: u64,
        /// The persons ordered.
        persons: u64,
    },
    /// A move between pools of two places.
    MoveOutOfPlace {
        /// The host pool.
        host_pool: StaffingPoolId,
        /// The pool moved from.
        from_pool: StaffingPoolId,
    },
    /// A place taken that would displace more than are struck.
    DisplacesMoreThanStruck {
        /// The host pool.
        host_pool: StaffingPoolId,
        /// The persons struck.
        struck: u64,
        /// The persons ordered.
        persons: u64,
    },
    /// A floor whose site is not the pool's.
    FloorNotThePool {
        /// The pool.
        pool_id: StaffingPoolId,
        /// The site named.
        site_id: SiteId,
    },
    /// A harvest from common land of nothing, or of a good that no household there needs (ADR441).
    NoHarvest {
        /// The good.
        good_id: GoodId,
    },
    /// A kind of order not built yet; lifted task by task.
    NotBuilt(OrderKind),
}

impl Display for PeriodOrderError {
    #[allow(clippy::too_many_lines, reason = "one sentence for each variant")]
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::WrongPeriod { orders, opening } => {
                write!(
                    f,
                    "the orders are for period {orders}, the opening is period {opening}"
                )
            }
            Self::NotMonetary => write!(f, "the state holds no money, so no order can be given"),
            Self::NotCanonical => {
                write!(
                    f,
                    "an order list is out of its key order or holds a key twice"
                )
            }
            Self::Arithmetic => write!(f, "a figure of the orders overflowed"),
            Self::UnknownSite(site) => write!(f, "no workplace {site:?}"),
            Self::RateNotPositive { site_id } => {
                write!(f, "the rate ordered at {site_id:?} is not positive")
            }
            Self::NoWageAt { site_id, unit_id } => {
                write!(
                    f,
                    "the workplace {site_id:?} pays no wage in the unit {unit_id:?}"
                )
            }
            Self::UnknownMember(member) => write!(f, "no staffing member {member:?}"),
            Self::ShareOutOfRange {
                member_id,
                share_bps,
            } => {
                write!(
                    f,
                    "the share {share_bps} of {member_id:?} is not within 0 to 10000"
                )
            }
            Self::NoHours { member_id } => {
                write!(f, "an order through {member_id:?} names no hour")
            }
            Self::NotThePayers { member_id, payer } => {
                write!(f, "{member_id:?} is not a member of {payer:?}")
            }
            Self::NotAWage { member_id } => {
                write!(f, "the member {member_id:?} is not paid a wage")
            }
            Self::StruckWorkWithoutStoppage { site_id } => {
                write!(
                    f,
                    "struck work is ordered at {site_id:?}, where nobody stopped"
                )
            }
            Self::FillPassesWithheld {
                site_id,
                withheld,
                filled,
            } => write!(
                f,
                "struck work at {site_id:?} fills {filled} hours where {withheld} were withheld"
            ),
            Self::OwnPeopleStopped { member_id } => {
                write!(
                    f,
                    "the member {member_id:?} takes struck work where its own people stopped"
                )
            }
            Self::StaffingWithoutSeekers => {
                write!(
                    f,
                    "staffing orders need a catalog whose people look for work in place"
                )
            }
            Self::UnknownOrganization(organization) => {
                write!(f, "no account for the organization {organization:?}")
            }
            Self::UnknownHousehold(household) => write!(f, "no household {household:?}"),
            Self::PaymentNotPositive => write!(f, "a payment ordered is not positive"),
            Self::PayeeNotPayable(payee) => {
                write!(f, "an organization may not be ordered to pay {payee:?}")
            }
            Self::FundShort {
                organization,
                cash,
                ordered,
            } => write!(
                f,
                "the organization {organization:?} holds {cash:?} and is ordered to pay {ordered:?}"
            ),
            Self::WageShareOutOfRange { payer, share_bps } => {
                write!(
                    f,
                    "the share {share_bps} of {payer:?} is not within 1 to 10000"
                )
            }
            Self::MoveFromNoReserve {
                from_member,
                reserve,
                persons,
            } => write!(
                f,
                "{persons} persons are moved from {from_member:?}, whose reserve holds {reserve}"
            ),
            Self::MoveOutOfPlace {
                host_pool,
                from_pool,
            } => write!(
                f,
                "persons are moved from {from_pool:?} to {host_pool:?}, which are not of one place"
            ),
            Self::DisplacesMoreThanStruck {
                host_pool,
                struck,
                persons,
            } => write!(
                f,
                "a place is taken at {host_pool:?} for {persons} persons where {struck} are struck"
            ),
            Self::FloorNotThePool { pool_id, site_id } => {
                write!(
                    f,
                    "the floor of {pool_id:?} names {site_id:?}, which is not its site"
                )
            }
            Self::NoHarvest { good_id } => {
                write!(
                    f,
                    "a harvest of {good_id:?} is of nothing or feeds no one there"
                )
            }
            Self::NotBuilt(kind) => write!(f, "orders of the kind {kind:?} are not built yet"),
        }
    }
}

impl std::error::Error for PeriodOrderError {}

/// Why a close with orders refused: the circuit's own refusal or the orders'.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderedCloseError {
    /// The circuit refused.
    Circuit(MaterialCircuitError),
    /// The orders were refused.
    Order(PeriodOrderError),
}

impl Display for OrderedCloseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Circuit(error) => write!(f, "the close refused: {error:?}"),
            Self::Order(error) => write!(f, "the orders refused: {error}"),
        }
    }
}

impl std::error::Error for OrderedCloseError {}

impl From<MaterialCircuitError> for OrderedCloseError {
    fn from(error: MaterialCircuitError) -> Self {
        Self::Circuit(error)
    }
}

impl From<PeriodOrderError> for OrderedCloseError {
    fn from(error: PeriodOrderError) -> Self {
        Self::Order(error)
    }
}
