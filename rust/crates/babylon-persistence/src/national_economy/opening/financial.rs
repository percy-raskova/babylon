//! Explicit budget and ownership opening assumptions, separate from source class.
use super::{
    fund, markets, technique, templates, ActorContext, Builder, NationalOpeningError, Result,
};
use crate::national_economy::grain::NationalGrainError;
use crate::national_economy::{NationalGamePolicy, OwnershipIssuer};
use crate::national_household_allocation::HouseholdBudgetKey;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::{EconomicFunction, QcewOwnership, TradeSet};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::PublicSpendingRule;

use crate::national_economy::grain::FinancialDomainId;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_material_circuit::{
    AccountId, CashAccount, CorridorId, DistributionPolicy, EquityCarryingValue, GoodId,
    InstitutionLocation, OwnershipClaim, PlantHeldAbroad, PlantsAbroad, PublicAllocation,
    PublicBudget, PublicDebtBorrower, PublicTransferTreatment, SiteId, TaxBasis, TaxPolicy, UnitId,
};
use babylon_tick::labour_access;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn wire(builder: &mut Builder<'_>) -> Result<()> {
    fund::check_share_table(builder)?;
    let mut reserve = BTreeMap::<(FinalDemandPrincipalId, EconomicLocation), u64>::new();
    for member in builder
        .opening
        .staffing
        .iter()
        .flat_map(|pool| &pool.members)
    {
        let count = reserve
            .entry((member.member.household_id(), member.member.residence()))
            .or_default();
        *count = count
            .checked_add(member.reserve)
            .ok_or(NationalOpeningError::Arithmetic)?;
    }
    let mut budgets = BTreeMap::<FinancialDomainId, Currency>::new();
    let accounts: Vec<_> = builder
        .opening
        .households
        .iter()
        .map(|household| (household.principal_id, household.location))
        .collect();
    for (principal, location) in accounts {
        budgets.insert(
            builder.domain(AccountId::Household(principal), location)?,
            Currency::from_micro_units(0),
        );
        push_tax(
            builder,
            AccountId::Household(principal),
            location,
            TaxBasis::WageIncome,
            Currency::from_micro_units(0),
        )?;
    }
    household_support(builder, &reserve, &mut budgets)?;
    let private_owners = private_owners(builder)?;
    let served = people_by_state(builder)?;
    let actors: Vec<_> = builder.actors.values().cloned().collect();
    let mut grants = Vec::new();
    let paid = prices_paid_abroad(builder);
    for actor in actors {
        ownership(builder, &actor, &private_owners, &served)?;
        push_tax(
            builder,
            AccountId::Site(actor.site_id),
            actor.location,
            TaxBasis::PositiveOperatingIncome,
            payroll(builder, &actor)?,
        )?;
        if actor.function == EconomicFunction::PublicProvisioning {
            let grant = public_provider_grant(builder, &actor, &paid)?;
            if grant.micro_units() > 0 {
                grants.push((
                    builder.domain(AccountId::Site(actor.site_id), actor.location)?,
                    actor.site_id,
                    grant,
                ));
            }
        }
    }
    let advances = fund::place_grants(builder, &grants)?;
    provider_grants(builder, &grants, &mut budgets)?;
    public_accounts(builder, budgets, &advances)?;
    regions_borrow_at_home(builder);
    list_plants_abroad(builder)?;
    Ok(())
}

