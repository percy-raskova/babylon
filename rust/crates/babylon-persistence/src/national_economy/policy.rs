//! Explicit native quantities and Designed opening policies; no equilibrium solver.

mod admission;
mod builder_keys;

#[path = "policy/game.rs"]
mod game;

pub use game::{
    CashRow, DemandRow, GameAbroadSwitches, GameAidPolicy, GameCityPdPolicy, GameCommodity,
    GameCountyReviewPolicy, GameCreditPolicy, GameDependencyProfile, GameEquipmentPolicy,
    GameFinancialPolicy, GameFundPolicy, GameHandling, GameHouseholdLifecyclePolicy,
    GameHouseholdPolicy, GameHouseholdSupportClaimant, GameHouseholdTimePolicy, GameJourneyTiming,
    GameLuxuryScale, GameMachines, GameMapBasis, GameMarketPolicy, GameNeed, GameOrganizerPolicy,
    GameOwnershipClaim, GamePeripheryTechnique, GamePlaceGrant, GamePrice, GameProcurement,
    GameProfile, GameProfileWage, GameProgram, GameProgramRecipients, GameProgramTerms, GameRecipe,
    GameServiceReach, GameWages, GameWant, InitialAgeDistribution, NationalGamePolicy,
    NationalGamePolicyError, OpeningCustom, OwnershipIssuer, ResidentOpeningCounts, VenueLogReader,
    DEMAND_PRODUCTS, MAX_GAME_PROGRAM_SHARE_BPS, MAX_POLICY_BYTES, MAX_POLICY_BYTES_SCHEMA_8,
};
