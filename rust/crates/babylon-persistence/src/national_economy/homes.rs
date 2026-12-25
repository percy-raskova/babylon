//! A county's homes at the opening (ADR430): its renters, its landlords with their books, and who owns them.
//! Derived from the captured `[homes]` table and the opening's own households, so every capture of the same
//! sources has the same homes.
//!
//! Every rented home opens in the top tenth, as the Director ruled: a landlord belongs to the county's two
//! groups of owner households, by their count. They open with the rent of the period before in hand, and a
//! landlord with a reserve of its own (ADR433).

use super::companies::{CompanyBand, CompanyCapture};
use super::identity::NATIONAL_SCENARIO_ID;
use super::policy::{GameHomeLoans, GameOwnedHomes, GameWithoutHomes};
use super::{GameHomesPolicy, NationalOpeningError};
use crate::economic_catalog::{EconomicHouseholdSeed, EconomicOpening};
use crate::national_household_allocation::HouseholdBudgetKey;
use babylon_bsl::scenario_seed::{HyperedgeSeed, MemberSeed, NodeSeed, SeedAttribute, SeedValue};
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    self as engine, AccountId, CashAccount, CompanyId, FinalDemandPrincipalId, HomeLoanTerms,
    HomeLoans, HomeOwners, HomeStake, HomesTerms, HomesWaiting, InstitutionLocation,
    OrganizationAccountId,
};
use babylon_practice_contract::{
    OrganizerCountyLandlord, OrganizerCountyLender, OrganizerDoorTerms,
};
use babylon_tick::homes::{
    self, AFTER_COUNTS, COURT_COUNTS, EARNS, EQUITY, EQUITY_BEFORE, HOLDERS, HOME_LOAN,
    HOME_MARKET, HOUSING_COURT, LANDLORD, LANDLORD_COUNTS, LANDLORD_MONEY, LATE, LOAN_COUNTS,
    LOAN_MONEY, MARKET_COUNTS, MORTGAGE, OWNED_HOMES, PRICE, REDEEMING, SHARE, SPREAD,
    STAKE_COUNTS, STRIKE_END, TENANCY, TENANCY_COUNTS, TENANCY_MONEY, UNHOUSED, WORTH,
};
use std::collections::BTreeMap;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, NationalOpeningError>;

/// The name of the node of the court that hears the county's cases for possession.
pub const COURT_NODE: &str = "housing-court-26163";

/// The start of every landlord's node name; its key follows.
pub const LANDLORD_PREFIX: &str = "landlord-";

/// One landlord as the game opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandlordOpening {
    /// Its node's name.
    pub name: String,
    pub company: bool,
    pub homes: u64,
    /// The homes let, by household group.
    pub tenants: Vec<(FinalDemandPrincipalId, u64)>,
    pub rent: Currency,
    pub mortgage: Currency,
    pub cash: Currency,
    /// Of its homes, those closed to anyone with a record of a removal, in basis points.
    pub closed_bps: u64,
}

/// A county's homes as the game opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomesOpening {
    pub county_fips: u64,
    pub terms: HomesTerms,
    pub floor_rent: Currency,
    /// Each group's households that own their home.
    pub owned: BTreeMap<FinalDemandPrincipalId, u64>,
    /// Each group's households without a home.
    pub waiting: BTreeMap<FinalDemandPrincipalId, HomesWaiting>,
    pub landlords: Vec<LandlordOpening>,
    /// The owner groups of the landlords and their shares.
    pub owners: Vec<(FinalDemandPrincipalId, u64)>,
    /// The company the mortgages are owed to: finance sits in the country's largest business-services company.
    pub lender: CompanyId,
    pub market: MarketOpening,
    pub loans: Vec<LoansOpening>,
}

/// What a home costs as the game opens, and the figures of its loans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarketOpening {
    pub terms: HomeLoanTerms,
    pub price: Currency,
    /// What a home to let asks past the least a landlord must get for one.
    pub earns: Currency,
    /// The periods of that rent the price is worth, in ten-thousandths.
    pub rent_periods_bps: u64,
}

/// One household group's homes with a loan as the game opens, every one of them square with its lender.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoansOpening {
    pub principal: FinalDemandPrincipalId,
    pub homes: u64,
    pub owed: Currency,
    pub borrowed: Currency,
    pub payment: Currency,
    pub soonest: u64,
    pub latest: u64,
}

