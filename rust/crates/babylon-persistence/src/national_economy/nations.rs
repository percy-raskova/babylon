//! A county's nations at the opening (ADR480): who of each household group belongs to which, and the settler
//! program that takes nothing yet. Derived from the captured `[nations]` table and the opening's own households.
//!
//! No nation is a place: a nation's people live in every household group, and here only one county's are counted.
//! The people no nation is named for are counted too, as nobody's nation, so that a group's counts add up.

use super::homes::HomesOpening;
use super::policy::UNNAMED;
use super::{GameNation, GameNationsPolicy, GameOwnersCouncil, NationalOpeningError};
use crate::economic_catalog::{EconomicHouseholdSeed, EconomicOpening};
use crate::national_household_allocation::HouseholdBudgetKey;
use babylon_bsl::scenario_seed::{HyperedgeSeed, MemberSeed, NodeSeed, SeedAttribute, SeedValue};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_practice_contract as practice;
use babylon_tick::class_orientation::HomeStanding;
use babylon_tick::nation_homes::{self, NationHomes, NationShare};
use babylon_tick::nation_jail::{BODY_JAIL, MEMBER_JAIL};
use babylon_tick::nation_sides::{BODY_SIDES, MEMBER_SIDES};
use babylon_tick::nation_work::NationChances;
use babylon_tick::nations::{
    BODY_CHANCES, BODY_COUNTS, BODY_HOMES, BODY_LUMPEN, BODY_MONEY, BODY_WORK, LIBERATION_HOURS,
    MEMBER_COUNTS, MEMBER_HOMES, MEMBER_LUMPEN, MEMBER_MONEY, MEMBER_WORK, NATION, NATION_BODY,
    OPPRESSED, OWNS_AT_FIRST, PROGRAM_COUNTS, PROGRAM_MONEY, SETTLER, SETTLER_PROGRAM,
};
use babylon_tick::owners_council::{COUNCIL_COUNTS, COUNCIL_PAID, OWNERS_COUNCIL};
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, NationalOpeningError>;

/// The start of every nation's node name; its key follows.
pub const NATION_PREFIX: &str = "nation-";
/// The name of the settler program's node.
pub const PROGRAM_NODE: &str = "settler-program-26163";
/// The name of the owners' council's node.
pub const COUNCIL_NODE: &str = "owners-council-26163";

/// One nation's people as the game opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NationOpening {
    /// Its node's name.
    pub name: String,
    pub oppressed: bool,
    pub settler: bool,
    /// How its people fare with employers (ADR482).
    pub work: NationChances,
    /// By household group: the persons who belong, and those of them another nation counts too.
    pub members: Vec<(FinalDemandPrincipalId, u64, u64)>,
    /// How many of its households own their home in the county, in basis points (ADR436).
    pub owns_bps: u64,
    /// By household group, its households by the home they have, where the county's homes are counted.
    pub homes: BTreeMap<FinalDemandPrincipalId, NationHomes>,
}

/// A county's nations as the game opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NationsOpening {
    pub county_fips: u64,
    pub step_bps: u64,
    /// The council of the oppressed nations' owners (ADR484). The first close counts who is of it.
    pub council: Option<GameOwnersCouncil>,
    pub nations: Vec<NationOpening>,
}