/// Under the share market, the plants of each region abroad that owners in the counties hold themselves: a line of
/// their own on the market, named by the lane the region's goods leave by, so that a rule that shuts the lane takes
/// the line off the market.
fn list_plants_abroad(builder: &mut Builder<'_>) -> Result<()> {
    let regions: BTreeMap<SiteId, ForeignCounterpart> = builder
        .actors
        .values()
        .filter_map(|actor| match actor.location {
            EconomicLocation::Foreign(region) => Some((actor.site_id, region)),
            _ => None,
        })
        .collect();
    let opening = &mut builder.opening;
    let Some(terms) = opening
        .market_clearing
        .as_mut()
        .and_then(|policy| policy.share_market.as_mut())
    else {
        return Ok(());
    };
    let at_home: BTreeSet<AccountId> = opening
        .households
        .iter()
        .filter(|row| matches!(row.location, EconomicLocation::County(_)))
        .map(|row| AccountId::Household(row.principal_id))
        .collect();
    let mut held = BTreeMap::<CorridorId, BTreeMap<SiteId, (u64, u64)>>::new();
    for claim in &opening.institutions.ownership {
        let Some(&region) = regions.get(&claim.issuer_site_id) else {
            continue;
        };
        let (at_home_shares, all) = held
            .entry(labour_access::region_lane(region))
            .or_default()
            .entry(claim.issuer_site_id)
            .or_default();
        *all = all
            .checked_add(claim.shares)
            .ok_or(NationalOpeningError::Arithmetic)?;
        if at_home.contains(&claim.beneficiary) {
            // No more than `all`, which fits.
            *at_home_shares += claim.shares;
        }
    }
    terms.plants_abroad = held
        .into_iter()
        .map(|(lane, plants)| PlantsAbroad {
            lane,
            plants: plants
                .into_iter()
                .filter(|&(_, (shares, _))| shares > 0)
                .map(|(site, (shares, of))| PlantHeldAbroad { site, shares, of })
                .collect(),
        })
        .filter(|region| !region.plants.is_empty())
        .collect();
    Ok(())
}

/// Under public debt, each region's account abroad keeps a book and borrows from the region's own businesses,
/// every site of it but its public workplaces (ADR362 R2: a book "borrows from its own place's businesses, at
/// home and abroad alike"; ADR471 G2). It opens owing nothing, and while it owes nothing it passes on what
/// it holds beyond a period of its budget (G5). The campaign's capture adds the county's account.
fn regions_borrow_at_home(builder: &mut Builder<'_>) {
    let mut lenders = BTreeMap::<EconomicLocation, Vec<SiteId>>::new();
    for actor in builder.actors.values() {
        if matches!(actor.location, EconomicLocation::Foreign(_))
            && actor.function != EconomicFunction::PublicProvisioning
        {
            lenders
                .entry(actor.location)
                .or_default()
                .push(actor.site_id);
        }
    }
    let opening = &mut builder.opening;
    let Some(terms) = opening
        .market_clearing
        .as_mut()
        .and_then(|policy| policy.public_debt.as_mut())
    else {
        return;
    };
    for row in &opening.institutions.locations {
        let AccountId::Public(account) = row.account else {
            continue;
        };
        if let Some(mut lenders) = lenders.remove(&row.location) {
            lenders.sort_unstable();
            terms.borrowers.push(PublicDebtBorrower {
                account,
                lenders,
                passes_on: true,
            });
        }
    }
    terms.borrowers.sort_unstable_by_key(|row| row.account);
}

/// One tax row of a payer to its part's body at the scenario's rate, or at the rate of its region abroad on
/// operating income where the region has one of its own (ADR471 G3). Under schema 8 a domestic payer's rate
/// is split between its part's body and the national fund by the part's share (`fund::split_rate`).
fn push_tax(
    builder: &mut Builder<'_>,
    payer: AccountId,
    location: EconomicLocation,
    basis: TaxBasis,
    cash_floor: Currency,
) -> Result<()> {
    let rate_bps = match basis {
        TaxBasis::WageIncome => builder.policy.financial.wage_tax_bps,
        TaxBasis::PositiveOperatingIncome => match location {
            EconomicLocation::Foreign(region) => builder
                .policy
                .abroad_operating_income_tax_bps
                .get(&region)
                .copied(),
            _ => None,
        }
        .unwrap_or(builder.policy.financial.operating_income_tax_bps),
    };
    let domain = builder.domain(payer, location)?;
    let fund_share = match (&builder.policy.fund, location) {
        (Some(fund), EconomicLocation::County(_)) => Some(fund::fund_share(
            fund,
            &templates::part_label(domain),
            basis,
        )?),
        _ => None,
    };
    let (place_rate, fund_rate) =
        fund_share.map_or((rate_bps, 0), |share| fund::split_rate(rate_bps, share));
    let taxes = &mut builder.opening.institutions.taxes;
    taxes.push(TaxPolicy {
        payer,
        public_recipient: domain.public_account(),
        basis,
        rate_bps: place_rate,
        cash_floor,
    });
    if fund_rate > 0 {
        taxes.push(TaxPolicy {
            payer,
            public_recipient: fund::fund_account(),
            basis,
            rate_bps: fund_rate,
            cash_floor,
        });
    }
    Ok(())
}