fn share(amount: i128, part: u64, whole: u64) -> Result<i128> {
    amount
        .checked_mul(i128::from(part))
        .map(|product| product / i128::from(whole.max(1)))
        .ok_or(NationalOpeningError::Arithmetic)
}

fn bps(count: u64, share: u64) -> Result<u64> {
    let part = u128::from(count) * u128::from(share) / 10_000;
    u64::try_from(part).map_err(|_| NationalOpeningError::Arithmetic)
}

/// The county's homes, with each landlord's accounts opened out of its owners' money.
///
/// # Errors
/// `Policy` for a table that names no renters, more named homes than are rented, or a county with no owner
/// households; `Companies` never; `Arithmetic` on overflow.
pub(super) fn wire(
    opening: &mut EconomicOpening,
    keys: &BTreeMap<FinalDemandPrincipalId, HouseholdBudgetKey>,
    companies: Option<&CompanyCapture>,
    policy: Option<&GameHomesPolicy>,
) -> Result<Option<HomesOpening>> {
    let Some(policy) = policy else {
        return Ok(None);
    };
    let location = EconomicLocation::domestic_county(policy.county)
        .map_err(|_| NationalOpeningError::Policy)?;
    let lender = companies
        .and_then(|capture| {
            capture.companies.iter().find(|row| {
                row.key.function == EconomicFunction::BusinessServices
                    && row.key.band == CompanyBand::FirstNational
            })
        })
        .ok_or(NationalOpeningError::Policy)?
        .key
        .id();
    let (mut renters, mut owners, mut owned) = (Vec::new(), Vec::new(), BTreeMap::new());
    let mut waiting = BTreeMap::new();
    let mut borrowers = Vec::new();
    let mut used = 0;
    for household in opening
        .households
        .iter()
        .filter(|row| row.location == location && !carved(&row.subject))
    {
        let key = keys
            .get(&household.principal_id)
            .ok_or(NationalOpeningError::Identity)?;
        let Some(rent) = policy.renters_bps.get(key.label()) else {
            continue;
        };
        used += 1;
        // The home counts are of households with a home: those without one are not in them.
        let without = without_a_home(&policy.without, key.label(), household)?;
        let homed = household.households - without.all();
        waiting.insert(household.principal_id, without);
        let rented = bps(homed, *rent)?;
        renters.push((household.principal_id, rented));
        let own = homed - rented;
        owned.insert(household.principal_id, own);
        if let Some(loans) = policy.owned.loans.get(key.label()) {
            borrowers.push(borrow(&policy.owned, *loans, household.principal_id, own)?);
        }
        if key.owner_exposure() {
            owners.push((household.principal_id, household.households));
        }
    }
    if used != policy.renters_bps.len() || owners.is_empty() {
        return Err(NationalOpeningError::Policy);
    }
    let mut terms = policy.terms;
    terms.after.beds = waiting.values().map(|row| row.shelter).sum();
    let without: u64 = waiting.values().map(HomesWaiting::all).sum();
    let will_house = bps(without, policy.without.other_causes_bps)?;
    let landlords = landlords(policy, &renters, will_house)?;
    hand_over_rent(opening, &owners, &landlords)?;
    for landlord in &landlords {
        for (account, cash) in [
            (account(&landlord.name), landlord.cash),
            (
                strike_account(&landlord.name),
                Currency::from_micro_units(0),
            ),
        ] {
            opening.institutional_cash.push(CashAccount {
                id: AccountId::Organization(account),
                cash,
            });
            opening.institutions.locations.push(InstitutionLocation {
                account: AccountId::Organization(account),
                location,
            });
        }
    }
    Ok(Some(HomesOpening {
        county_fips: policy
            .county
            .as_str()
            .parse()
            .map_err(|_| NationalOpeningError::Identity)?,
        terms,
        floor_rent: policy.floor_rent,
        owned,
        waiting,
        landlords,
        owners,
        lender,
        market: market(policy)?,
        loans: borrowers,
    }))
}

