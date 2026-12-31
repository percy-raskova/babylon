//! Leaf implementation for the parent module; public paths stay on the parent.
use crate::national_economy::companies::CompanyPolicy;
use crate::national_economy::grain::NationalGrainError;
use crate::national_economy::grain::NationalGrainPolicy;

use super::{admission, GameHomesPolicy, GameLand, GameNationsPolicy, GameStreetPolicy};
use babylon_practice_contract::OrganizerSharingBasis;
use babylon_practice_contract::{BodyTerms, CountyElectionCalendar, PartyTerms};

use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::{EconomicFunction, TradeSet};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart, UsDependency};
use babylon_kernel::geography::CountyGeoid;
use babylon_kernel::H3CellId;

use crate::national_household_allocation::HouseholdBudgetKey;
use babylon_material_circuit::{
    CommodityKind, GoodId, GrowthTerms, HouseholdLifecycleRates, HouseholdNeedBasis, InputStop,
    PayFightWeighings, UnitId, WantTier,
};

use crate::national_transport::CargoClass;
use babylon_practice_contract::OrganizerGiftConsent;
use babylon_practice_contract::OrganizerHearingDelegation;
use babylon_practice_contract::OrganizerHearingMandate;
use babylon_practice_contract::OrganizerPartnerPolicy;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// What the programs that members can be sent to take of their hours, and the most the organization can ask of one
/// household; 0 where the game has none of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameMemberHours {
    /// The hours a period a member household gives a care program.
    pub care: u64,
    /// The most hours a period the organization can ask of a member household, which weighs those it gives with its dues.
    pub most: u64,
}

/// One current policy decoded from captured bytes, independent of source paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NationalGamePolicy {
    pub grain: NationalGrainPolicy,
    pub companies: Option<CompanyPolicy>,
    pub source_digest: [u8; 32],
    /// Retained geographic identity basis, independent of new company policy parameters.
    pub grain_identity_policy_digest: [u8; 32],
    pub period_days: u64,
    pub work_hours_per_person: u64,
    /// Ten trades for schema 2 to 7, twelve for schema 8.
    pub trades: TradeSet,
    /// One wage for every workplace (schema 7 and earlier), or the observed wage of its trade and place.
    pub wages: GameWages,
    pub opening_pantry_periods: u64,
    pub opening_input_periods: u64,
    pub working_capital_periods: u64,
    pub retailer_buffer_periods: u64,
    pub resource_reserve_output_periods: u64,
    /// One handling figure for every good: `Some` under schema 7 and earlier; schema 8 writes it by good.
    pub handling_hours_per_unit: Option<u64>,
    pub missing_peer_weight_per_establishment: u64,
    pub household_enterprise_function: EconomicFunction,
    pub aid: GameAidPolicy,
    pub household_support_claimant: Option<GameHouseholdSupportClaimant>,
    /// Required from policy schema 7; names the City PD's books, not its engine lines.
    pub city_pd: Option<GameCityPdPolicy>,
    /// The forces above City PD (ADR347 B.1), each where the content authors it.
    pub forces: GameForces,
    /// Required from policy schema 7; the county review's session terms and its three names.
    pub county_review: Option<GameCountyReviewPolicy>,
    /// The county's government (`[county_government]`, ADR364): the Wayne County Commission's Observed terms and
    /// its election calendar. Admitted under schema 8 only; `None` when absent, and the feature is off.
    pub county_government: Option<GameCountyGovernmentPolicy>,
    /// The county's homes, renters and landlords (`[homes]`, ADR430); `None` when absent, and the country has
    /// neither. Admitted only beside the class hypergraph and the adjusted economy.
    pub homes: Option<GameHomesPolicy>,
    /// The nations of the county's people (`[nations]`, ADR480); `None` when absent.
    pub nations: Option<GameNationsPolicy>,
    /// The county's street economy (`[street]`, ADR490); `None` when absent, and the country has none. Admitted only
    /// beside `[homes]`, whose rent its rules read.
    pub street: Option<GameStreetPolicy>,
    pub organizer: GameOrganizerPolicy,
    pub financial: GameFinancialPolicy,
    pub households: GameHouseholdPolicy,
    pub household_time: GameHouseholdTimePolicy,
    pub household_lifecycle: Option<GameHouseholdLifecyclePolicy>,
    pub markets: GameMarketPolicy,
    pub equipment: GameEquipmentPolicy,
    pub commodities: BTreeMap<String, GameCommodity>,
    pub recipes: BTreeMap<EconomicFunction, GameRecipe>,
    pub household_needs: Vec<GameNeed>,
    /// What a household buys after its needs, sorted `(tier, key)`; empty under schema 7 and earlier.
    pub household_wants: Vec<GameWant>,
    /// The national fund's terms: `Some` exactly under schema 8.
    pub fund: Option<GameFundPolicy>,
    /// The public programs, in key order: three rows exactly under schema 8, none before.
    pub programs: Vec<GameProgram>,
    /// Accounts whose money passes their three tiers buy luxuries times a scale, sorted `(place, key)`.
    pub luxury_scales: Vec<GameLuxuryScale>,
    /// Period services a buyer takes only in its own place, sorted; empty before schema 8.
    pub place_services: Vec<String>,
    /// K1: period services bought and sold across the border by shares, sorted; empty before schema 8.
    pub crossing_services: Vec<String>,
    /// K2: period services sold across state lines, sorted; empty before schema 8.
    pub country_services: Vec<String>,
    /// K5: what the fund pays into a part's next public budget, sorted by part; empty before schema 8.
    pub place_grants: Vec<GamePlaceGrant>,
    /// The food figures that fold the counties into places: `Some` exactly under schema 8.
    pub map_basis: Option<GameMapBasis>,
    /// The side file's table of shared custom (`opening-custom.toml`): `Some` only under schema 8 and only when
    /// the side file is joined to the defines.
    pub opening_custom: Option<OpeningCustom>,
    /// The makers of machines a home process that buys at home gets a supply way to (`[equipment_ways]`,
    /// PER-379): `Some` only under schema 8 and only where the scenario sets it; else the dealt maker alone.
    pub equipment_ways: Option<u8>,
    /// Whether the opening seeds the class hypergraph of ADR342 (`[class_hypergraph]`); off when absent.
    pub class_hypergraph: bool,
    /// An owning class abroad (`[abroad] owning_class`, PER-378, an experiment switch; off when absent): each
    /// place abroad opens a household of owners, `private_owner_households_bps` of its households and their share
    /// of its persons, which holds the private claims on the place's workplaces; the pooled household keeps the
    /// rest and the whole workforce. Off, the pooled household is both workforce and owner.
    pub abroad_owning_class: bool,
    /// A periphery technique abroad (`[abroad.periphery_technique]`, PER-378, an experiment switch; `None` when
    /// absent): the places abroad whose output per worker is under the threshold make every product by a second
    /// recipe of their trade, the core recipe with more hours of labour a batch.
    pub periphery_technique: Option<GamePeripheryTechnique>,
    /// The ownership table abroad (`[[abroad.ownership]]`, PER-378, an experiment switch; `None` when absent): who
    /// owns what share of which workplaces across a border. Present, it replaces the designed pair of claims
    /// between Wayne and Japan and Canada and Wayne (`cross_border_ownership_bps`).
    pub abroad_ownership: Option<Vec<GameOwnershipClaim>>,
    /// Who holds the regions abroad and what their movements open with (`[abroad.politics]`, ADR392). `None` when
    /// absent: every region is held by its own owners, no movement is open, and none breaks away.
    pub abroad_politics: Option<GameAbroadPolitics>,
    /// Each place's farmland and what working it does (`[land]`, ADR440). `None` when absent: no soil wears.
    pub land: Option<GameLand>,
    /// What the programs that members can be sent to take of their hours, and the most a household is asked for.
    pub member_hours: GameMemberHours,
    /// The jails and prisons (`[prisons]`, ADR450). `None` when absent: nobody is held.
    pub prisons: Option<GamePrisons>,
    /// The regions abroad whose businesses pay a rate of their own on operating income (`[[abroad.tax]]`,
    /// ADR471 G3), in basis points; every other region pays the country's.
    pub abroad_operating_income_tax_bps: BTreeMap<ForeignCounterpart, u16>,
    /// Credit between accounts (`[credit]`, PER-393); every instrument off when absent.
    pub credit: GameCreditPolicy,
    /// Whether the opening asks for the adjusted economy (`[economy_adjustment]`, PER-371): the seven
    /// adjustment rules of ADR314, plans from spare money and the mends of PER-370, PER-378 and PER-379.
    /// Off when absent; admitted under schema 8 only.
    pub economy_adjustment: bool,
    /// How goods are carried (`[freight]`, ADR405 and ADR470); admitted under schema 8 only.
    pub freight: GameFreightPolicy,
    /// Mechanization on reinvestment (PER-388), an experiment switch: `Some` exactly where `[economy_adjustment]
    /// mechanize_on_reinvest = true` and the side file's `[mechanization]` table are both written; absent in the
    /// shipped game. The opening derives each trade's range from it.
    pub mechanization: Option<GameMechanization>,
    /// Growth out of surplus (ADR463), from `[growth_out_of_surplus]`; `None` lets a business grow only where its plan
    /// already needs the machines.
    pub growth: Option<GrowthTerms>,
    /// The turns a new site takes in each trade that builds one before it has more machines than ever before
    /// (D261230-a-new-site-takes-time), from the `site_...` rows of `[pace]`.
    pub site_turns: BTreeMap<EconomicFunction, u16>,
    /// What a trade's work loses without a good it buys (`[[missing_goods]]`), for each pair that loses half of it
    /// or none; a pair with no row loses all of it.
    pub missing_goods: BTreeMap<(EconomicFunction, String), InputStop>,
    /// The pay fight's weighings (ADR323, PF5 and PF7; PER-371), an experiment switch: `On` exactly where
    /// `[economy_adjustment] pay_fight_weighings = true` is written, as the shipped game writes it (the Director's
    /// ruling of 2026-12-08); `Off` in the shipped ten-trade world. The weighings run
    /// between periods and write their decisions as the orders of the next; nothing of the opening reads it.
    pub pay_fight_weighings: PayFightWeighings,
    /// Members' dues (ADR323 PF3; PER-371), an experiment switch: the Designed share, `MEMBER_DUES_BPS`, exactly
    /// where `[economy_adjustment]` writes both `pay_fight_weighings = true` and `member_dues = true`, as the
    /// shipped game does (the Director's ruling of 2026-12-10); none in the shipped ten-trade world. The
    /// organization's member households pay it that share of their pay each period, in basis points, as shares
    /// of wages the weighings order; nothing of the opening reads it but the organizer's captured terms.
    pub member_dues_bps: Option<u16>,
    /// The stocks each trade keeps (`[stocks_by_trade]`, ADR460); `None` when absent, and every trade then keeps
    /// `opening_input_periods` of what it uses and one period of what it makes.
    pub stocks_by_trade: Option<GameStocksByTrade>,
    /// How much of each trade's hours makes value; none where the scenario keeps no accounts of it.
    pub value_accounts: Option<GameValueAccounts>,
    /// How each trade's people are paid beside one another (`[pay_by_trade]`, ADR425): the pay of equal parts of them,
    /// lowest first, in cents an hour. Only the shape counts, since a workplace's own wages set the level; empty where
    /// the scenario reads every workplace's people at one pay.
    pub pay_by_trade: BTreeMap<EconomicFunction, Vec<u32>>,
    pub counterparts: BTreeMap<ForeignCounterpart, GameProfile>,
    pub dependency: GameProfile,
}

