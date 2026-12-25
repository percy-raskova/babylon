//! Explicit native quantities and Designed opening policies; no equilibrium solver.

mod admission;
mod builder_keys;

#[path = "policy/game.rs"]
mod game;

pub(crate) use admission::{refused_stock, StockTable};
pub(crate) use game::stock_for;
mod homes;
mod nations;

pub use homes::{GameHomesPolicy, GameLandlord, GameLandlordPool};
pub(crate) use nations::UNNAMED;
pub use nations::{GameNation, GameNationsPolicy};

pub use game::{
    CashRow, DemandRow, GameAbroadPolitics, GameAidPolicy, GameCargoWays, GameCityPdPolicy,
    GameCommodity, GameCountyGovernmentPolicy, GameCountyReviewPolicy, GameCreditPolicy,
    GameDependencyProfile, GameDetentionPolicy, GameEquipmentPolicy, GameFinancialPolicy,
    GameForcePolicy, GameForces, GameFreightPolicy, GameFundPolicy, GameGoodsWay, GameHandling,
    GameHouseholdLifecyclePolicy, GameHouseholdPolicy, GameHouseholdSupportClaimant,
    GameHouseholdTimePolicy, GameJourneyTiming, GameLuxuryScale, GameMachines, GameMapBasis,
    GameMarketPolicy, GameMechanization, GameNeed, GameOrganizerPolicy, GameOwnershipClaim,
    GamePeripheryTechnique, GamePlaceGrant, GamePrice, GameProcurement, GameProfile,
    GameProfileWage, GameProgram, GameProgramRecipients, GameProgramTerms, GamePublicDebt,
    GameRecipe, GameServiceReach, GameStocksByTrade, GameUnpaidWork, GameValueAccounts, GameWages,
    GameWant, InitialAgeDistribution, NationalGamePolicy, NationalGamePolicyError, OpeningCustom,
    OwnershipIssuer, ResidentOpeningCounts, VenueLogReader, DEMAND_PRODUCTS,
    MAX_GAME_PROGRAM_SHARE_BPS, MAX_POLICY_BYTES, MAX_POLICY_BYTES_SCHEMA_8,
};
