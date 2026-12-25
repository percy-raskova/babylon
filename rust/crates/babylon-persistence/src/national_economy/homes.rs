//! A county's homes at the opening (ADR430): its renters, its landlords with their books, and who owns them.
//! Derived from the captured `[homes]` table and the opening's own households, so every capture of the same
//! sources has the same homes.
//!
//! Every rented home opens in the top tenth, as the Director ruled: a landlord belongs to the county's two
//! groups of owner households, by their count. They open with the rent of the period before in hand, and a
//! landlord with a reserve of its own (ADR433).

use super::companies::{CompanyBand, CompanyCapture};
use super::identity::NATIONAL_SCENARIO_ID;
use super::{GameHomesPolicy, NationalOpeningError};
use crate::economic_catalog::EconomicOpening;
use crate::national_household_allocation::HouseholdBudgetKey;
use babylon_bsl::scenario_seed::{HyperedgeSeed, MemberSeed, NodeSeed, SeedAttribute, SeedValue};
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    self as engine, AccountId, CashAccount, CompanyId, FinalDemandPrincipalId, HomesTerms,
    InstitutionLocation, OrganizationAccountId,
};
use babylon_practice_contract::OrganizerCountyLandlord;
use babylon_tick::homes::{
    self, COURT_COUNTS, HOLDERS, HOUSING_COURT, LANDLORD, LANDLORD_COUNTS, LANDLORD_MONEY,
    MORTGAGE, OWNED_HOMES, SHARE, STRIKE_END, TENANCY, TENANCY_COUNTS, TENANCY_MONEY, UNHOUSED,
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
}

/// A county's homes as the game opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomesOpening {
    pub county_fips: u64,
    pub terms: HomesTerms,
    pub floor_rent: Currency,
    /// Each group's households that own their home.
    pub owned: BTreeMap<FinalDemandPrincipalId, u64>,
    pub landlords: Vec<LandlordOpening>,
    /// The owner groups of the landlords and their shares.
    pub owners: Vec<(FinalDemandPrincipalId, u64)>,
    /// The company the mortgages are owed to: finance sits in the country's largest business-services company.
    pub lender: CompanyId,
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
        let rented = bps(household.households, *rent)?;
        renters.push((household.principal_id, rented));
        owned.insert(household.principal_id, household.households - rented);
        if key.owner_exposure() {
            owners.push((household.principal_id, household.households));
        }
    }
    if used != policy.renters_bps.len() || owners.is_empty() {
        return Err(NationalOpeningError::Policy);
    }
    let landlords = landlords(policy, &renters)?;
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
        terms: policy.terms,
        floor_rent: policy.floor_rent,
        owned,
        landlords,
        owners,
        lender,
    }))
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

/// Every landlord, the named ones first: each lets its homes to the groups in proportion to their renters.
fn landlords(
    policy: &GameHomesPolicy,
    renters: &[(FinalDemandPrincipalId, u64)],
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
        let homes = u64::try_from(u128::from(let_homes) * 10_000 / u128::from(to_let))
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
        self.owned.get(&principal).map_or_else(
            || Ok(Vec::new()),
            |owned| Ok(vec![integer(OWNED_HOMES, *owned)?, integer(UNHOUSED, 0)?]),
        )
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
        ];
        let mut nodes = vec![NodeSeed {
            local_name: COURT_NODE.to_owned(),
            node_type: HOUSING_COURT.to_owned(),
            attributes: COURT_COUNTS
                .into_iter()
                .zip(figures)
                .map(|(field, value)| integer(field, value))
                .collect::<Result<_>>()?,
        }];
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
                        _ => 0,
                    };
                    integer(field, value)
                })
                .collect::<Result<Vec<_>>>()?;
            attributes.push(integer(STRIKE_END, 0)?);
            attributes.extend(LANDLORD_MONEY.into_iter().map(|field| {
                let value = match field {
                    "landlord/asking-rent" | "landlord/sitting-rent" => row.rent,
                    "landlord/floor-rent" => self.floor_rent,
                    "landlord/mortgage-due" => row.mortgage,
                    "landlord/reserve" | "landlord/cash" => row.cash,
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
        Ok(rows)
    }
}