/// The stocks each trade keeps (`[stocks_by_trade]`, ADR460; *Capital* II, ch. 6 and 13), in basis points of a
/// period: what it uses in one, and what it makes in one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameStocksByTrade {
    /// What a trade holds of its supplies when a period closes. Never under one period: by sea a delivery takes
    /// two, and a workplace with less would stop with nothing wrong.
    pub supplies_bps: BTreeMap<EconomicFunction, u64>,
    /// What a maker of a stored good keeps of its own output.
    pub finished_bps: BTreeMap<EconomicFunction, u64>,
    /// What any trade holds of one good when a period closes, for a good whose own stocks are published: it stands
    /// in place of the trade's figure.
    pub supplies_of_bps: BTreeMap<String, u64>,
}

/// How much of each trade's hours makes value, in ten-thousandths (ADR461); a trade it does not name sells nothing
/// and is left out of the accounts of value against price.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameValueAccounts {
    /// By trade: all of its hours at 10,000, and none where it only takes a share.
    pub making_bps: BTreeMap<EconomicFunction, u16>,
}

/// Basis points of one period.
const PERIOD_BPS: u64 = 10_000;

/// `quantity x bps / 10,000`, rounded up, or `None` where it does not fit.
#[must_use]
pub fn stock_for(quantity: u64, bps: u64) -> Option<u64> {
    let product = u128::from(quantity).checked_mul(u128::from(bps))?;
    u64::try_from(product.div_ceil(u128::from(PERIOD_BPS))).ok()
}

impl NationalGamePolicy {
    /// What a trade's stock of the good `key` and what is on its way come to, in basis points of a period's use:
    /// the period a delivery takes, and what the trade holds at a close.
    #[must_use]
    pub fn supplies_target_bps(&self, trade: EconomicFunction, key: &str) -> u64 {
        self.stocks_by_trade
            .as_ref()
            .and_then(|stocks| {
                stocks
                    .supplies_of_bps
                    .get(key)
                    .or_else(|| stocks.supplies_bps.get(&trade))
            })
            .map_or(self.opening_input_periods * PERIOD_BPS, |held| {
                PERIOD_BPS + held
            })
    }

