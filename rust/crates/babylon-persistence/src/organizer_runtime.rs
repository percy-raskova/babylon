//! Durable organizer admission and actor-safe snapshots on the existing runtime.

mod abroad;
mod collection_preview;
pub(crate) mod contradictions;
pub(crate) mod county_debt;
pub(crate) mod county_review;
#[cfg(test)]
pub(crate) mod county_review_tests;
pub(crate) mod encounter;
mod government;
#[cfg(test)]
mod government_tests;
mod holding;
mod land;
mod levels;
mod prisons;
pub(crate) use government::disclose_government;
#[cfg(test)]
mod pay_fight_tests;
#[cfg(test)]
pub(crate) mod strike_ledger;
pub use encounter::{CityPdEncounter, CITY_PD_ENCOUNTER_SCHEMA_VERSION};

pub(crate) mod companies_there;
pub(crate) mod locals;
mod material_preview;
mod meeting_done;
pub(crate) mod nations;
mod paid_strikers;
pub(crate) mod people_there;
mod sheets;
pub(crate) mod state_nodes;
mod strike_fund;
mod strike_pay;
mod walkouts;

pub use abroad::{
    AbroadPage, BreakCause, HomeMeasures, RegionAbroad, RegionHolder, RegionLoss, RegionStanding,
    WageWork,
};
pub use collection_preview::OrganizerCollectionPreview;
pub use companies_there::CompanyThere;
pub use contradictions::{ContradictionsPage, PoliceAgainstOrganization, StruckWorkplace};
pub use holding::{Hold, HoldingCount, HoldingPage, HoldingSide, ShortOfCare};
pub use land::{LandPage, LandPlace};
pub use levels::{AskLevel, Buyers, Standing, StrikeLevels};
pub use locals::{LocalAgainstPolice, OrganizationLocal};
pub use meeting_done::{HeldMemberAnswer, InvitedThere, MeetingDone};
pub use nations::{
    NationHomesRow, NationJailRow, NationRow, NationSidesRow, NationWorkRow, NationsPage,
    OwnersCouncilRow, SettlerProgramRow,
};
pub use paid_strikers::PaidStriker;
pub use people_there::PeopleThere;
pub use prisons::{PrisonOrganizing, PrisonRow, PrisonStanding, PrisonsPage};
pub use sheets::{AgentSheet, Barred, SheetAct, SheetActor, SheetOption};
pub use walkouts::WorkplaceWalkout;

pub(crate) use material_preview::decimal_i128;
pub use material_preview::*;

#[path = "organizer_runtime/snapshot.rs"]
mod snapshot;

pub(crate) use strike_fund::ClosedFundReceipts;

#[cfg(test)]
pub(crate) use snapshot::fight_history;
pub(crate) use snapshot::{
    aid_snapshot_matches, capture_pending, captured_organizer_snapshot, carry_closed_fund,
    closed_fund_answers, disclose_closed_fund, opening_body_attribution, pending,
    CapturedOrganizerCommand, OrganizerBodyAttribution,
};
pub use snapshot::{
    OrganizerBodyDisclosure, OrganizerBodyPart, OrganizerBodyScope, OrganizerBodySource,
    OrganizerEngagementOffer, OrganizerFight, OrganizerSnapshot,
};

use crate::runtime_session::RuntimeSessionErrorCode;
