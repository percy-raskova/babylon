//! Designed opening content for the shared national and world economic circuit.
//! Source observations establish coverage and allocation, not physical recipes.

pub(crate) mod city_pd;
pub mod companies;
pub(crate) mod county_review;
pub(crate) mod forces;
pub mod government;
pub mod grain;
pub(crate) mod grants;
pub mod homes;
mod identity;
pub mod laws;
#[cfg(test)]
mod nation_ledger;
pub mod nations;
mod opening;
pub(crate) mod organizer;
mod policy;
pub mod street;
pub mod tiers;
mod value_terms;

pub use opening::aid::{AidChildCapture, NationalAidCapture};
pub use opening::claimant::NationalSupportClaimant;
pub use opening::fund_account;
pub use opening::seeker_member_id;
pub use opening::{adjust_market_clearing, ADJUSTED_EQUIPMENT_MAKERS, ADJUSTMENT_RULES};
pub use opening::{
    build_national_opening, NationalOpening, NationalOpeningError, NationalOpeningPolicy,
};
pub use opening::{crossing_region, crossing_regions};

pub use identity::{
    commodity_good_id, household_enterprise_target, household_principal, resident_employer_target,
    source_workplace_target, ResidentWorkplaceSource, ResidentWorkplaceTarget,
    NATIONAL_SCENARIO_ID,
};
pub use value_terms::{Holder, ProfitFromAbroad, ValueOpening, World};

pub(crate) use policy::{refused_stock, StockTable};
pub use policy::{
    CashRow, DemandRow, GameAbroadPolitics, GameAidPolicy, GameCargoWays, GameCityPdPolicy,
    GameCommodity, GameCountyGovernmentPolicy, GameCountyReviewPolicy, GameCreditPolicy,
    GameDetentionPolicy, GameEquipmentPolicy, GameFinancialPolicy, GameForcePolicy, GameForces,
    GameFreightPolicy, GameFundPolicy, GameGoodsWay, GameHandling, GameHomesPolicy,
    GameHouseholdLifecyclePolicy, GameHouseholdPolicy, GameHouseholdSupportClaimant,
    GameHouseholdTimePolicy, GameJourneyTiming, GameLandlord, GameLandlordPool, GameLuxuryScale,
    GameMachines, GameMapBasis, GameMarketPolicy, GameMechanization, GameNation, GameNationsPolicy,
    GameNeed, GameOwnersCouncil, GameOwnershipClaim, GamePeripheryTechnique, GamePlaceGrant,
    GamePrice, GamePrison, GamePrisonKind, GamePrisonPrices, GamePrisons, GameProcurement,
    GameProfile, GameProfileWage, GameProgram, GameProgramRecipients, GameProgramTerms,
    GamePublicDebt, GameRecipe, GameServiceReach, GameShareMarket, GameStocksByTrade,
    GameUnpaidWork, GameValueAccounts, GameWages, GameWant, InitialAgeDistribution,
    NationalGamePolicy, NationalGamePolicyError, OpeningCustom, OwnershipIssuer,
    ResidentOpeningCounts, VenueLogReader, DEMAND_PRODUCTS, MAX_GAME_PROGRAM_SHARE_BPS,
    MAX_POLICY_BYTES, MAX_POLICY_BYTES_SCHEMA_8,
};
pub use policy::{GameLand, GameLandPlace, GameLandWells};