/// The county's persons dealt to its nations, group by group, in whole people.
///
/// # Errors
/// `Policy` for a table whose groups are not the county's; `Arithmetic` on overflow.
pub(super) fn count(
    opening: &EconomicOpening,
    keys: &BTreeMap<FinalDemandPrincipalId, HouseholdBudgetKey>,
    policy: Option<&GameNationsPolicy>,
    homes: Option<&HomesOpening>,
) -> Result<Option<NationsOpening>> {
    let Some(policy) = policy else {
        return Ok(None);
    };
    let location = EconomicLocation::domestic_county(policy.county)
        .map_err(|_| NationalOpeningError::Policy)?;
    let row = |key: &str, nation: Option<&GameNation>| NationOpening {
        name: format!("{NATION_PREFIX}{key}"),
        oppressed: nation.is_some_and(|nation| nation.oppressed),
        settler: nation.is_some_and(|nation| nation.settler),
        work: nation.map_or(policy.unnamed, |nation| nation.work),
        members: Vec::new(),
        owns_bps: nation.map_or(policy.owns_bps, |nation| nation.owns_bps),
        homes: BTreeMap::new(),
    };
    let mut nations: Vec<NationOpening> = policy
        .nations
        .iter()
        .map(|nation| row(&nation.key, Some(nation)))
        .collect();
    nations.push(row(UNNAMED, None));
    let mut groups = BTreeSet::new();
    for household in opening
        .households
        .iter()
        .filter(|row| row.location == location)
    {
        let label = keys
            .get(&household.principal_id)
            .ok_or(NationalOpeningError::Identity)?
            .label();
        if !policy.nations[0].persons_bps.contains_key(label) {
            return Err(NationalOpeningError::Policy);
        }
        groups.insert(label);
        let mut weights: Vec<u64> = policy
            .nations
            .iter()
            .map(|nation| nation.own_weight(label))
            .collect();
        let named: u64 = weights.iter().sum();
        weights.push(
            100_000_000_u64
                .checked_sub(named)
                .ok_or(NationalOpeningError::Policy)?,
        );
        let own = practice::split_by_largest_remainder(u128::from(household.persons), &weights)
            .map_err(|_| NationalOpeningError::Arithmetic)?;
        house(&mut nations, household, &own, homes)?;
        for (at, own) in own.into_iter().enumerate() {
            let share = policy
                .nations
                .get(at)
                .map_or(0, |nation| nation.also_counted_bps);
            let also = own * u128::from(share) / u128::from(10_000 - share);
            let whole = |n: u128| u64::try_from(n).map_err(|_| NationalOpeningError::Arithmetic);
            nations[at]
                .members
                .push((household.principal_id, whole(own + also)?, whole(also)?));
        }
    }
    if groups.len() != policy.nations[0].persons_bps.len() {
        return Err(NationalOpeningError::Policy);
    }
    Ok(Some(NationsOpening {
        county_fips: policy
            .county
            .as_str()
            .parse()
            .map_err(|_| NationalOpeningError::Identity)?,
        step_bps: policy.step_bps,
        council: policy.council,
        nations,
    }))
}