    /// Each region's part of what home buyers take of the good `key` from abroad, for a good whose real sellers are
    /// named; `None` for any other.
    #[must_use]
    pub fn import_origins(&self, key: &str) -> Option<&BTreeMap<ForeignCounterpart, u16>> {
        match &self.markets.procurement {
            GameProcurement::Single(_) => None,
            GameProcurement::ByProduct { origins, .. } => origins.get(key),
        }
    }

    /// What a maker keeps of its own output, in basis points of what it makes in a period.
    #[must_use]
    pub fn finished_stock_bps(&self, trade: EconomicFunction) -> u64 {
        self.stocks_by_trade
            .as_ref()
            .and_then(|stocks| stocks.finished_bps.get(&trade))
            .copied()
            .unwrap_or(PERIOD_BPS)
    }

    /// What a shop's stock and what is on its way come to, in basis points of a period's sales.
    #[must_use]
    pub fn shop_target_bps(&self) -> u64 {
        self.retailer_buffer_periods * PERIOD_BPS
    }
}

/// How goods are carried (`[freight]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameFreightPolicy {
    /// The way goods go from a maker to a buyer (ADR405): as `way` says (`least_cost` or `fewest_links`), else by
    /// cost exactly under the adjusted economy.
    pub way: GameGoodsWay,
    /// The other ways a class of cargo may go (`[freight.cargo]`, ADR470), by class; empty when absent.
    pub cargo: BTreeMap<CargoClass, GameCargoWays>,
}

/// The other ways one class of cargo may go (ADR470).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameCargoWays {
    /// The classes whose links carry it too, as an oil pipeline carries what a mine gives.
    pub also_by: BTreeSet<CargoClass>,
    /// The class it goes as into a place that none of those links reaches, as fuel goes by plane to a town with no
    /// road, pipe or berth for it; `None` leaves such a place without.
    pub last_leg: Option<CargoClass>,
}

/// How the way from a maker to a buyer is chosen (ADR405).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameGoodsWay {
    /// The way that costs least a tonne by the transport reference's figures, and of equals the fewest links.
    LeastCost,
    /// The way of the fewest links, of any kind.
    FewestLinks,
}

/// Credit between accounts (`[credit]`, PER-393): each instrument is an experiment switch, off when absent, and none
/// is part of the adjusted economy's setting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GameCreditPolicy {
    /// Bills between businesses (`bills`): at restocking a maker sells to a business buyer on terms out of its cash
    /// above its payroll floor.
    pub bills: bool,
    /// Public debt (`public_debt`, ADR362): Wayne's account keeps a debt book, borrows its businesses' idle cash
    /// when short and chooses whether its creditors or City PD's force are paid first.
    pub public_debt: Option<GamePublicDebt>,
    /// The share market (`share_market`): every company has a price, worked out from the profit it makes.
    pub share_market: Option<GameShareMarket>,
}

/// The terms of the share market (`[credit.share_market]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameShareMarket {
    /// Observed: what a loan costs a year, in basis points.
    pub loan_rate_bps: u32,
    /// Designed (Amendment AO): the years of its profit that a share opens at.
    pub opening_years: u32,
    /// Designed (Amendment AO): the part of the last year's rise that buyers count on, in basis points.
    pub trust_in_rise_bps: u32,
    /// Designed (Amendment AO): the most that counting on a rise makes of what profit bears, in basis points; one over
    /// it is the least that counting on a fall leaves.
    pub most_over_profit_bps: u32,
    /// Designed (Amendment AO): the least a company costs, as a part of its books in basis points.
    pub least_of_books_bps: u32,
    /// Designed: the period at whose close the market opens.
    pub opens_at: u64,
    /// The companies in the index.
    pub index_members: u32,
}

/// The terms of public debt (`[credit.public_debt]`, ADR362).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GamePublicDebt {
    /// Observed: the 2024 yield of long-term tax-exempt municipal bonds, in basis points a year.
    pub base_rate_bps: u32,
    /// Designed (Amendment AO): what each skip of the last year adds, in basis points a year.
    pub step_bps: u32,
    /// Observed: the legal highest rate of a Michigan municipal security, in basis points a year.
    pub highest_rate_bps: u32,
    /// Designed (Amendment AO): the bound on what the county owes, in periods of its receipts.
    pub bound_periods: u32,
    /// Observed: what Wayne's account opens owing, its governmental general obligation bonds.
    pub opening_debt: Currency,
}

/// The `Designed` terms of mechanization on reinvestment (PER-388), from `mechanization.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameMechanization {
    /// What a step cuts from the hours of a batch, over 10,000.
    pub hours_cut_bps: u16,
    /// What a step cuts from what a unit costs at a business's prices of the moment, over 10,000; under the hours
    /// cut.
    pub cost_cut_bps: u16,
    /// The share of an industry's opening fleet it must build to open each next step, over 10,000.
    pub unlock_share_bps: u16,
    /// The least share of its opening hours a batch may fall to, over 10,000.
    pub floor_hours_bps: u16,
}

/// Designed allocation of the initially mixed ages within each published band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InitialAgeDistribution {
    UniformRemainingBirthdays,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameHouseholdLifecyclePolicy {
    pub rates: HouseholdLifecycleRates,
    pub initial_age_distribution: InitialAgeDistribution,
    /// Designed within the preexisting 16+ count in foreign and dependency markets: `Some` exactly
    /// under schema 7 and earlier. Under schema 8 each region has its own (`GameLives`).
    pub external_eligible_age_bps: Option<[u16; 3]>,
}

/// A region's own ages at the opening, births and deaths, from published figures (ADR475).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameLives {
    /// Of every ten thousand residents: under 16, 16 and 17, 18 to 64, 65 and over.
    pub ages_bps: [u16; 4],
    pub rates: HouseholdLifecycleRates,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameCommodity {
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub label: String,
    pub unit_label: String,
    pub kind: CommodityKind,
    pub cargo: Option<CargoClass>,
    pub price: Option<GamePrice>,
    /// Retail handling of a storable good that households need or want: `Some` exactly under
    /// schema 8, and only for such a good.
    pub handling: Option<GameHandling>,
}

/// Retail handling of one shop good: `hours` of retail work for every `units` units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameHandling {
    pub hours: u64,
    pub units: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePrice {
    pub opening: Currency,
    pub minimum: Currency,
    pub maximum: Currency,
    pub step: Currency,
}