/// A group's households without a home as the game opens: its share of the people counted, in households of the
/// group's own size. How long they have waited isn't counted, so the wait starts at the opening.
fn without_a_home(
    policy: &GameWithoutHomes,
    label: &str,
    group: &EconomicHouseholdSeed,
) -> Result<HomesWaiting> {
    let part = policy.groups_bps.get(label).copied().unwrap_or(0);
    let households = |people: u64| -> Result<u64> {
        let count = u128::from(bps(people, part)?) * u128::from(group.households)
            / u128::from(group.persons.max(1));
        u64::try_from(count).map_err(|_| NationalOpeningError::Arithmetic)
    };
    let (shelter, outside) = (households(policy.sheltered)?, households(policy.outside)?);
    let mut waiting = HomesWaiting {
        shelter,
        outside,
        ..HomesWaiting::default()
    };
    waiting.since[0] = households(policy.staying)? + shelter + outside;
    // Half of those without money find it in a period and then save for one, so a steady wait has one in three
    // saving; without it nobody would find a home in the first two periods.
    waiting.saving[0] = waiting.since[0] / 3;
    if waiting.all() > group.households {
        return Err(NationalOpeningError::Policy);
    }
    Ok(waiting)
}

/// What a home costs, and how long a rent it has been worth as the game opens.
fn market(policy: &GameHomesPolicy) -> Result<MarketOpening> {
    let earns = policy.rent.micro_units() - policy.floor_rent.micro_units();
    let periods = policy
        .owned
        .price
        .micro_units()
        .checked_mul(10_000)
        .map(|worth| worth / earns.max(1))
        .ok_or(NationalOpeningError::Arithmetic)?;
    Ok(MarketOpening {
        terms: policy.owned.terms,
        price: policy.owned.price,
        earns: Currency::from_micro_units(earns),
        rent_periods_bps: u64::try_from(periods).map_err(|_| NationalOpeningError::Arithmetic)?,
    })
}

/// What a loan with `periods` payments left owes, for each count from one: the payments' worth today at the loan's
/// own interest.
fn worth_of_payments(owned: &GameOwnedHomes, periods: u64) -> Result<Vec<i128>> {
    const BILLION: i128 = 1_000_000_000;
    let mut worth = 0_i128;
    let mut rows = Vec::new();
    for _ in 0..periods {
        worth = worth
            .checked_add(owned.payment.micro_units())
            .and_then(|sum| sum.checked_mul(BILLION))
            .map(|sum| sum / (BILLION + i128::from(owned.terms.rate)))
            .ok_or(NationalOpeningError::Arithmetic)?;
        rows.push(worth);
    }
    Ok(rows)
}

/// The loans of a group that owns `own` homes: as many end in each period from the soonest to the latest.
fn borrow(
    owned: &GameOwnedHomes,
    loans: GameHomeLoans,
    principal: FinalDemandPrincipalId,
    own: u64,
) -> Result<LoansOpening> {
    let homes = bps(own, loans.share_bps)?;
    let worth = worth_of_payments(owned, owned.term_periods)?;
    let at = |periods: u64| {
        usize::try_from(periods)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .ok_or(NationalOpeningError::Policy)
    };
    let left = worth
        .get(at(loans.soonest)?..=at(loans.latest)?)
        .ok_or(NationalOpeningError::Policy)?;
    let ages = loans.latest - loans.soonest + 1;
    let first = worth.last().copied().ok_or(NationalOpeningError::Policy)?;
    Ok(LoansOpening {
        principal,
        homes,
        owed: Currency::from_micro_units(share(left.iter().sum(), homes, ages)?),
        borrowed: Currency::from_micro_units(share(first, homes, 1)?),
        payment: owned.payment,
        soonest: loans.soonest,
        latest: loans.latest,
    })
}

/// The name of a place's market of homes, which its lenders are known by.
fn market_name(county: &str) -> String {
    format!("home-market-{county}")
}

/// What it takes to hold a door in the county and to take a household in; none where it keeps no homes.
#[must_use]
pub fn county_doors(policy: Option<&GameHomesPolicy>) -> Option<OrganizerDoorTerms> {
    policy.map(|homes| OrganizerDoorTerms {
        officer_hours: homes.terms.officer_hours,
        neighbor_hours: homes.terms.neighbor_hours,
        host_hours: homes.terms.after.host_hours,
    })
}

/// The lenders the county's owners owe, for the organization's record.
#[must_use]
pub fn county_lender(policy: Option<&GameHomesPolicy>) -> Option<OrganizerCountyLender> {
    let policy = policy?;
    let key = StableElementKey::Node {
        scenario: NATIONAL_SCENARIO_ID.to_owned(),
        local_name: market_name(policy.county.as_str()),
    };
    Some(OrganizerCountyLender {
        lender: homes::landlord_actor(&key)?,
        label: policy.owned.lender_label.clone(),
    })
}

