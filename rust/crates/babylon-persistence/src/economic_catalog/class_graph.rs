//! The class hypergraph of ADR342, seeded at the opening only when the campaign turns it on.
//!
//! Layer 1 holds the relations: a `WORKFORCE` per staffed workplace and an `OWNERS` per company
//! with household claimants. Layer 2 holds one `CLASS` hyperedge per household place and class.
//! Every membership is written whole: persons from the staffing cells, every hour and money
//! amount zero until the first period's reading. Money is seeded on the membership's exact
//! Currency lane, where the reading writes it.

use super::graph;
use super::national::NationalSources;
use super::{EconomicCatalogError, EconomicOpening};
use babylon_bsl::scenario_seed::{HyperedgeSeed, MemberSeed, NodeSeed, SeedAttribute, SeedValue};
use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{AccountId, FinalDemandPrincipalId};
use babylon_tick::company_graph;
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, EconomicCatalogError>;

/// The `ClassRelation` members, in declaration order, with the local-name tag of each.
pub(super) const CLASS_RELATIONS: [(&str, &str); 6] = [
    ("PROLETARIAT", "proletariat"),
    ("LABOUR_ARISTOCRACY", "labour-aristocracy"),
    ("LABOUR_RESERVE", "labour-reserve"),
    ("LUMPEN", "lumpen"),
    ("OWNERSHIP", "ownership"),
    ("PUBLIC_REVENUE", "public-revenue"),
];

/// A graph symbol for a node's relation: a symbol holds at most 64 characters, and a workplace's
/// local name can be longer, so the relation is named by the digest of the node's name.
fn digest_name(node: &str) -> String {
    content_digest::base32(&content_digest::sha256_of(node.as_bytes()))
}

fn integer(field: &str, value: u64) -> Result<SeedAttribute> {
    Ok(SeedAttribute {
        field: field.to_owned(),
        value: SeedValue::Integer(
            i64::try_from(value).map_err(|_| EconomicCatalogError::Arithmetic)?,
        ),
    })
}

/// One household member with its counts and its money fields, each money field zero.
fn household(name: &str, counts: &[(&str, u64)], money: &[&str]) -> Result<MemberSeed> {
    let mut attributes = counts
        .iter()
        .map(|(field, value)| integer(field, *value))
        .collect::<Result<Vec<_>>>()?;
    attributes.extend(money.iter().map(|field| SeedAttribute {
        field: (*field).to_owned(),
        value: SeedValue::Currency(Currency::from_micro_units(0)),
    }));
    Ok(MemberSeed {
        local_name: name.to_owned(),
        attributes,
    })
}

/// Both layers of the class hypergraph for this opening.
///
/// # Errors
/// `Identity` when a staffing cell or a claim names a household or company the opening lacks, or
/// two households share a principal; `Arithmetic` when a sum leaves its range.
pub(super) fn class_hyperedges(
    scope: &str,
    opening: &EconomicOpening,
    sources: &NationalSources,
) -> Result<Vec<HyperedgeSeed>> {
    let mut homes = BTreeMap::new();
    for row in &opening.households {
        if homes
            .insert(row.principal_id, graph::local(scope, &row.subject)?)
            .is_some()
        {
            return Err(EconomicCatalogError::Identity);
        }
    }
    let mut hyperedges = workforces(scope, opening, &homes)?;
    hyperedges.extend(owners(scope, sources, &homes)?);
    hyperedges.extend(classes(scope, opening)?);
    Ok(hyperedges)
}