/// Whose workplaces a row of the ownership table abroad claims a share of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnershipIssuer {
    /// Every private workplace of the trade in the counties.
    Counties,
    /// Every private workplace of the trade in one place abroad: a region or a dependency.
    Abroad(EconomicLocation),
}

/// A row of the ownership table abroad (PER-378): the owners of `owner` hold `share_bps` of each private workplace
/// of `trade` (every private trade when `None`) at `issuer`. The issuer's own owners keep what no row takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameOwnershipClaim {
    pub issuer: OwnershipIssuer,
    pub trade: Option<EconomicFunction>,
    pub owner: EconomicLocation,
    pub share_bps: u16,
}

/// The `[abroad.politics]` table (ADR392): the prices of organizing and of policing abroad, and the regions held by
/// rulers on a cut of what leaves (ADR333 W4, ADR334 V1). Every other region is held by its own owners.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameAbroadPolitics {
    /// The hours a member of a movement gives it in a period.
    pub member_hours: u16,
    /// The hours of members' time that one person takes to win over.
    pub recruit_hours: u16,
    /// The hours of police time that one arrest takes.
    pub arrest_hours: u16,
    /// The part of a government's taxes that pays its police, in basis points.
    pub police_bps: u16,
    /// The members a movement opens with, per million of the region's people.
    pub opening_members_per_million: u32,
    /// The regions held by rulers on a cut, each with whether a movement opens in it (ADR334 V5).
    pub rulers_on_a_cut: BTreeMap<ForeignCounterpart, bool>,
}

/// The `[prisons]` table (ADR450, ADR451): the prices of organizing inside and of the force against it, and each
/// jail and prison, in the order of their codes from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePrisons {
    pub prices: GamePrisonPrices,
    pub places: Vec<GamePrison>,
}

/// What organizing inside and breaking it up take, in hours, persons, periods and parts of 10,000.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GamePrisonPrices {
    /// The hours a period of one officer's post.
    pub post_hours: u16,
    /// The hours a period that an organized person or a family gives.
    pub member_hours: u16,
    /// Those an organized person gives while the people held hold the prison.
    pub rising_hours: u16,
    /// The hours that one person takes to win over.
    pub recruit_hours: u16,
    /// The officers' hours that breaking up one person's organizing takes.
    pub search_hours: u16,
    /// The part of the officers' hours that goes to it.
    pub search_bps: u16,
    /// The hours of an officer's shift, and of a family's day outside.
    pub shift_hours: u16,
    /// The people that one officer can hold by force.
    pub control_capacity: u16,
    /// The part of the people held that holds a prison.
    pub hold_bps: u16,
    /// The periods past the first that half can hold with too few outside.
    pub hold_periods: u16,
    /// The periods that a settlement holds for.
    pub terms_periods: u16,
    /// The part of the people held who are organized at the opening, and of those who come in from outside.
    pub organized_bps: u16,
    /// The part of the people in jail who are held for drugs, whose arrests follow the hours on the street (ADR491).
    pub drug_bps: u16,
    /// The part held for property, whose arrests follow them too.
    pub theft_bps: u16,
    /// The part of the people taken who were looking for work; the others had a job (ADR493).
    pub looking_bps: u16,
    /// The part of the people sent to prison who had a felony record before (ADR495).
    pub had_record_bps: u16,
    /// The hours a period that someone in jail for the street would have given it.
    pub month_hours: u16,
    /// The part of the people held whose family still visits.
    pub visited_bps: u16,
    /// The part of those who rose who die when the State retakes a prison.
    pub death_bps: u16,
}

/// Whose a prison is: a county's jail or a state's prison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamePrisonKind {
    /// A county's jail: it takes people in from the street and sends part of them on to prison.
    Jail {
        /// The people it takes in a period at the opening.
        intake_per_period: u64,
        /// Of those who leave it, the part who go on to prison.
        sent_bps: u16,
        /// The people other counties' courts and parole send to prison, for each 10,000 of the jail's own.
        elsewhere_bps: u32,
    },
    /// A state's prison, with what the State gives it in a year, in dollars.
    StatePrison { year_dollars: u64 },
}

/// One jail or prison at the opening.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePrison {
    pub key: String,
    pub name: String,
    pub county: CountyGeoid,
    pub kind: GamePrisonKind,
    /// The people held.
    pub held: u64,
    /// The officers' posts, and those filled.
    pub posts: u64,
    pub officers: u64,
    /// Of the people held, the part who leave in a period.
    pub leave_bps: u16,
}

/// The periphery technique of PER-378: two techniques a trade, the core's and the periphery's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePeripheryTechnique {
    /// A place abroad is periphery when its output per worker, in basis points of the United States', is under
    /// this.
    pub periphery_below: u16,
    /// The price distortion factor between the periphery's prices and the core's, in basis points (10,000 or
    /// more): how much the periphery's output a worker at market prices understates it at world prices.
    pub price_distortion: u32,
    /// Each region's output per worker in basis points of the United States', as the data gives it.
    pub output_per_worker: BTreeMap<ForeignCounterpart, u16>,
    /// How far each household need per head falls with a periphery region's factor, in basis points of the
    /// factor (`need_weight_bps`, by good): a need at 10,000 (every need the table leaves out) is the core's
    /// divided by the whole factor, one at 0 is the core's. A designed default, not data.
    pub need_weight: BTreeMap<String, u16>,
    /// The most a periphery region's factor may be, in basis points of the core's hours (`factor_cap_bps`, an
    /// experiment switch; a designed bound, not data): a region whose calibrated factor is above it works at it.
    /// `None` leaves every factor as calibrated.
    pub factor_cap: Option<u32>,
    /// Whether the counties' owners hold a periphery workplace by the ownership table's share times the region's
    /// hours factor (`tribute_follows_factor`, an experiment switch; designed, not data): BEA's book value counts
    /// the claim in the periphery's dollars, and the factor turns it into the labour those dollars command, so the
    /// deeper a region's super-exploitation the more of its workplaces' profit flows back to the core.
    pub tribute_follows_factor: bool,
}

impl GamePeripheryTechnique {
    /// Whether a place makes by the periphery technique: a region under the threshold. The counties and the
    /// dependencies make by the core technique.
    #[must_use]
    pub fn periphery(&self, location: EconomicLocation) -> bool {
        match location {
            EconomicLocation::Foreign(counterpart) => self
                .output_per_worker
                .get(&counterpart)
                .is_some_and(|bps| *bps < self.periphery_below),
            EconomicLocation::County(_) | EconomicLocation::Dependency(_) => false,
        }
    }