/// The game's own few households, carved out of a group for the organization's members, are no renters' pool.
fn carved(subject: &StableElementKey) -> bool {
    !matches!(subject, StableElementKey::Node { local_name, .. } if local_name.starts_with("household-"))
}

/// The county's landlords by name, for the organization's record: each named one, and each kind of the many small
/// ones as one row no act may name.
#[must_use]
pub fn county_landlords(policy: Option<&GameHomesPolicy>) -> Vec<OrganizerCountyLandlord> {
    let Some(policy) = policy else {
        return Vec::new();
    };
    let named = policy
        .landlords
        .iter()
        .map(|row| (&row.key, &row.label, false));
    let pools = policy.pools.iter().map(|row| (&row.key, &row.label, true));
    let mut rows: Vec<OrganizerCountyLandlord> = named
        .chain(pools)
        .filter_map(|(key, label, many)| {
            let key = StableElementKey::Node {
                scenario: NATIONAL_SCENARIO_ID.to_owned(),
                local_name: format!("{LANDLORD_PREFIX}{key}"),
            };
            Some(OrganizerCountyLandlord {
                landlord: homes::landlord_actor(&key)?,
                label: label.clone(),
                many,
            })
        })
        .collect();
    rows.sort_by_key(|row| row.landlord);
    rows
}

fn account(name: &str) -> OrganizationAccountId {
    homes::landlord_account(NATIONAL_SCENARIO_ID, name)
}

fn strike_account(name: &str) -> OrganizationAccountId {
    homes::strike_account(NATIONAL_SCENARIO_ID, name)
}

/// Every landlord, the named ones first: each lets its homes to the groups in proportion to their renters. The pools
/// also hold the homes that the `will_house` households without one, whom nobody replaces, are going to take.
fn landlords(
    policy: &GameHomesPolicy,
    renters: &[(FinalDemandPrincipalId, u64)],
    will_house: u64,
) -> Result<Vec<LandlordOpening>> {
    let to_let = 10_000 - policy.empty_bps;
    let mut left: Vec<u64> = renters.iter().map(|(_, homes)| *homes).collect();
    let mut rows = Vec::new();
    let mut add = |key: &str, terms: (bool, bool), homes: u64, rent: Currency, let_to: Vec<u64>| {
        let let_homes: u64 = let_to.iter().sum();
        let rents = rent
            .micro_units()
            .checked_mul(i128::from(let_homes))
            .ok_or(NationalOpeningError::Arithmetic)?;
        let mortgage = share(rents, policy.mortgage_bps, 10_000)?;
        let cash = mortgage
            .checked_mul(i128::from(policy.reserve_periods))
            .ok_or(NationalOpeningError::Arithmetic)?;
        let (company, mortgaged) = terms;
        rows.push(LandlordOpening {
            name: format!("{LANDLORD_PREFIX}{key}"),
            company,
            homes,
            tenants: renters
                .iter()
                .map(|(group, _)| *group)
                .zip(let_to)
                .collect(),
            rent,
            mortgage: Currency::from_micro_units(if mortgaged { mortgage } else { 0 }),
            cash: Currency::from_micro_units(cash),
            closed_bps: policy.without.closed_bps,
        });
        Ok::<_, NationalOpeningError>(())
    };
    for row in &policy.landlords {
        let let_homes = bps(row.homes, to_let)?;
        let let_to = engine::apportion_homes(let_homes, &left);
        if let_to.iter().sum::<u64>() != let_homes {
            return Err(NationalOpeningError::Policy);
        }
        for (left, homes) in left.iter_mut().zip(&let_to) {
            *left -= homes;
        }
        add(
            &row.key,
            (row.company, row.mortgaged),
            row.homes,
            row.rent,
            let_to,
        )?;
    }
    // The rest of each group's renters over the pools, by the pools' shares.
    let shares: Vec<u64> = policy.pools.iter().map(|row| row.share_bps).collect();
    let mut pooled = vec![Vec::with_capacity(left.len()); policy.pools.len()];
    for homes in &left {
        let mut rest = *homes;
        for (at, share) in shares.iter().enumerate() {
            let part = if at + 1 == shares.len() {
                rest
            } else {
                bps(*homes, *share)?
            };
            rest -= part;
            pooled[at].push(part);
        }
    }
    for (row, let_to) in policy.pools.iter().zip(pooled) {
        let let_homes: u64 = let_to.iter().sum();
        // Those who find a home and are never replaced leave as many empty as before.
        let lived_in = let_homes + bps(will_house, row.share_bps)?;
        let homes = u64::try_from(u128::from(lived_in) * 10_000 / u128::from(to_let))
            .map_err(|_| NationalOpeningError::Arithmetic)?;
        add(
            &row.key,
            (row.company, row.mortgaged),
            homes,
            policy.rent,
            let_to,
        )?;
    }
    Ok(rows)
}