/// The place pays each provider's entire operating grant at priority zero.
fn provider_grants(
    builder: &mut Builder<'_>,
    grants: &[(FinancialDomainId, SiteId, Currency)],
    budgets: &mut BTreeMap<FinancialDomainId, Currency>,
) -> Result<()> {
    for &(domain, site, amount_per_period) in grants {
        builder
            .opening
            .institutions
            .public_allocations
            .push(PublicAllocation {
                public_account: domain.public_account(),
                recipient: AccountId::Site(site),
                treatment: PublicTransferTreatment::ProviderOperatingGrant,
                priority: 0,
                amount_per_period,
            });
        add_budget(budgets, domain, amount_per_period)?;
    }
    Ok(())
}

fn public_accounts(
    builder: &mut Builder<'_>,
    budgets: BTreeMap<FinancialDomainId, Currency>,
    advances: &BTreeMap<FinancialDomainId, Currency>,
) -> Result<()> {
    let paid_ahead = super::cash::support_paid(builder)?;
    for (domain, period_cap) in budgets {
        let account = domain.public_account();
        // The opening precedes any close. Put the first period's grant here
        // from the fund's reserve. Subsequent payments fund the next period.
        let advance = advances
            .get(&domain)
            .copied()
            .unwrap_or_else(|| Currency::from_micro_units(0));
        if advance.micro_units() > 0 {
            builder
                .opening
                .institutions
                .public_allocations
                .push(PublicAllocation {
                    public_account: fund::fund_account(),
                    recipient: AccountId::Public(account),
                    treatment: PublicTransferTreatment::PlaceGrant,
                    priority: fund::PLACE_GRANT_PRIORITY,
                    amount_per_period: advance,
                });
        }
        let own = period_cap
            .checked_sub(advance)
            .map_err(|_| NationalOpeningError::Arithmetic)?;
        let reserve = super::amount(builder.policy.working_capital_periods, own)?;
        let location = domain.location;
        let held = super::sum_amount(reserve, advance)?;
        let ahead = paid_ahead
            .get(&account)
            .copied()
            .unwrap_or_else(|| Currency::from_micro_units(0));
        let cash = held
            .checked_sub(ahead)
            .ok()
            .filter(|left| left.micro_units() >= 0)
            .ok_or_else(|| NationalOpeningError::SupportOverBudget(location.to_string()))?;
        builder.opening.institutional_cash.push(CashAccount {
            id: AccountId::Public(account),
            cash,
        });
        builder
            .opening
            .institutions
            .locations
            .push(InstitutionLocation {
                account: AccountId::Public(account),
                location,
            });
        builder
            .opening
            .institutions
            .public_budgets
            .push(PublicBudget {
                public_account: account,
                period_cap,
                cash_floor: Currency::from_micro_units(0),
                rule: PublicSpendingRule::CappedInOrder,
            });
    }
    Ok(())
}

