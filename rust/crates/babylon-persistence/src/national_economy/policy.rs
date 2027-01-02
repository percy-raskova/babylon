//! Explicit native quantities and Designed opening policies; no equilibrium solver.

mod admission;
mod builder_keys;
mod land;

#[path = "policy/game.rs"]
mod game;

mod homes;
mod nations;
mod street;

pub use homes::{
    GameHomeLoans, GameHomesPolicy, GameLandlord, GameLandlordPool, GameOwnedHomes,
    GameWithoutHomes,
};
pub use land::{GameLand, GameLandPlace, GameLandWells};
pub(crate) use nations::UNNAMED;
pub use nations::{GameNation, GameNationsPolicy, GameOwnersCouncil};
pub use street::GameStreetPolicy;

pub(crate) use admission::{refused_stock, StockTable};
pub(crate) use game::stock_for;
pub use game::{
    CashRow, DemandRow, GameAbroadPolitics, GameAidPolicy, GameCargoWays, GameCityPdPolicy,
    GameCommodity, GameCountyGovernmentPolicy, GameCountyReviewPolicy, GameCreditPolicy,
    GameDetentionPolicy, GameEquipmentPolicy, GameFinancialPolicy, GameForcePolicy, GameForces,
    GameFreightPolicy, GameFundPolicy, GameGoodsWay, GameHandling, GameHouseholdLifecyclePolicy,
    GameHouseholdPolicy, GameHouseholdSupportClaimant, GameHouseholdTimePolicy, GameJourneyTiming,
    GameLives, GameLuxuryScale, GameMachines, GameMapBasis, GameMarketPolicy, GameMechanization,
    GameMemberHours, GameNeed, GameOrganizerPolicy, GameOwnershipClaim, GamePeripheryTechnique,
    GamePlaceGrant, GamePrice, GamePrison, GamePrisonKind, GamePrisonPrices, GamePrisons,
    GameProcurement, GameProfile, GameProfileWage, GameProgram, GameProgramRecipients,
    GameProgramTerms, GamePublicDebt, GameRecipe, GameServiceReach, GameShareMarket,
    GameStocksByTrade, GameUnpaidWork, GameValueAccounts, GameWages, GameWant,
    InitialAgeDistribution, NationalGamePolicy, NationalGamePolicyError, OpeningCustom,
    OwnershipIssuer, ResidentOpeningCounts, VenueLogReader, DEMAND_PRODUCTS,
    MAX_GAME_PROGRAM_SHARE_BPS, MAX_POLICY_BYTES, MAX_POLICY_BYTES_SCHEMA_8,
};