/// A period's rent is on its way when the game opens, as every other income is: the owners hold what the landlords
/// took for them the period before, by the owners' shares, beside the money they open with. What a landlord keeps in
/// hand is its own (ADR433).
fn hand_over_rent(
    opening: &mut EconomicOpening,
    owners: &[(FinalDemandPrincipalId, u64)],
    landlords: &[LandlordOpening],
) -> Result<()> {
    let taken = landlords.iter().try_fold(0_i128, |sum, row| {
        let let_homes: u64 = row.tenants.iter().map(|(_, homes)| homes).sum();
        row.rent
            .micro_units()
            .checked_mul(i128::from(let_homes))
            .and_then(|rents| rents.checked_sub(row.mortgage.micro_units()))
            .and_then(|take| sum.checked_add(take))
            .ok_or(NationalOpeningError::Arithmetic)
    })?;
    let shares: u64 = owners.iter().map(|(_, share)| share).sum();
    for (owner, part) in owners {
        let household = opening
            .households
            .iter_mut()
            .find(|row| row.principal_id == *owner)
            .ok_or(NationalOpeningError::Identity)?;
        household.opening_cash = household
            .opening_cash
            .checked_add(Currency::from_micro_units(share(taken, *part, shares)?))
            .map_err(|_| NationalOpeningError::Arithmetic)?;
    }
    Ok(())
}

fn integer(field: &str, value: u64) -> Result<SeedAttribute> {
    Ok(SeedAttribute {
        field: field.to_owned(),
        value: SeedValue::Integer(
            i64::try_from(value).map_err(|_| NationalOpeningError::Arithmetic)?,
        ),
    })
}

fn money(field: &str, value: Currency) -> SeedAttribute {
    SeedAttribute {
        field: field.to_owned(),
        value: SeedValue::Currency(value),
    }
}

impl HomesOpening {
    /// What a household group's node carries: its owned homes and its households without one.
    ///
    /// # Errors
    /// `Arithmetic` for a count past its range.
    pub(crate) fn household(
        &self,
        principal: FinalDemandPrincipalId,
    ) -> Result<Vec<SeedAttribute>> {
        let Some(owned) = self.owned.get(&principal) else {
            return Ok(Vec::new());
        };
        let stake = self.stake(principal, *owned)?;
        let homes = [
            stake.paid_off,
            stake.square,
            stake.behind,
            stake.under_water,
        ];
        let waiting = self.waiting.get(&principal).copied().unwrap_or_default();
        let mut attributes = vec![
            integer(OWNED_HOMES, *owned)?,
            integer(UNHOUSED, waiting.all())?,
        ];
        for (field, value) in homes::waiting::figures(&waiting) {
            attributes.push(integer(field, value)?);
        }
        for (field, value) in STAKE_COUNTS.into_iter().zip(homes) {
            attributes.push(integer(field, value)?);
        }
        let equity = Currency::from_micro_units(stake.equity);
        attributes.extend([EQUITY, EQUITY_BEFORE].map(|field| money(field, equity)));
        Ok(attributes)
    }

    /// What a group has in the `owned` homes it opens with.
    fn stake(&self, principal: FinalDemandPrincipalId, owned: u64) -> Result<HomeStake> {
        let loans = self
            .loans
            .iter()
            .filter(|row| row.principal == principal)
            .map(|row| HomeLoans {
                square: row.homes,
                soonest: row.soonest,
                latest: row.latest,
                owed: row.owed.micro_units(),
                borrowed: row.borrowed.micro_units(),
                payment: row.payment.micro_units(),
                ..HomeLoans::default()
            })
            .collect();
        let owners = HomeOwners {
            terms: self.market.terms,
            price: self.market.price.micro_units(),
            lender: Some(self.lender),
            loans,
        };
        owners
            .stake(0, owned)
            .map_err(|_| NationalOpeningError::Arithmetic)
    }