fn household_support(
    builder: &mut Builder<'_>,
    reserves: &BTreeMap<(FinalDemandPrincipalId, EconomicLocation), u64>,
    budgets: &mut BTreeMap<FinancialDomainId, Currency>,
) -> Result<()> {
    let policy = &builder.policy.financial;
    if policy.reserve_food_support_periods == 0 {
        return Ok(());
    }
    for ((principal, location), persons) in reserves {
        let scale = scale(builder, *location)?;
        let unit_price = support_unit_price(builder.policy, scale)?;
        let support = super::amount(*persons, unit_price)?;
        if support.micro_units() == 0 {
            continue;
        }
        builder
            .opening
            .institutions
            .public_allocations
            .push(PublicAllocation {
                public_account: builder
                    .domain(AccountId::Household(*principal), *location)?
                    .public_account(),
                recipient: AccountId::Household(*principal),
                treatment: PublicTransferTreatment::HouseholdIncomeSupport,
                priority: 1,
                amount_per_period: support,
            });
        add_budget(
            budgets,
            builder.domain(AccountId::Household(*principal), *location)?,
            support,
        )?;
    }
    Ok(())
}

/// What the county's household support pays for one job-seeking person for one period: the food
/// price at the given scale times the periods of food the policy supports. Under schema 8 a period of
/// food is the food need's units a person (one period of one person's food need); before, one unit. A
/// county's scale is 10,000 basis points.
pub(in crate::national_economy) fn support_unit_price(
    policy: &NationalGamePolicy,
    scale_bps: u16,
) -> Result<Currency> {
    let food = policy
        .commodities
        .get("food")
        .and_then(|commodity| commodity.price.as_ref())
        .ok_or(NationalOpeningError::Policy)?;
    let price = food
        .scaled(scale_bps)
        .map_err(|_| NationalOpeningError::Arithmetic)?
        .opening;
    let units = if policy.fund.is_some() {
        policy
            .household_needs
            .iter()
            .find(|need| need.key == "food")
            .ok_or(NationalOpeningError::Policy)?
            .units_per_basis
    } else {
        1
    };
    super::amount(
        super::quantity(policy.financial.reserve_food_support_periods, units)?,
        price,
    )
}

/// The support unit of a domestic county.
pub(in crate::national_economy) fn county_support_unit_price(
    policy: &NationalGamePolicy,
) -> Result<Currency> {
    support_unit_price(policy, COUNTY_PRICE_SCALE_BPS)
}

/// A county's prices are the policy's own: no scale.
const COUNTY_PRICE_SCALE_BPS: u16 = 10_000;

type PrivateOwners = BTreeMap<FinancialDomainId, Vec<(FinalDemandPrincipalId, u64)>>;

/// The people that each public account at home serves, by state.
type PeopleByState = BTreeMap<[u8; 2], BTreeMap<AccountId, u64>>;

/// Counts [`PeopleByState`] from the households of the opening.
fn people_by_state(builder: &Builder<'_>) -> Result<PeopleByState> {
    let mut served = PeopleByState::new();
    for household in &builder.opening.households {
        let EconomicLocation::County(county) = household.location else {
            continue;
        };
        let account = builder
            .domain(
                AccountId::Household(household.principal_id),
                household.location,
            )?
            .public_account();
        let persons = served
            .entry(county.geoid().state_fips())
            .or_default()
            .entry(AccountId::Public(account))
            .or_default();
        *persons = persons
            .checked_add(household.persons)
            .ok_or(NationalOpeningError::Arithmetic)?;
    }
    Ok(served)
}

/// Who holds `shares` of a public workplace, which is who it hands back what it was granted and could not use (the
/// Director, 2026-12-25: money that came from the federal or a state government goes back to it, and a city's own
/// stays with the city). In a scenario with a national fund a federal office is the fund's. A state office is held by
/// the public accounts of its state by the people each serves, since no state has an account of its own yet. Every
/// other public workplace is held by the account of its place.
fn public_owners(
    builder: &Builder<'_>,
    actor: &ActorContext,
    shares: u64,
    served: &PeopleByState,
) -> Result<Vec<(AccountId, u64)>> {
    let place = AccountId::Public(
        builder
            .domain(AccountId::Site(actor.site_id), actor.location)?
            .public_account(),
    );
    let EconomicLocation::County(county) = actor.location else {
        return Ok(vec![(place, shares)]);
    };
    if builder.policy.fund.is_none() || actor.function != EconomicFunction::PublicProvisioning {
        return Ok(vec![(place, shares)]);
    }
    match actor.source_ownership {
        Some(QcewOwnership::FederalGovernment) => {
            Ok(vec![(AccountId::Public(fund::fund_account()), shares)])
        }
        Some(QcewOwnership::StateGovernment) => {
            let state = served
                .get(&county.geoid().state_fips())
                .ok_or(NationalOpeningError::Identity)?;
            let people: Vec<u64> = state.values().copied().collect();
            let parts = crate::national_resident_allocation::apportion(shares, &people)
                .map_err(NationalOpeningError::Workforce)?;
            Ok(state
                .keys()
                .copied()
                .zip(parts)
                .filter(|(_, part)| *part > 0)
                .collect())
        }
        _ => Ok(vec![(place, shares)]),
    }
}