    /// The periphery regions, in wire order.
    pub fn periphery_regions(&self) -> impl Iterator<Item = ForeignCounterpart> + '_ {
        ForeignCounterpart::ALL
            .into_iter()
            .filter(|c| self.periphery(EconomicLocation::Foreign(*c)))
    }

    /// A periphery region's hours of labour a batch, each region by its own output a worker at world prices:
    /// `ceil(core x 10,000 x 10,000 / (output_per_worker_bps x price_distortion_bps))`. A region with no figure
    /// (never admitted) keeps the core's hours.
    #[must_use]
    pub fn hours(&self, core: u64, region: ForeignCounterpart) -> u64 {
        let Some(&output) = self.output_per_worker.get(&region) else {
            return core;
        };
        let world = u128::from(output) * u128::from(self.price_distortion);
        if world == 0 {
            return core;
        }
        u64::try_from((u128::from(core) * 100_000_000).div_ceil(world)).unwrap_or(u64::MAX)
    }

    /// A periphery region's hours a batch calibrated against the opening's own gap: the table's hours scaled by
    /// the region's own price at the core's hours over the national price,
    /// `ceil(core x 10^8 x own / (output_per_worker_bps x price_distortion_bps x national))`, never under the
    /// core's. A region with no figure, or a price that is not positive, keeps the table's hours.
    #[must_use]
    pub fn calibrated_hours(
        &self,
        core: u64,
        region: ForeignCounterpart,
        own: Currency,
        national: Currency,
    ) -> u64 {
        let (Ok(own), Ok(national)) = (
            u128::try_from(own.micro_units()),
            u128::try_from(national.micro_units()),
        ) else {
            return self.hours(core, region);
        };
        let Some(&output) = self.output_per_worker.get(&region) else {
            return core;
        };
        let world = u128::from(output) * u128::from(self.price_distortion) * national;
        if world == 0 || own == 0 {
            return self.hours(core, region);
        }
        u128::from(core)
            .checked_mul(100_000_000)
            .and_then(|n| n.checked_mul(own))
            .map_or(u64::MAX, |n| {
                u64::try_from(n.div_ceil(world)).unwrap_or(u64::MAX)
            })
            .max(core)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameRecipe {
    pub output: String,
    pub output_units_per_batch: u64,
    pub labor_hours_per_batch: u64,
    pub inputs: BTreeMap<String, u64>,
    /// The trade's margin over cost, in basis points: `Some` under schema 8 for every private trade.
    pub margin_bps: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameNeed {
    pub key: String,
    pub basis: HouseholdNeedBasis,
    pub units_per_basis: u64,
}

/// One want of a household account: a tier, a good and a count a person or a household.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameWant {
    pub key: String,
    pub tier: WantTier,
    pub basis: HouseholdNeedBasis,
    pub units_per_basis: u64,
}

/// The national fund's terms: one share of each tax, the same in every place unless a part has its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameFundPolicy {
    pub wage_tax_share_bps: u16,
    pub operating_income_tax_share_bps: u16,
    /// Periods of its payments the fund opens with.
    pub reserve_periods: u64,
    /// K4: the fund's share of both taxes collected in a part, by the part's label. Empty: the two shares above
    /// apply everywhere.
    pub share_by_part: BTreeMap<String, u16>,
}

/// The side file's `[opening_custom]` table. `shared` deals each account the sellers of its place; the later
/// settings are read by the pace (`room_ppm`, `country_pace`) and by the table of day-one demand (`demand`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningCustom {
    pub shared: bool,
    pub room_ppm: Option<u32>,
    pub country_pace: Option<bool>,
    pub demand: Vec<DemandRow>,
    /// What each household opens with, sorted by household name; empty where the side file holds none.
    pub cash: Vec<CashRow>,
}

/// One row of the side file's cash table: the money a household opens with, in millionths of a dollar. The
/// household is named by the local name of its subject key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashRow {
    pub household: String,
    /// What the last close paid it as an owner.
    pub micros: u64,
    /// What its place's public budget pays it in support in an ordinary period above what the first pays, on top of
    /// `micros`: the budget opens with that much less.
    pub support: u64,
}

/// The products the table of day-one demand names: those households or workplaces buy, public provision left out.
pub const DEMAND_PRODUCTS: [&str; 9] = [
    "food",
    "materials",
    "consumer_goods",
    "cars",
    "utility",
    "housing",
    "household_services",
    "business_services",
    "leisure",
];

/// One row of the table of day-one demand: the units a place's households were asked for of a product.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandRow {
    pub place: String,
    pub product: String,
    pub units: u64,
}

/// K5: what the fund pays into a part's next public budget (D4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePlaceGrant {
    pub part: String,
    pub amount_per_period: Currency,
}

/// The most an own-needs program's share may be: ten times the needs. Equal to the engine's
/// `MAX_PROGRAM_SHARE_BPS` (Task 4a); Task 4 asserts the two equal at compile time.
pub const MAX_GAME_PROGRAM_SHARE_BPS: u32 = 100_000;
/// The most bytes a policy's text may hold under schema 7 and earlier.
pub const MAX_POLICY_BYTES: usize = 65_536;
/// The most bytes a policy's text may hold under schema 8 (E4): 1,048,576, what the repository allows a
/// committed file, so that a scenario's text may hold a household table.
pub const MAX_POLICY_BYTES_SCHEMA_8: usize = 1_048_576;

/// What a public program pays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameProgramTerms {
    PerPerson {
        amount_per_person: Currency,
    },
    /// "The needs in full", times `share_bps / 10_000`: each recipient its own needs a person at its own
    /// sellers' posted opening prices, worked out by the compiler (E8, Task 4).
    OwnNeeds {
        share_bps: u32,
    },
    AfterLayoff {
        wage_share_bps: u16,
        half_periods: u16,
    },
    /// What the rule `vitality/food-stamps` decides each period (ADR404). It may leave out a person without
    /// work for more than `jobless_periods` periods.
    DecidedByRule {
        jobless_periods: u16,
    },
    /// What the settler program takes out of the fund's relief to oppressed nations, paid to the Settler nation
    /// (ADR480). The rule `nation/settler-program` decides how much.
    TakenFromOppressedNations,
    /// What the county pays the owners' council for contracts, out of its police force's pay (ADR484). The rule
    /// `nation/set-aside` decides how much.
    SetAsideFromThePolice,
    /// Each dependency named is owed this sum a year, dealt over the people it opens with (ADR403).
    YearlyByDependency {
        a_year: BTreeMap<UsDependency, Currency>,
    },
}

/// Who a program pays at the opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameProgramRecipients {
    NoEarnerAtOpening,
    EarningOrResidenceAtOpening,
    CollectiveResidenceAtOpening,
    /// Whoever the program's rule names, period by period: none at the opening.
    NamedByRule,
    /// The working household of each dependency the program's terms name.
    DependencyAtOpening,
}

/// One public program of the scenario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameProgram {
    pub key: String,
    pub rank: u32,
    pub terms: GameProgramTerms,
    pub recipients: GameProgramRecipients,
}

