//! Explicit native quantities and Designed opening policies; no equilibrium solver.

mod admission;
mod builder_keys;
mod land;

#[path = "policy/game.rs"]
mod game;

mod homes;
mod street;

pub use homes::{GameHomesPolicy, GameLandlord, GameLandlordPool};
pub use land::{GameLand, GameLandPlace};
pub use street::GameStreetPolicy;

pub use game::{
    CashRow, DemandRow, GameAbroadPolitics, GameAidPolicy, GameCargoWays, GameCityPdPolicy,
    GameCommodity, GameCountyGovernmentPolicy, GameCountyReviewPolicy, GameCreditPolicy,
    GameDependencyProfile, GameDetentionPolicy, GameEquipmentPolicy, GameFinancialPolicy,
    GameForcePolicy, GameForces, GameFreightPolicy, GameFundPolicy, GameGoodsWay, GameHandling,
    GameHouseholdLifecyclePolicy, GameHouseholdPolicy, GameHouseholdSupportClaimant,
    GameHouseholdTimePolicy, GameJourneyTiming, GameLuxuryScale, GameMachines, GameMapBasis,
    GameMarketPolicy, GameMechanization, GameNeed, GameOrganizerPolicy, GameOwnershipClaim,
    GamePeripheryTechnique, GamePlaceGrant, GamePrice, GamePrison, GamePrisonKind,
    GamePrisonPrices, GamePrisons, GameProcurement, GameProfile, GameProfileWage, GameProgram,
    GameProgramRecipients, GameProgramTerms, GamePublicDebt, GameRecipe, GameServiceReach,
    GameWages, GameWant, InitialAgeDistribution, NationalGamePolicy, NationalGamePolicyError,
    OpeningCustom, OwnershipIssuer, ResidentOpeningCounts, VenueLogReader, DEMAND_PRODUCTS,
    MAX_GAME_PROGRAM_SHARE_BPS, MAX_POLICY_BYTES, MAX_POLICY_BYTES_SCHEMA_8,
};