fn ownership(
    builder: &mut Builder<'_>,
    actor: &ActorContext,
    private_owners: &PrivateOwners,
    served: &PeopleByState,
) -> Result<()> {
    let is_public = actor
        .source_ownership
        .is_some_and(|owner| owner != QcewOwnership::Private)
        || (actor.source_ownership.is_none()
            && actor.function == EconomicFunction::PublicProvisioning);
    let remote = remote_claims(builder, actor, is_public);
    let remote_share: u64 = remote.iter().map(|(_, share)| share).sum();
    if remote_share > 10_000 {
        return Err(NationalOpeningError::Policy);
    }
    if remote_share < 10_000 {
        if is_public {
            for (owner, shares) in public_owners(builder, actor, 10_000 - remote_share, served)? {
                claim(builder, actor, owner, shares);
            }
        } else {
            private_claims(
                builder,
                actor,
                builder.domain(AccountId::Site(actor.site_id), actor.location)?,
                10_000 - remote_share,
                private_owners,
            )?;
        }
    }
    for (owner, share) in remote {
        remote_owners_claims(builder, actor, owner, share, private_owners)?;
    }
    let cash_floor = payroll(builder, actor)?;
    let site = builder
        .sites
        .get(&actor.site_id)
        .and_then(|i| builder.opening.sites.get(*i))
        .ok_or(NationalOpeningError::Identity)?;
    let period_cap = payout_cap(builder, actor, site.opening_cash)?;
    builder
        .opening
        .institutions
        .distributions
        .push(DistributionPolicy {
            issuer_site_id: actor.site_id,
            earnings_fraction_bps: if is_public {
                10_000
            } else {
                builder.policy.financial.private_distribution_bps
            },
            period_cap,
            cash_floor,
        });
    Ok(())
}
/// What a site may pay its owners in a period: its opening cash. Under schema 8 (`TradeSet::Twelve`) it also
/// holds one period of its unpaid work at its own wage, `(employed - employee_persons) x work_hours_per_person x
/// wage`: a workplace run by its owners earns mostly their work and has no payroll to size its cash by. A site
/// with no unpaid person, and every site of schema 7, keeps one period of its opening cash.
fn payout_cap(
    builder: &Builder<'_>,
    actor: &ActorContext,
    opening_cash: Currency,
) -> Result<Currency> {
    let cash = super::amount(1, opening_cash)?;
    if builder.policy.trades != TradeSet::Twelve {
        return Ok(cash);
    }
    let unpaid = actor
        .employed
        .checked_sub(actor.employee_persons)
        .ok_or(NationalOpeningError::Arithmetic)?;
    if unpaid == 0 {
        return Ok(cash);
    }
    let work = super::amount(
        super::quantity(unpaid, builder.policy.work_hours_per_person)?,
        actor.wage,
    )?;
    super::sum_amount(cash, work)
}

fn claim(builder: &mut Builder<'_>, actor: &ActorContext, beneficiary: AccountId, shares: u64) {
    builder.opening.institutions.ownership.push(OwnershipClaim {
        issuer_site_id: actor.site_id,
        beneficiary,
        shares,
    });
    // Zero is an explicit opening historical basis, not a market valuation of ownership.
    builder.opening.equity.push(EquityCarryingValue {
        owner: beneficiary,
        issuer_site_id: actor.site_id,
        amount: Currency::from_micro_units(0),
    });
}