/// An account whose money passes its three tiers buys its luxuries times `bps / 10_000`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameLuxuryScale {
    /// A domestic part's label (`<hub geoid>` or `<hub geoid>/<position>`), or a counterpart's or
    /// the dependency's key.
    pub place: String,
    pub key: HouseholdBudgetKey,
    pub bps: u32,
}

/// The food figures that fold the counties into places, written down so recipes can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameMapBasis {
    pub food_labor_hours_per_batch: u64,
    pub food_output_units_per_batch: u64,
    pub food_units_per_person: u64,
    pub food_grams_per_unit: u64,
}

/// How a scenario sets the pay of its workplaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameWages {
    /// One designed wage for every workplace: schema 7 and earlier.
    Single(Currency),
    /// The observed wage of each trade in its place: schema 8.
    Observed,
}

impl GameWages {
    /// The one wage, when the scenario has one.
    #[must_use]
    pub const fn single(self) -> Option<Currency> {
        match self {
            Self::Single(wage) => Some(wage),
            Self::Observed => None,
        }
    }
}

/// The pay of a foreign region or the dependency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameProfileWage {
    /// A designed wage per hour: schema 7 and earlier.
    PerHour(Currency),
    /// A designed fraction of the United States wage, in basis points: schema 8.
    FractionOfUnitedStates {
        /// Basis points of the United States wage, in `1..=10_000`.
        bps: u16,
    },
}

/// Statistical source population is not itself a labor-force observation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameProfile {
    pub participation_bps: u16,
    pub opening_employment_bps: u16,
    pub persons_per_household: u64,
    pub wage: GameProfileWage,
    pub price_scale_bps: u16,
    /// A buyer of this region's share bought from the United States, by product key: `Some` exactly
    /// under schema 8.
    pub export_bps: Option<BTreeMap<String, u16>>,
    /// The region's own ages, births and deaths: `Some` exactly under schema 8.
    pub lives: Option<GameLives>,
    /// `Ord` order of the scenario's trades (ten or twelve rows), independent of ownership or class.
    pub function_weights_bps: Vec<u16>,
}

/// Designed ownership exposure among historical household-earnings margins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameHouseholdPolicy {
    pub private_owner_households_bps: u16,
    /// The share of earning households in the better-paid account; `Some` only under schema 8.
    pub next_forty_households_bps: Option<u16>,
}

/// Designed rates and budget commitments; payments still require actual funds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameFinancialPolicy {
    pub wage_tax_bps: u16,
    pub operating_income_tax_bps: u16,
    pub private_distribution_bps: u16,
    pub reserve_food_support_periods: u64,
    pub cross_border_ownership_bps: u16,
}

/// Designed resident time commitments; neither wages nor political consent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameHouseholdTimePolicy {
    pub hours_per_eligible_person: u64,
    pub ordinary_protected_hours_per_household: u64,
    pub ordinary_provisioning_hours_per_household: u64,
    pub collective_protected_hours_per_person: u64,
    pub collective_provisioning_hours_per_person: u64,
    /// `Some` exactly under schema 7 and earlier: under schema 8 a region's own ages say it.
    pub external_eligible_persons_bps: Option<u16>,
    pub unmet_hours_per_unit: BTreeMap<String, u64>,
    /// The hours a period that surveys find an adult works unpaid at home; none where the scenario writes no
    /// surveys, and then every household gives `ordinary_provisioning_hours_per_household`.
    pub unpaid_work: Option<GameUnpaidWork>,
}

/// Unpaid work at home as time-use surveys count it (ADR461), in whole hours a period for each eligible person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameUnpaidWork {
    /// In the counties, and in the dependencies, which have no survey of their own.
    pub at_home: u64,
    /// In each region abroad.
    pub abroad: BTreeMap<ForeignCounterpart, u64>,
}

impl GameUnpaidWork {
    /// The hours of one eligible person at `location`.
    #[must_use]
    pub fn hours_at(&self, location: EconomicLocation) -> Option<u64> {
        match location {
            EconomicLocation::County(_) | EconomicLocation::Dependency(_) => Some(self.at_home),
            EconomicLocation::Foreign(region) => self.abroad.get(&region).copied(),
        }
    }
}

/// Finite productive use and installation requirements, independent of the horizon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEquipmentPolicy {
    pub machines: GameMachines,
    pub installation_hours_per_unit: u64,
    pub installation_inputs: BTreeMap<String, u64>,
    pub installation_workforce_hours_bps: u16,
    pub expansion_earnings_fraction_bps: u16,
}

/// Machines of the scenario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameMachines {
    /// Schema 7 and earlier.
    Batches {
        batches_per_unit_per_period: u64,
        service_batches_per_unit: u64,
        opening_remaining_service_bps: [u16; 4],
    },
    /// Schema 8: workers per machine by trade, and each trade's machine life in periods: its IRS class life
    /// (ADR371).
    Workers {
        workers_per_machine: BTreeMap<EconomicFunction, u64>,
        life_periods: BTreeMap<EconomicFunction, u64>,
    },
}

/// Disjoint fixed person pools; no jobs are converted into additional people.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResidentOpeningCounts {
    pub persons: u64,
    pub households: u64,
    pub employed: u64,
    pub reserve: u64,
    pub inactive: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NationalGamePolicyError {
    Grain(NationalGrainError),
    Syntax,
    Bounds,
    Evidence,
    Shape,
    Commodity(String),
    Recipe(String),
    HouseholdNeed(String),
    Profile(String),
    Location,
    Arithmetic,
}

impl std::fmt::Display for NationalGamePolicyError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "national game policy refused: {self:?}")
    }
}

impl std::error::Error for NationalGamePolicyError {}

impl NationalGamePolicy {
    /// The published ages, births and deaths of a region abroad or a dependency; `None` for a county, whose
    /// ages are captured, and under schema 7 and earlier.
    #[must_use]
    pub fn lives(&self, location: EconomicLocation) -> Option<&GameLives> {
        match location {
            EconomicLocation::County(_) => None,
            EconomicLocation::Foreign(counterpart) => {
                self.counterparts.get(&counterpart)?.lives.as_ref()
            }
            EconomicLocation::Dependency(_) => self.dependency.lives.as_ref(),
        }
    }

    /// Decode the singular captured policy; never reads a current filesystem path.
    /// # Errors
    /// Refuses unsupported versions, missing declarations, ambiguous units and overflow.
    pub fn from_captured_bytes(bytes: &[u8]) -> Result<Self, NationalGamePolicyError> {
        if bytes.len() > MAX_POLICY_BYTES_SCHEMA_8 {
            return Err(NationalGamePolicyError::Bounds);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| {
            if bytes.len() > MAX_POLICY_BYTES {
                NationalGamePolicyError::Bounds
            } else {
                NationalGamePolicyError::Syntax
            }
        })?;
        Self::parse(text)
    }