fn workforces(
    scope: &str,
    opening: &EconomicOpening,
    homes: &BTreeMap<FinalDemandPrincipalId, &str>,
) -> Result<Vec<HyperedgeSeed>> {
    let mut hyperedges = Vec::new();
    for pool in &opening.staffing {
        let mut cells: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
        for member in &pool.members {
            let home = homes
                .get(&member.member.household_id())
                .ok_or(EconomicCatalogError::Identity)?;
            let cell = cells.entry(home).or_default();
            cell.0 = cell
                .0
                .checked_add(member.employed)
                .ok_or(EconomicCatalogError::Arithmetic)?;
            cell.1 = cell
                .1
                .checked_add(member.reserve)
                .ok_or(EconomicCatalogError::Arithmetic)?;
        }
        if cells.is_empty() {
            continue;
        }
        let workplace = graph::local(scope, &pool.workplace)?;
        let mut members = vec![MemberSeed::bare(workplace)];
        for (home, (employed, reserve)) in cells {
            members.push(household(
                home,
                &[
                    ("workforce/employed", employed),
                    ("workforce/reserve", reserve),
                    ("workforce/hours", 0),
                ],
                &["workforce/wages"],
            )?);
        }
        hyperedges.push(HyperedgeSeed {
            local_name: format!("workforce-{}", digest_name(workplace)),
            hyperedge_type: "WORKFORCE".to_owned(),
            members,
            attributes: vec![],
        });
    }
    Ok(hyperedges)
}

fn owners(
    scope: &str,
    sources: &NationalSources,
    homes: &BTreeMap<FinalDemandPrincipalId, &str>,
) -> Result<Vec<HyperedgeSeed>> {
    let (Some(companies), Some(finances)) = (&sources.companies, &sources.finances) else {
        return Ok(Vec::new());
    };
    let known: BTreeSet<_> = companies.companies.iter().map(|c| c.key.id()).collect();
    let mut holders: BTreeMap<_, BTreeSet<&str>> = BTreeMap::new();
    for claim in &finances.claims {
        if !known.contains(&claim.company) {
            return Err(EconomicCatalogError::Identity);
        }
        // Only household claims are class relations; a claim of another account is not.
        if let AccountId::Household(principal) = claim.beneficiary {
            let home = homes
                .get(&principal)
                .ok_or(EconomicCatalogError::Identity)?;
            holders.entry(claim.company).or_default().insert(home);
        }
    }
    let mut hyperedges = Vec::new();
    for (company, homes) in holders {
        let name = format!("owners-{}", content_digest::base32(&company.as_bytes()));
        let key = company_graph::company_key(scope, company);
        let company = graph::local(scope, &key)?;
        let mut members = vec![MemberSeed::bare(company)];
        for home in homes {
            members.push(household(home, &[], &["owners/distributions"])?);
        }
        hyperedges.push(HyperedgeSeed {
            local_name: name,
            hyperedge_type: "OWNERS".to_owned(),
            members,
            attributes: vec![],
        });
    }
    Ok(hyperedges)
}

fn classes(scope: &str, opening: &EconomicOpening) -> Result<Vec<HyperedgeSeed>> {
    let mut hyperedges = Vec::new();
    for (geoid, homes) in places(scope, opening)? {
        let fips: u64 = geoid.parse().map_err(|_| EconomicCatalogError::Identity)?;
        for (relation, tag) in CLASS_RELATIONS {
            let members = homes
                .iter()
                .map(|home| {
                    household(
                        home,
                        &[
                            ("class/persons", 0),
                            ("class/hours", 0),
                            ("class/hours-commanded", 0),
                            ("class/hours-unknown", 0),
                            ("class/units-unmeasured", 0),
                            ("class/corner", 0),
                            ("class/corner-without", 0),
                            ("class/without", 0),
                        ],
                        &["class/income", "class/rent-share"],
                    )
                })
                .collect::<Result<_>>()?;
            hyperedges.push(HyperedgeSeed {
                local_name: format!("class-{geoid}-{tag}"),
                hyperedge_type: "CLASS".to_owned(),
                members,
                attributes: vec![
                    SeedAttribute {
                        field: "class/relation".to_owned(),
                        value: SeedValue::Enum {
                            enum_type: "ClassRelation".to_owned(),
                            member: relation.to_owned(),
                        },
                    },
                    integer("class/county-fips", fips)?,
                ]
                .into_iter()
                // Until the first period's reading, no place has been banded.
                .chain((relation == "LUMPEN").then(|| integer("class/banded", 0)).transpose()?)
                .collect(),
            });
        }
    }
    Ok(hyperedges)
}