/// The trade whose private plants in Wayne carry Japan's claim, and whose plants in Canada carry Wayne's.
pub(super) const fn claimed_plants(trades: TradeSet) -> EconomicFunction {
    match trades {
        TradeSet::Ten => EconomicFunction::CapitalGoods,
        TradeSet::Twelve => EconomicFunction::Cars,
    }
}

/// The shares of a workplace owned across a border, by the owners' place: with the ownership table abroad
/// (PER-378) every row that names the workplace's place and trade, a private workplace's only; without it the
/// designed pair, `cross_border_ownership_bps` of each (`foreign_claim`).
fn remote_claims(
    builder: &Builder<'_>,
    actor: &ActorContext,
    is_public: bool,
) -> Vec<(EconomicLocation, u64)> {
    let Some(table) = &builder.policy.abroad_ownership else {
        return foreign_claim(builder.policy.trades, actor)
            .map(|owner| {
                (
                    owner,
                    u64::from(builder.policy.financial.cross_border_ownership_bps),
                )
            })
            .into_iter()
            .filter(|(_, share)| *share > 0)
            .collect();
    };
    if is_public {
        return vec![];
    }
    table
        .iter()
        .filter(|row| match row.issuer {
            OwnershipIssuer::Counties => matches!(actor.location, EconomicLocation::County(_)),
            OwnershipIssuer::Abroad(place) => actor.location == place,
        })
        .filter(|row| row.trade.is_none_or(|trade| trade == actor.function))
        .map(|row| {
            let share = u64::from(row.share_bps);
            (
                row.owner,
                technique::tribute_share(builder, actor.location, row.owner, share),
            )
        })
        .collect()
}

/// Two explicitly Designed reciprocal claims make location and remittance distinct.
fn foreign_claim(trades: TradeSet, actor: &ActorContext) -> Option<EconomicLocation> {
    let plants = claimed_plants(trades);
    if matches!(actor.location, EconomicLocation::County(county) if county.geoid().as_bytes() == *b"26163")
        && actor.function == plants
        && actor.source_ownership == Some(QcewOwnership::Private)
    {
        return Some(EconomicLocation::Foreign(ForeignCounterpart::Japan));
    }
    if actor.location == EconomicLocation::Foreign(ForeignCounterpart::Canada)
        && actor.function == plants
    {
        return "county:26163".parse().ok();
    }
    None
}

fn private_owners(builder: &Builder<'_>) -> Result<PrivateOwners> {
    let mut by_location = PrivateOwners::new();
    for row in &builder.opening.households {
        let key = builder
            .household_keys
            .get(&row.principal_id)
            .ok_or(NationalOpeningError::Identity)?;
        // With an owning class abroad (PER-378), abroad's owners hold its claims and the pooled household none.
        let pooled_owns =
            *key == HouseholdBudgetKey::PooledExternal && !builder.policy.abroad_owning_class;
        if key.owner_exposure() || pooled_owns {
            by_location
                .entry(builder.domain(AccountId::Household(row.principal_id), row.location)?)
                .or_default()
                .push((row.principal_id, row.households));
        }
    }
    for recipients in by_location.values_mut() {
        recipients.sort_unstable_by_key(|row| row.0);
    }
    Ok(by_location)
}

/// The claims a place's owners hold across a border: a place abroad, or a county held as one domain, through its
/// one domain; a county split among catchment domains through the owners of all of them, by their households.
fn remote_owners_claims(
    builder: &mut Builder<'_>,
    actor: &ActorContext,
    owner: EconomicLocation,
    total_shares: u64,
    private_owners: &PrivateOwners,
) -> Result<()> {
    let detailed = FinancialDomainId::detailed(owner);
    if private_owners.contains_key(&detailed) || !matches!(owner, EconomicLocation::County(_)) {
        return private_claims(builder, actor, detailed, total_shares, private_owners);
    }
    let mut recipients: Vec<_> = private_owners
        .iter()
        .filter(|(domain, _)| domain.location == owner)
        .flat_map(|(_, rows)| rows.iter().copied())
        .collect();
    if recipients.is_empty() {
        return Err(NationalOpeningError::Grain(
            NationalGrainError::MissingOwnerBudget(detailed),
        ));
    }
    recipients.sort_unstable_by_key(|row| row.0);
    claims_among(builder, actor, &recipients, total_shares)
}