    /// Decode authoring text using the same strict admission as saved captures.
    /// # Errors
    /// Refuses unknown fields, invalid prices, false evidence and unsupported service dependencies.
    pub fn parse(source: &str) -> Result<Self, NationalGamePolicyError> {
        admission::parse(source)
    }
}

impl GameProfile {
    /// Allocate this explicitly Designed fixed workforce within the supplied persons.
    /// # Errors
    /// Refuses a zero population or unrepresentable current-period person-hours.
    pub fn opening_counts(
        &self,
        persons: u64,
    ) -> Result<ResidentOpeningCounts, NationalGamePolicyError> {
        if persons == 0
            || self.persons_per_household == 0
            || !(1..=10_000).contains(&self.participation_bps)
            || self.opening_employment_bps > 10_000
        {
            return Err(NationalGamePolicyError::Profile(
                "invalid resident or workforce control".to_owned(),
            ));
        }
        let force =
            u64::try_from(u128::from(persons) * u128::from(self.participation_bps) / 10_000)
                .map_err(|_| NationalGamePolicyError::Arithmetic)?;
        let employed =
            u64::try_from(u128::from(force) * u128::from(self.opening_employment_bps) / 10_000)
                .map_err(|_| NationalGamePolicyError::Arithmetic)?;
        // A future compiler cannot accept a population whose largest allowed
        // 28-day work schedule could overflow its u64 labor-time accounts.
        force
            .checked_mul(28 * 24)
            .ok_or(NationalGamePolicyError::Arithmetic)?;
        Ok(ResidentOpeningCounts {
            persons,
            households: persons.div_ceil(self.persons_per_household),
            employed,
            reserve: force
                .checked_sub(employed)
                .ok_or(NationalGamePolicyError::Arithmetic)?,
            inactive: persons
                .checked_sub(force)
                .ok_or(NationalGamePolicyError::Arithmetic)?,
        })
    }
}

impl GamePrice {
    /// Apply a captured common-currency price scale, rounded to exact micro-units.
    /// This changes an opening offer, not an exchange rate or a population source.
    /// # Errors
    /// Refuses zero scale, invalid prices or arithmetic overflow.
    pub fn scaled(&self, scale_bps: u16) -> Result<Self, NationalGamePolicyError> {
        let scale = |price: Currency| {
            let product = price
                .micro_units()
                .checked_mul(i128::from(scale_bps))
                .ok_or(NationalGamePolicyError::Arithmetic)?;
            let micros = babylon_kernel::currency::round_half_even_div(product, 10_000);
            if micros <= 0 {
                return Err(NationalGamePolicyError::Profile(
                    "invalid price scale".to_owned(),
                ));
            }
            Ok(Currency::from_micro_units(micros))
        };
        if scale_bps == 0
            || self.minimum.micro_units() <= 0
            || self.step.micro_units() <= 0
            || self.minimum > self.opening
            || self.opening > self.maximum
        {
            return Err(NationalGamePolicyError::Profile(
                "invalid price scale".to_owned(),
            ));
        }
        Ok(Self {
            opening: scale(self.opening)?,
            minimum: scale(self.minimum)?,
            maximum: scale(self.maximum)?,
            step: scale(self.step)?,
        })
    }
}

/// Captured trade sourcing and coarse journey conventions, not observed flows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameMarketPolicy {
    pub procurement: GameProcurement,
    /// What a household buys first and last; `Some` only under schema 8.
    pub paying_order: Option<Vec<String>>,
    pub journey_timing: GameJourneyTiming,
    pub service_reach: GameServiceReach,
}

/// How much of each storable good a buyer may take from abroad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameProcurement {
    /// One cap for every good and both directions: schema 7 and earlier.
    Single(u16),
    /// Schema 8: a domestic buyer's share bought abroad, by product key, and for a good whose real sellers are named
    /// each region's part of that share, in basis points.
    ByProduct {
        import_bps: BTreeMap<String, u16>,
        origins: BTreeMap<String, BTreeMap<ForeignCounterpart, u16>>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameJourneyTiming {
    SlowestProfile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameServiceReach {
    SameStateOrOwnCounterpart,
}

/// Designed counted subset of Wayne's no-earner nonowner households.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameHouseholdSupportClaimant {
    pub county: CountyGeoid,
    pub households: u64,
    pub reserve_persons: u64,
}

/// Designed City PD terms: its positions, sourced, and the visits its appropriation pays for.
/// The wage is the scenario's wage and the payroll is worked out from it, never written here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameCityPdPolicy {
    pub positions: u64,
    pub positions_source: String,
    pub visits_per_period: u64,
    pub visit_hours: u64,
    /// The detention act's terms, where the content authors them; a campaign without them does
    /// not play the act.
    pub detention: Option<GameDetentionPolicy>,
}

/// The forces above City PD that the content authors (ADR347 B.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameForces {
    /// `[state_police]`: the Michigan State Police.
    pub state_police: Option<GameForcePolicy>,
    /// `[federal_force]`: the federal force.
    pub federal_force: Option<GameForcePolicy>,
}

/// A force above City PD (ADR347 B.1): its sourced positions and its detention terms. The wage
/// and the payroll are worked out from the opening, never written here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameForcePolicy {
    /// The state force's Observed positions, or the national positions of which the federal
    /// force takes Michigan's share of persons.
    pub positions: u64,
    pub positions_source: String,
    /// The force's paid hours one detention takes, priced at the force's hourly wage.
    pub detention_hours: u64,
    /// The periods of a detained member's hours that support pays for; None where the force
    /// allows no support.
    pub detention_support_periods: Option<u64>,
}

/// Designed terms of City PD's detention act (ADR344 R1, PER-385), which the Director approved by
/// card on 2026-12-10 07:27Z. The money is worked out from the wages and never written here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameDetentionPolicy {
    /// The force's paid hours one detention takes, priced at the force's hourly wage.
    pub force_hours: u64,
    /// The periods of the detained member's lost hours that support pays for, at the going wage
    /// of the member's county.
    pub support_periods: u64,
}

/// Designed county review terms: the first session, what a session and a bringing cost in hours,
/// and the names of the administration and the two bodies that come to it. The price of a unit is
/// worked out from the opening and never written here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameCountyReviewPolicy {
    pub county: CountyGeoid,
    pub first_session_period: u64,
    pub session_hours: u64,
    pub bring_hours: u64,
    pub administration_label: String,
    pub claimants_body_label: String,
    pub aid_body_label: String,
}