/// The places of the country's households, each with the local names of its households, in geoid order.
fn places<'a>(scope: &str, opening: &'a EconomicOpening) -> Result<BTreeMap<String, Vec<&'a str>>> {
    let mut places: BTreeMap<_, Vec<&str>> = BTreeMap::new();
    for row in &opening.households {
        // A foreign or dependency account has no place of the country, so no class here.
        if let EconomicLocation::County(county) = row.location {
            places
                .entry(county.geoid().as_str().to_owned())
                .or_default()
                .push(graph::local(scope, &row.subject)?);
        }
    }
    Ok(places)
}

/// One `CLASS_BODY` node for each `CLASS` hyperedge: the class's own node, named
/// `class-body-<place>-<relation>`, the subject the theory rules read. It names its place and relation
/// and, written whole, every amount the class reading writes to it, each zero until the first period.
///
/// # Errors
/// `Identity` when a household's key is not of this scope or a place's geoid is not a number.
pub(super) fn class_bodies(scope: &str, opening: &EconomicOpening) -> Result<Vec<NodeSeed>> {
    let mut nodes = Vec::new();
    for geoid in places(scope, opening)?.into_keys() {
        let fips: u64 = geoid.parse().map_err(|_| EconomicCatalogError::Identity)?;
        for (relation, tag) in CLASS_RELATIONS {
            let mut attributes = vec![
                SeedAttribute {
                    field: "class-body/relation".to_owned(),
                    value: SeedValue::Enum {
                        enum_type: "ClassRelation".to_owned(),
                        member: relation.to_owned(),
                    },
                },
                integer("class-body/county-fips", fips)?,
            ];
            for field in [
                "class-body/persons",
                "class-body/hours-given",
                "class-body/hours-commanded",
                "class-body/imperial-rent",
            ] {
                attributes.push(integer(field, 0)?);
            }
            nodes.push(NodeSeed {
                local_name: format!("class-body-{geoid}-{tag}"),
                node_type: "CLASS_BODY".to_owned(),
                attributes,
            });
        }
    }
    Ok(nodes)
}

/// The county the game is played in, whose capital stands on a node of its own.
const HOME_COUNTY: u64 = 26163;

/// The `CAPITAL_BODY` nodes (ADR396), each `capital-body-<scope>`: the world, the country, everything
/// outside its counties, and the home county. Every sum and rate is written whole, zero until the first
/// period's reading.
///
/// # Errors
/// `Arithmetic` when a value leaves its range.
pub(super) fn capital_bodies() -> Result<Vec<NodeSeed>> {
    [
        ("world", "WORLD", 0),
        ("country", "COUNTRY", 0),
        ("abroad", "ABROAD", 0),
        ("county-26163", "COUNTY", HOME_COUNTY),
    ]
    .into_iter()
    .map(|(tag, member, fips)| {
        let mut attributes = vec![
            SeedAttribute {
                field: "capital-body/scope".to_owned(),
                value: SeedValue::Enum {
                    enum_type: "CapitalScope".to_owned(),
                    member: member.to_owned(),
                },
            },
            integer("capital-body/county-fips", fips)?,
        ];
        for field in CAPITAL_AMOUNTS {
            attributes.push(integer(field, 0)?);
        }
        Ok(NodeSeed {
            local_name: format!("capital-body-{tag}"),
            node_type: "CAPITAL_BODY".to_owned(),
            attributes,
        })
    })
    .collect()
}

/// Every amount the capital reading and `economics/rate-of-profit` write to a capital body.
const CAPITAL_AMOUNTS: [&str; 22] = [
    "capital-body/hours-worked",
    "capital-body/hours-used",
    "capital-body/hours-paid",
    "capital-body/hours-advanced",
    "capital-body/hours-attended",
    "capital-body/hours-replaced",
    "capital-body/people",
    "capital-body/workplaces",
    "capital-body/workplaces-mechanized",
    "capital-body/surplus-hours",
    "capital-body/profit-rate",
    "capital-body/composition",
    "capital-body/exploitation",
    "capital-body/jobs-replaced",
    "capital-body/profit-rate-before",
    "capital-body/composition-before",
    "capital-body/exploitation-before",
    "capital-body/jobs-replaced-before",
    "capital-body/profit-rate-first",
    "capital-body/composition-first",
    "capital-body/exploitation-first",
    "capital-body/periods-read",
];

#[cfg(test)]
#[path = "class_graph_tests.rs"]
mod tests;