    /// The landlords' and the court's nodes, every field written whole.
    ///
    /// # Errors
    /// `Arithmetic` for a count past its range.
    pub(crate) fn nodes(&self) -> Result<Vec<NodeSeed>> {
        let terms = self.terms;
        let figures = [
            terms.removals,
            terms.rent_share_bps,
            terms.catch_up_bps,
            terms.strike_cut_bps,
            terms.court_periods,
            terms.lender_periods,
            terms.meeting_homes,
            terms.officer_hours,
            terms.neighbor_hours,
        ];
        let after = [
            terms.after.record_periods,
            terms.after.moves_bps,
            terms.after.beds,
            terms.after.shelter_bps,
            terms.after.host_hours,
        ];
        let mut nodes = vec![NodeSeed {
            local_name: COURT_NODE.to_owned(),
            node_type: HOUSING_COURT.to_owned(),
            attributes: COURT_COUNTS
                .into_iter()
                .zip(figures)
                .chain(AFTER_COUNTS.into_iter().zip(after))
                .chain(SPREAD.into_iter().zip(terms.after.spread_bps))
                .map(|(field, value)| integer(field, value))
                .collect::<Result<_>>()?,
        }];
        nodes.push(self.market_node()?);
        for row in &self.landlords {
            let let_homes: u64 = row.tenants.iter().map(|(_, homes)| homes).sum();
            let mut attributes = LANDLORD_COUNTS
                .into_iter()
                .map(|field| {
                    let value = match field {
                        "landlord/county-fips" => self.county_fips,
                        "landlord/company" => u64::from(row.company),
                        "landlord/homes" => row.homes,
                        "landlord/let" => let_homes,
                        "landlord/empty" => row.homes - let_homes,
                        "landlord/closed-to-a-record-bps" => row.closed_bps,
                        "landlord/open-empty" => {
                            let empty = row.homes - let_homes;
                            empty - bps(empty, row.closed_bps)?
                        }
                        _ => 0,
                    };
                    integer(field, value)
                })
                .collect::<Result<Vec<_>>>()?;
            attributes.push(integer(STRIKE_END, 0)?);
            let worth = self.worth(row.rent)?;
            attributes.extend(LANDLORD_MONEY.into_iter().map(|field| {
                let value = match field {
                    "landlord/asking-rent" | "landlord/sitting-rent" => row.rent,
                    "landlord/floor-rent" => self.floor_rent,
                    "landlord/mortgage-due" => row.mortgage,
                    "landlord/reserve" | "landlord/cash" => row.cash,
                    "landlord/home-price" => self.market.price,
                    "landlord/home-worth" => worth,
                    _ => Currency::from_micro_units(0),
                };
                money(field, value)
            }));
            nodes.push(NodeSeed {
                local_name: row.name.clone(),
                node_type: LANDLORD.to_owned(),
                attributes,
            });
        }
        Ok(nodes)
    }

    /// What a home let at `rent` is worth: as many periods of it, past the floor, as the price is of a home at the
    /// county's rent.
    fn worth(&self, rent: Currency) -> Result<Currency> {
        (rent.micro_units() - self.floor_rent.micro_units())
            .max(0)
            .checked_mul(i128::from(self.market.rent_periods_bps))
            .map(|worth| Currency::from_micro_units(worth / 10_000))
            .ok_or(NationalOpeningError::Arithmetic)
    }

    /// The place's market of homes.
    fn market_node(&self) -> Result<NodeSeed> {
        let terms = self.market.terms;
        let figures = [
            self.county_fips,
            terms.rate,
            terms.late_periods,
            terms.redeem_periods,
            terms.long_redeem_periods,
            terms.mostly_owed_bps,
            self.market.rent_periods_bps,
            0,
            0,
        ];
        let mut attributes = MARKET_COUNTS
            .into_iter()
            .zip(figures)
            .map(|(field, value)| integer(field, value))
            .collect::<Result<Vec<_>>>()?;
        attributes.push(money(PRICE, self.market.price));
        attributes.push(money(EARNS, self.market.earns));
        attributes.push(money(WORTH, self.market.price));
        Ok(NodeSeed {
            local_name: market_name(&self.county_fips.to_string()),
            node_type: HOME_MARKET.to_owned(),
            attributes,
        })
    }