/// The county's government (`[county_government]`, ADR364; elections and government design, F.3 step 0): one
/// body, the county's legislature, and when it is elected. Each number is Observed and names its source in the
/// table; the calendar's periods are Derived from them and the Designed opening.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameCountyGovernmentPolicy {
    /// The county the body governs: the county review's, whose roster is counted.
    pub county: CountyGeoid,
    /// The body's seats and the share that overrides the executive's veto.
    pub terms: BodyTerms,
    /// When the body is elected: every term after the last election before the game.
    pub calendar: CountyElectionCalendar,
    /// What a candidate pays to file, not refunded.
    pub filing_fee: Currency,
    /// The body's parties, its lines as the game opens and the signatures a qualifying petition needs
    /// (design B.9.1, B.9.2, F.3 step 10). `None` when the table writes none: then no seat has a line and no
    /// primary is held.
    pub parties: Option<PartyTerms>,
}

/// Captured Designed gift terms; ordinary market prices remain independent.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameAidPolicy {
    pub evidence_class: String,
    pub donor_actor: u64,
    pub local_recipient_actor: u64,
    pub remote_recipient_actor: u64,
    pub donor_contributor_id: u64,
    pub local_recipient_contributor_id: u64,
    pub remote_recipient_contributor_id: u64,
    pub organization_opening_cash_micros: i128,
    pub maximum_cash_micros: i128,
    pub initial_food_quantity: u64,
    pub initial_cash_micros: i128,
    pub local_cash_receiving_consent: OrganizerGiftConsent,
    pub remote_cash_receiving_consent: OrganizerGiftConsent,
    pub fulfillment_hours_per_unit: u64,
    pub maximum_quantity: u64,
}

/// Authored reader of the public workplace visitor log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VenueLogReader {
    ControlledOrganizer,
    WorkplaceCommittee,
}

/// Designed political consent and time promises; actual supply remains household time.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameOrganizerPolicy {
    pub hearing: Option<GameHearingPolicy>,
    /// The organization's internal life (PER-401); a text written before it holds none.
    pub organization: Option<GameOrganizationPolicy>,
    /// Agitation's two hexes and its hours (PER-56); a text written before it holds none.
    pub agitation: Option<GameAgitationPolicy>,
    /// The organization plays the doctrine tree (PER-403); a text written before it holds none.
    pub doctrine: Option<GameDoctrinePolicy>,
    pub local_report_sharing: GamePartnerReportSharing,
    pub remote_report_sharing: GamePartnerReportSharing,
    pub evidence_class: String,
    pub venue_log_reader: VenueLogReader,
    pub organization_label: String,
    pub workplace_partner_label: String,
    pub neighborhood_partner_label: String,
    pub local_partner_label: String,
    pub remote_partner_label: String,
    pub contributor_hours_cap: u64,
    pub inquiry_hours: u64,
    pub contact_hours: u64,
    pub partner_response_hours: u64,
    pub aid_coordination_hours: u64,
    pub initial_agreement_through_period: u64,
    pub contact_renewal_periods: u64,
    pub local_receiving_consent: OrganizerGiftConsent,
    pub remote_receiving_consent: OrganizerGiftConsent,
    pub collection_cash_consent: OrganizerGiftConsent,
    pub collection_initial_cash_micros: i128,
    pub collection_maximum_cash_micros: i128,
    pub collection_protected_cash_floor_micros: i128,
    pub collection_hours: u64,
    pub workplace_policy: OrganizerPartnerPolicy,
    pub neighborhood_policy: OrganizerPartnerPolicy,
    pub local_policy: OrganizerPartnerPolicy,
    pub remote_policy: OrganizerPartnerPolicy,
}

/// Designed terms of the organization's internal life (PER-401).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameOrganizationPolicy {
    pub evidence_class: String,
    /// The hours a period the organization assigns each cadre and supporter.
    pub member_assignment_hours: u64,
    /// The organizer hours a meeting spends to struggle over one liberal act.
    pub struggle_hours_per_item: u64,
    /// The slides of one member at which the meeting names split pressure.
    pub split_threshold: u32,
    /// Designed (Amendment AO, ADR363 R2): the hours a period each member household of a slice gives to contacts
    /// at its own workplace; nothing where the section writes none.
    #[serde(default)]
    pub member_contact_hours: u64,
    /// Designed (Amendment AO, ADR363 R2): the hours of members' contact that reach one household; written
    /// exactly where `member_contact_hours` is.
    #[serde(default)]
    pub member_contact_cost_hours: u64,
}

/// The organization plays the doctrine tree (PER-403; the Director's card of 2026-12-11): it declares a
/// line, pays its upkeep, and takes agitation and the strike only once a held node opens them. The
/// tree's costs are the authored catalog, so the section writes no number.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameDoctrinePolicy {
    pub evidence_class: String,
}

/// Designed terms of agitation (PER-56): where the organization is, and what one act costs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameAgitationPolicy {
    pub evidence_class: String,
    /// The H3 resolution-7 cell the workplace stands in, as its 15 lowercase hexadecimal digits.
    pub workplace_cell: String,
    /// The H3 resolution-7 cell the members live in, written the same way.
    pub neighbourhood_cell: String,
    /// The organizer hours one act of agitation costs.
    pub agitation_hours: u64,
    /// The district of the county's body the neighbourhood hex votes in, numbered from 1 (ADR364 R4): where a
    /// canvass and the members' doors land. Written only in a game whose county holds elections, and read only
    /// with its `[county_government]`.
    #[serde(default)]
    pub neighbourhood_district: Option<u16>,
}

impl GameAgitationPolicy {
    /// The H3 resolution of the game's hex.
    const RESOLUTION: u8 = 7;

    /// The two hexes as H3 cell indices, workplace first. `None` unless both are written as cells of
    /// the game's resolution and differ.
    #[must_use]
    pub fn cells(&self) -> Option<(u64, u64)> {
        let cell = |text: &str| {
            text.parse::<H3CellId>()
                .ok()
                .filter(|cell| cell.resolution() == Self::RESOLUTION)
                .map(H3CellId::as_u64)
        };
        let pair = (cell(&self.workplace_cell)?, cell(&self.neighbourhood_cell)?);
        (pair.0 != pair.1).then_some(pair)
    }
}

/// Designed membership instructions for one relief hearing. Settlement grants review access.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameHearingPolicy {
    pub evidence_class: String,
    pub county_geoid: String,
    pub period: u64,
    pub review_period: u64,
    pub claimant_label: String,
    pub claimant_claim: String,
    pub partner_claim: String,
    pub attendance_hours: u64,
    pub claimant_mandate: OrganizerHearingMandate,
    pub partner_mandate: OrganizerHearingMandate,
    pub claimant_delegation: OrganizerHearingDelegation,
    pub partner_delegation: OrganizerHearingDelegation,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GamePartnerReportSharing {
    pub evidence_class: OrganizerSharingBasis,
    pub food: Vec<String>,
    pub essential_services: Vec<String>,
    pub participation_time: bool,
}