fn private_claims(
    builder: &mut Builder<'_>,
    actor: &ActorContext,
    location: FinancialDomainId,
    total_shares: u64,
    private_owners: &PrivateOwners,
) -> Result<()> {
    let recipients = private_owners
        .get(&location)
        .ok_or(NationalOpeningError::Grain(
            NationalGrainError::MissingOwnerBudget(location),
        ))?;
    claims_among(builder, actor, recipients, total_shares)
}

/// `total_shares` of the actor's workplace apportioned among owning households by their households.
fn claims_among(
    builder: &mut Builder<'_>,
    actor: &ActorContext,
    recipients: &[(FinalDemandPrincipalId, u64)],
    total_shares: u64,
) -> Result<()> {
    let weights: Vec<_> = recipients.iter().map(|row| row.1).collect();
    let shares = crate::national_resident_allocation::apportion(total_shares, &weights)
        .map_err(NationalOpeningError::Workforce)?;
    for ((principal, _), shares) in recipients.iter().copied().zip(shares) {
        if shares > 0 {
            claim(builder, actor, AccountId::Household(principal), shares);
        }
    }
    Ok(())
}

/// What the public workplaces abroad pay for each input: the most they may take of it from each of its sellers,
/// and the price that seller opens at.
type PricesPaid = BTreeMap<(SiteId, GoodId, UnitId), Vec<(u64, Currency)>>;

/// The rows of `PricesPaid`, from the service and restocking rows as the markets left them. A seller that posts
/// no price is left out. Sellers abroad post their own region's prices from schema 8 on, so an earlier schema has
/// none.
fn prices_paid_abroad(builder: &Builder<'_>) -> PricesPaid {
    if builder.policy.trades != TradeSet::Twelve {
        return PricesPaid::new();
    }
    let policies = &builder.opening.policies;
    let services = policies.service_inputs.iter().map(|row| {
        (
            row.buyer_site_id,
            row.provider_site_id,
            row.good_id,
            row.unit_id,
            row.maximum_purchase,
        )
    });
    let goods = policies.replenishment.iter().map(|row| {
        (
            row.buyer_site_id,
            row.supplier_site_id,
            row.good_id,
            row.unit_id,
            row.maximum_purchase,
        )
    });
    let mut paid = PricesPaid::new();
    for (buyer, seller, good, unit, most) in services.chain(goods) {
        let abroad = builder.actors.get(&buyer).is_some_and(|actor| {
            actor.function == EconomicFunction::PublicProvisioning
                && matches!(actor.location, EconomicLocation::Foreign(_))
        });
        if !abroad {
            continue;
        }
        if let Some(offer) = builder.offer(seller, good, unit) {
            paid.entry((buyer, good, unit))
                .or_default()
                .push((most, offer.unit_price));
        }
    }
    paid
}