/// Deal a group's homes over the nations whose `own` persons it holds. Nothing for a group whose homes are not counted.
fn house(
    nations: &mut [NationOpening],
    household: &EconomicHouseholdSeed,
    own: &[u128],
    homes: Option<&HomesOpening>,
) -> Result<()> {
    let group = household.principal_id;
    let counted =
        homes.and_then(|homes| Some((*homes.owned.get(&group)?, homes.waiting.get(&group)?.all())));
    let Some((owned, without)) = counted else {
        return Ok(());
    };
    let home = HomeStanding {
        households: household.households,
        owned,
        without,
        ..HomeStanding::default()
    };
    let shares = own
        .iter()
        .map(|persons| {
            Ok(NationShare {
                persons: u64::try_from(*persons).map_err(|_| NationalOpeningError::Arithmetic)?,
                ..NationShare::default()
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let owns: Vec<u64> = nations.iter().map(|nation| nation.owns_bps).collect();
    for (nation, homes) in nations
        .iter_mut()
        .zip(nation_homes::open(&home, &shares, &owns))
    {
        nation.homes.insert(group, homes);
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

fn nothing(field: &str) -> SeedAttribute {
    SeedAttribute {
        field: field.to_owned(),
        value: SeedValue::Currency(Currency::from_micro_units(0)),
    }
}

/// Every field written whole: the counts that `known` gives and no money yet.
fn attributes(
    counts: &[&str],
    money: &[&str],
    known: impl Fn(&str) -> u64,
) -> Result<Vec<SeedAttribute>> {
    let mut rows = counts
        .iter()
        .map(|field| integer(field, known(field)))
        .collect::<Result<Vec<_>>>()?;
    rows.extend(money.iter().map(|field| nothing(field)));
    Ok(rows)
}

impl NationsOpening {
    /// The nations' nodes, the settler program's and the owners' council's.
    ///
    /// # Errors
    /// `Arithmetic` for a count past its range.
    pub(crate) fn nodes(&self) -> Result<Vec<NodeSeed>> {
        let mut nodes = vec![NodeSeed {
            local_name: PROGRAM_NODE.to_owned(),
            node_type: SETTLER_PROGRAM.to_owned(),
            attributes: attributes(&PROGRAM_COUNTS, &PROGRAM_MONEY, |field| {
                if field == "settler-program/step-bps" {
                    self.step_bps
                } else {
                    0
                }
            })?,
        }];
        if let Some(council) = self.council {
            nodes.push(NodeSeed {
                local_name: COUNCIL_NODE.to_owned(),
                node_type: OWNERS_COUNCIL.to_owned(),
                attributes: attributes(&COUNCIL_COUNTS, &[COUNCIL_PAID], |field| match field {
                    "owners-council/step-bps" => council.step_bps,
                    "owners-council/most-bps" => council.most_bps,
                    _ => 0,
                })?,
            });
        }
        for nation in &self.nations {
            let sum = |of: fn(&(FinalDemandPrincipalId, u64, u64)) -> u64| {
                nation.members.iter().map(of).sum::<u64>()
            };
            let mut attributes = attributes(&BODY_COUNTS, &BODY_MONEY, |field| match field {
                "nation-body/county-fips" => self.county_fips,
                OPPRESSED => u64::from(nation.oppressed),
                SETTLER => u64::from(nation.settler),
                "nation-body/persons" => sum(|row| row.1),
                "nation-body/also-counted" => sum(|row| row.2),
                _ => 0,
            })?;
            attributes.push(integer(LIBERATION_HOURS, 0)?);
            let work = [
                nation.work.called,
                nation.work.called_with_record,
                nation.work.let_go,
                nation.work.looking_at_first,
                nation.work.record_at_first,
                nation.work.arrested,
            ];
            for (field, value) in BODY_CHANCES.into_iter().zip(work) {
                attributes.push(integer(field, value)?);
            }
            for field in BODY_WORK
                .into_iter()
                .chain([BODY_LUMPEN])
                .chain(BODY_JAIL)
                .chain(BODY_SIDES)
            {
                attributes.push(integer(field, 0)?);
            }
            attributes.push(integer(OWNS_AT_FIRST, nation.owns_bps)?);
            for (figure, field) in BODY_HOMES.into_iter().enumerate() {
                let homes = nation.homes.values().map(|homes| homes.counts()[figure]);
                attributes.push(integer(field, homes.sum())?);
            }
            nodes.push(NodeSeed {
                local_name: nation.name.clone(),
                node_type: NATION_BODY.to_owned(),
                attributes,
            });
        }
        Ok(nodes)
    }

    /// Each nation joined to the household groups its people live in. `home` names a household group's node.
    ///
    /// # Errors
    /// `Identity` for a group without a node; `Arithmetic` for a count past its range.
    pub(crate) fn hyperedges(
        &self,
        home: impl Fn(FinalDemandPrincipalId) -> Option<String>,
    ) -> Result<Vec<HyperedgeSeed>> {
        self.nations
            .iter()
            .map(|nation| {
                let mut members = vec![MemberSeed::bare(&nation.name)];
                let counts: Vec<&str> = MEMBER_COUNTS
                    .into_iter()
                    .chain(MEMBER_WORK)
                    .chain([MEMBER_LUMPEN])
                    .chain(MEMBER_JAIL)
                    .chain(MEMBER_SIDES)
                    .collect();
                for (group, persons, also) in &nation.members {
                    let mut attributes = attributes(&counts, &MEMBER_MONEY, |field| match field {
                        "nation/persons" => *persons,
                        "nation/also-counted" => *also,
                        _ => 0,
                    })?;
                    let homes = nation.homes.get(group).copied().unwrap_or_default();
                    for (field, value) in MEMBER_HOMES.into_iter().zip(homes.counts()) {
                        attributes.push(integer(field, value)?);
                    }
                    members.push(MemberSeed {
                        local_name: home(*group).ok_or(NationalOpeningError::Identity)?,
                        attributes,
                    });
                }
                Ok(HyperedgeSeed {
                    local_name: format!("people-of-{}", nation.name),
                    hyperedge_type: NATION.to_owned(),
                    members,
                    attributes: vec![],
                })
            })
            .collect()
    }
}