    /// The lender joined to the household groups with a loan from it.
    fn loan_hyperedge(
        &self,
        lender: &str,
        home: impl Fn(FinalDemandPrincipalId) -> Result<String>,
    ) -> Result<Option<HyperedgeSeed>> {
        if self.loans.is_empty() {
            return Ok(None);
        }
        let mut members = vec![MemberSeed::bare(lender)];
        for row in &self.loans {
            let mut attributes = LOAN_COUNTS
                .into_iter()
                .chain(LATE)
                .chain(REDEEMING)
                .map(|field| {
                    let value = match field {
                        "home-loan/square" => row.homes,
                        "home-loan/soonest" => row.soonest,
                        "home-loan/latest" => row.latest,
                        _ => 0,
                    };
                    integer(field, value)
                })
                .collect::<Result<Vec<_>>>()?;
            attributes.extend(LOAN_MONEY.into_iter().map(|field| {
                let value = match field {
                    "home-loan/owed" => row.owed,
                    "home-loan/borrowed" => row.borrowed,
                    "home-loan/payment" => row.payment,
                    _ => Currency::from_micro_units(0),
                };
                money(field, value)
            }));
            members.push(MemberSeed {
                local_name: home(row.principal)?,
                attributes,
            });
        }
        Ok(Some(HyperedgeSeed {
            local_name: format!("home-loan-{}", self.county_fips),
            hyperedge_type: HOME_LOAN.to_owned(),
            members,
            attributes: vec![],
        }))
    }

    /// Each landlord joined to its tenants, its owners and its lender. `home` names a household group's node.
    ///
    /// # Errors
    /// `Identity` for a group without a node; `Arithmetic` for a count past its range.
    pub(crate) fn hyperedges(
        &self,
        home: impl Fn(FinalDemandPrincipalId) -> Option<String>,
    ) -> Result<Vec<HyperedgeSeed>> {
        let home = |principal| home(principal).ok_or(NationalOpeningError::Identity);
        let mut rows = Vec::new();
        for row in &self.landlords {
            let mut tenants = vec![MemberSeed::bare(&row.name)];
            for (group, homes) in &row.tenants {
                let mut attributes = TENANCY_COUNTS
                    .into_iter()
                    .map(|field| integer(field, if field == "tenancy/homes" { *homes } else { 0 }))
                    .collect::<Result<Vec<_>>>()?;
                attributes.extend(
                    TENANCY_MONEY
                        .into_iter()
                        .map(|field| money(field, Currency::from_micro_units(0))),
                );
                tenants.push(MemberSeed {
                    local_name: home(*group)?,
                    attributes,
                });
            }
            let mut owners = vec![MemberSeed::bare(&row.name)];
            for (group, share) in &self.owners {
                owners.push(MemberSeed {
                    local_name: home(*group)?,
                    attributes: vec![integer(SHARE, *share)?],
                });
            }
            for (kind, name, members) in
                [(TENANCY, "tenancy", tenants), (HOLDERS, "holders", owners)]
            {
                rows.push(HyperedgeSeed {
                    local_name: format!("{name}-{}", row.name),
                    hyperedge_type: kind.to_owned(),
                    members,
                    attributes: vec![],
                });
            }
        }
        let lender = babylon_tick::company_graph::company_key(NATIONAL_SCENARIO_ID, self.lender);
        let StableElementKey::Node { local_name, .. } = &lender else {
            return Err(NationalOpeningError::Identity);
        };
        let mut members = vec![MemberSeed::bare(local_name)];
        members.extend(
            self.landlords
                .iter()
                .filter(|row| row.mortgage.micro_units() > 0)
                .map(|row| MemberSeed::bare(&row.name)),
        );
        if members.len() > 1 {
            rows.push(HyperedgeSeed {
                local_name: format!("mortgage-{}", self.county_fips),
                hyperedge_type: MORTGAGE.to_owned(),
                members,
                attributes: vec![],
            });
        }
        rows.extend(self.loan_hyperedge(local_name, home)?);
        Ok(rows)
    }
}