/// What a public workplace's fees leave of its costs for its government to cover: its pay, the wear of its
/// machines and its inputs, less the fees. A workplace abroad counts each input at what its own sellers charge
/// it (ADR471 G1), any other at the scenario's price.
fn public_provider_grant(
    builder: &Builder<'_>,
    actor: &ActorContext,
    paid: &PricesPaid,
) -> Result<Currency> {
    let recipe = builder
        .policy
        .recipes
        .get(&actor.function)
        .ok_or(NationalOpeningError::Policy)?;
    let mut cost = super::sum_amount(
        payroll(builder, actor)?,
        super::equipment::wear_per_period(builder, actor)?,
    )?;
    for (key, coefficient) in &recipe.inputs {
        let good = builder.commodity(key)?;
        let price = good
            .price
            .as_ref()
            .ok_or(NationalOpeningError::Policy)?
            .scaled(actor.price_scale_bps)
            .map_err(|_| NationalOpeningError::Arithmetic)?
            .opening;
        let price = match paid.get(&(actor.site_id, good.good_id, good.unit_id)) {
            Some(rows) => markets::average_price(rows, price)?,
            None => price,
        };
        cost = super::sum_amount(
            cost,
            super::amount(super::quantity(actor.planned_batches, *coefficient)?, price)?,
        )?;
    }
    let output = builder.commodity(&recipe.output)?;
    let fee = output
        .price
        .as_ref()
        .ok_or(NationalOpeningError::Policy)?
        .scaled(actor.price_scale_bps)
        .map_err(|_| NationalOpeningError::Arithmetic)?
        .opening;
    let receipts = super::amount(
        super::quantity(actor.planned_batches, recipe.output_units_per_batch)?,
        fee,
    )?;
    Ok(Currency::from_micro_units(
        cost.micro_units()
            .checked_sub(receipts.micro_units())
            .ok_or(NationalOpeningError::Arithmetic)?
            .max(0),
    ))
}
fn payroll(builder: &Builder<'_>, actor: &ActorContext) -> Result<Currency> {
    super::amount(
        super::quantity(actor.employee_persons, builder.policy.work_hours_per_person)?,
        actor.wage,
    )
}
fn scale(builder: &Builder<'_>, location: EconomicLocation) -> Result<u16> {
    match location {
        EconomicLocation::County(_) => Ok(COUNTY_PRICE_SCALE_BPS),
        EconomicLocation::Foreign(counterpart) => builder
            .policy
            .counterparts
            .get(&counterpart)
            .map(|p| p.price_scale_bps)
            .ok_or(NationalOpeningError::Policy),
        EconomicLocation::Dependency(_) => Ok(builder.policy.dependency.price_scale_bps),
    }
}
fn add_budget(
    budgets: &mut BTreeMap<FinancialDomainId, Currency>,
    location: FinancialDomainId,
    amount: Currency,
) -> Result<()> {
    let value = budgets
        .get_mut(&location)
        .ok_or(NationalOpeningError::Identity)?;
    *value = super::sum_amount(*value, amount)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{claimed_plants, county_support_unit_price};
    use crate::national_economy::NationalGamePolicy;
    use babylon_kernel::economic_identity::{EconomicFunction, TradeSet};

    #[test]
    fn the_car_plants_carry_the_claims() {
        assert_eq!(
            claimed_plants(TradeSet::Ten),
            EconomicFunction::CapitalGoods
        );
        assert_eq!(claimed_plants(TradeSet::Twelve), EconomicFunction::Cars);
    }

    const FIXTURE: &str =
        include_str!("../../../../../../content/scenarios/national-rebuilt/defines.toml");
    const SHIPPED: &str = include_str!("../../../../../../content/scenarios/national/defines.toml");

    #[test]
    fn the_support_unit_is_a_period_of_the_food_need() {
        let food = "basis = \"persons\"\ngood = \"food\"\nunits_per_basis = ";
        let price = |text: &str| {
            let policy = NationalGamePolicy::parse(text).expect("the text admits");
            let unit = county_support_unit_price(&policy).expect("a unit");
            let periods = policy.financial.reserve_food_support_periods;
            let opening = policy.commodities["food"]
                .price
                .as_ref()
                .expect("a price")
                .opening;
            (unit.micro_units(), periods, opening.micro_units())
        };
        // The rebuilt scenario's food need is a period's: 28 units a person (the period's days).
        let (unit, periods, opening) = price(FIXTURE);
        assert_eq!(unit, 28 * i128::from(periods) * opening);
        let two = FIXTURE.replacen(&format!("{food}28"), &format!("{food}56"), 1);
        assert_ne!(two, FIXTURE);
        let (unit, periods, opening) = price(&two);
        assert_eq!(unit, 56 * i128::from(periods) * opening);
        // Schema 7 and earlier keep one unit of food.
        let (unit, periods, opening) = price(SHIPPED);
        assert_eq!(unit, i128::from(periods) * opening);
    }
}
