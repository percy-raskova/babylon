//! The pinned production source roster for the explicit national economy preset.
use super::{
    CatalogGeography, EconomicCatalogError, EconomicCatalogInput, SourceArtifact,
    SourceArtifactKind as Kind,
};
use crate::national_economy::NationalGamePolicy;
use babylon_kernel::clock::CampaignDuration;
use babylon_kernel::economic_identity::TradeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NationalGraph {
    OperatingSites,
    Companies,
}
impl NationalGraph {
    pub(super) fn from_compiler(compiler: &str) -> Self {
        if matches!(
            compiler,
            "national-world-v9"
                | "national-world-v10"
                | "national-world-v11"
                | "national-world-v12"
                | "national-world-v13"
                | "national-company-scale-v2"
                | "national-company-scale-v3"
                | "national-company-scale-v4"
        ) {
            Self::Companies
        } else {
            Self::OperatingSites
        }
    }
}

/// The verdict period of a national game: 260 four-week periods, 20 years, from founding. The
/// campaign then reaches its verdict and returns the world state; a later period runs only once
/// the player chooses Keep playing, and the verdict at 260 stays the verdict. Designed: the
/// Director's rulings of 2026-12-03 (ADR341 P3) and 2026-12-18 (ADR370). Only the game takes it;
/// the observer-only national economy stays continuous.
pub const NATIONAL_GAME_FINAL_PERIOD: u64 = 260;

/// Capture the committed source artifacts and Designed policy.
/// No live dataset or caller-provided Michigan defines file participates.
#[must_use]
pub fn national_catalog_input() -> EconomicCatalogInput {
    national_input(None, TradeSet::Ten, false)
}

/// The national input for these defines: the version 1 or 2 cohort table and mapping as the
/// policy's trade set names them, and the pay table for the twelve. `national_catalog_input()`
/// is this with the shipped defines.
///
/// # Errors
/// `Source(NationalGamePolicy)` for defines that do not parse.
pub fn national_catalog_input_for(
    defines: &[u8],
) -> Result<EconomicCatalogInput, EconomicCatalogError> {
    let policy = NationalGamePolicy::from_captured_bytes(defines)
        .map_err(|_| EconomicCatalogError::Source(Kind::NationalGamePolicy))?;
    let commutes = policy.grain.commutes.is_some();
    Ok(national_input(Some(defines), policy.trades, commutes))
}

/// The country a new national game plays: the rebuilt country's defines, the opening's side file, the economy
/// abroad's tables (`abroad.toml`, PER-378), the farmland (`land.toml`, ADR440), the jails and prisons
/// (`prisons.toml`, ADR450) and the setting that asks for the adjusted economy, joined a line apart, on the twelve
/// trades.
/// `national_catalog_input()` stays the shipped ten-trade world, which stored games still open as.
/// The game ends after `NATIONAL_GAME_FINAL_PERIOD`.
#[must_use]
pub fn national_game_catalog_input() -> EconomicCatalogInput {
    // `tools/postgres_national_lifecycle.sh` (`national_input_paths`) reads this block by its
    // shape too: the six `include_bytes!` rows of the game's defines, one a line. Keep it.
    let rows: &[&[u8]] = &[
        include_bytes!("../../../../../content/scenarios/national-rebuilt/defines.toml"),
        include_bytes!("../../../../../content/scenarios/national-rebuilt/opening-game.toml"),
        include_bytes!("../../../../../content/scenarios/national-rebuilt/abroad.toml"),
        include_bytes!("../../../../../content/scenarios/national-rebuilt/land.toml"),
        include_bytes!("../../../../../content/scenarios/national-rebuilt/prisons.toml"),
        include_bytes!("../../../../../content/scenarios/national-rebuilt/game.toml"),
    ];
    let mut input = national_input(Some(&rows.join(&b'\n')), TradeSet::Twelve, true);
    input.duration = CampaignDuration::Finite {
        final_period: NATIONAL_GAME_FINAL_PERIOD,
    };
    input
}

/// The game's country with mechanization on reinvestment turned on (PER-388), an experiment's input: the
/// game's defines with `mechanize_on_reinvest = true` added to their last table, `[economy_adjustment]`, and
/// the side file `mechanization.toml` after it. The game never reads the side file, so its captured input and
/// its digest stay as shipped.
///
/// # Errors
/// `Source(NationalGamePolicy)` for defines that do not parse, or a game input without them.
pub fn national_mechanized_game_catalog_input() -> Result<EconomicCatalogInput, EconomicCatalogError>
{
    let game = national_game_catalog_input();
    let mut defines = game
        .sources
        .iter()
        .find(|source| source.kind() == Kind::NationalGamePolicy)
        .ok_or(EconomicCatalogError::Source(Kind::NationalGamePolicy))?
        .bytes()
        .to_vec();
    defines.extend_from_slice(b"mechanize_on_reinvest = true\n\n");
    defines.extend_from_slice(include_bytes!(
        "../../../../../content/scenarios/national-rebuilt/mechanization.toml"
    ));
    national_catalog_input_for(&defines)
}

/// The class game: since the Director's card of 2026-12-12 07:50Z the game itself switches the class
/// hypergraph of ADR342 on (`[class_hypergraph]` closes `game.toml`), so the class game is the game. The
/// preset `national-world-classes` stays as a name for it, for the campaigns and tools that name it.
///
/// The input captures and founds: with the class layer the country's stable graph state is 111 MB, under
/// the 128 MiB of `MAX_STABLE_GRAPH_STATE_BYTES` (`the_class_game_founds`).
///
/// # Errors
/// None today; the signature is kept for its callers.
pub fn national_class_game_catalog_input() -> Result<EconomicCatalogInput, EconomicCatalogError> {
    Ok(national_game_catalog_input())
}

/// The shipped sources in the catalog's order, with the caller's defines in place of the shipped
/// ones when it gives any, and for the twelve trades the version 2 cohort table and mapping and,
/// last, the pay table; after it, where the defines keep commutes between regions, who works where.
fn national_input(
    defines: Option<&[u8]>,
    trades: TradeSet,
    commutes: bool,
) -> EconomicCatalogInput {
    // `tools/postgres_national_lifecycle.sh` (`national_input_paths`) reads this block by its
    // shape: the fifteen `include_bytes!` rows of the shipped world, one a line, between
    // `let rows` and its closing line. Keep it. (The game's five are the block above.)
    let rows: &[(Kind, &[u8])] = &[
        (Kind::GraphDeclarations, include_bytes!("../../../../../content/scenarios/national/structure.bscn")),
        (Kind::Rules, include_bytes!("../../../../../content/scenarios/national/material-cycle.bsl")),
        (Kind::NationalGamePolicy, include_bytes!("../../../../../content/scenarios/national/defines.toml")),
        (Kind::NationalCounties, include_bytes!("../../../../../src/babylon/data/reference/economy/national_county_reference_2024.csv.gz")),
        (Kind::NationalCohorts, include_bytes!("../../../../../src/babylon/data/reference/economy/national_cohort_reference_2024.csv.gz")),
        (Kind::ResidentWorkforce, include_bytes!("../../../../../src/babylon/data/reference/economy/national_resident_workforce_2024.csv.gz")),
        (Kind::NationalAges, crate::national_ages::ARTIFACT),
        (Kind::NationalHouseholds, include_bytes!("../../../../../src/babylon/data/reference/economy/national_household_reference_2024.csv.gz")),
        (Kind::NationalTransport, include_bytes!("../../../../../src/babylon/data/reference/transport/national_transport_reference_2024.json.gz")),
        (Kind::InternationalTrade, include_bytes!("../../../../../src/babylon/data/reference/economy/international_counterpart_reference_2024.csv.gz")),
        (Kind::WorldPopulation, include_bytes!("../../../../../src/babylon/data/reference/economy/world_population_reference_2024.csv.gz")),
        (Kind::CohortFunctionMapping, include_bytes!("../../../../../contracts/national_qcew_function_mapping_v1.json")),
        (Kind::CounterpartMembership, include_bytes!("../../../../../contracts/international_counterpart_membership_v1.json")),
        (Kind::PopulationScopePolicy, include_bytes!("../../../../../contracts/world_population_scope_v1.json")),
        (Kind::TransportPolicy, include_bytes!("../../../../../contracts/national_transport_policy_v1.json")),
        (Kind::TransportSourceManifest, include_bytes!("../../../../../tools/national_transport_2024_sources.json")),
    ];
    let twelve = trades == TradeSet::Twelve;
    let mut sources: Vec<SourceArtifact> = rows
        .iter()
        .map(|&(kind, shipped)| {
            let bytes = match kind {
                Kind::NationalGamePolicy => defines.unwrap_or(shipped),
                Kind::NationalCohorts if twelve => crate::national_cohorts::ARTIFACT_V2,
                Kind::CohortFunctionMapping if twelve => crate::national_cohorts::MAPPING_V2,
                _ => shipped,
            };
            SourceArtifact::capture(kind, bytes.to_vec())
        })
        .collect();
    if twelve {
        sources.push(SourceArtifact::capture(
            Kind::NationalTradePay,
            crate::national_trade_pay::ARTIFACT.to_vec(),
        ));
    }
    if commutes {
        sources.push(SourceArtifact::capture(
            Kind::NationalCommuting,
            crate::national_commuting::ARTIFACT.to_vec(),
        ));
    }
    let mut input = EconomicCatalogInput {
        scenario_id: crate::national_economy::NATIONAL_SCENARIO_ID.into(),
        preset_id: "national-world".into(),
        duration: CampaignDuration::Continuous,
        sources,
        geography: CatalogGeography::NationalCounties,
        organizer: None,
        city_pd: None,
        county_review: None,
    };
    capture_company_graph(&mut input);
    input
}

/// Exact authored composition for the playable capture, sharing the economic core.
pub(super) fn national_organizer_rules(graph: NationalGraph, roster: impl Into<Roster>) -> Vec<u8> {
    let mut rules = national_material_rules(graph, roster);
    rules.push(b'\n');
    rules.extend_from_slice(include_bytes!(
        "../../../../../content/scenarios/national/organizer-cycle.bsl"
    ));
    if graph == NationalGraph::Companies {
        rules.push(b'\n');
        rules.extend_from_slice(ORGANIZATION_LOCALS);
        rules.push(b'\n');
        rules.extend_from_slice(ORGANIZATION_COALITION);
    }
    rules
}

pub(super) fn national_city_pd_rules(graph: NationalGraph, roster: impl Into<Roster>) -> Vec<u8> {
    let mut rules = national_organizer_rules(graph, roster);
    rules.push(b'\n');
    rules.extend_from_slice(include_bytes!(
        "../../../../../content/scenarios/national/state-opponent-cycle.bsl"
    ));
    rules
}

/// The City PD's rules and the county review's session, which runs after them.
pub(super) fn national_county_review_rules(
    graph: NationalGraph,
    roster: impl Into<Roster>,
) -> Vec<u8> {
    let mut rules = national_city_pd_rules(graph, roster);
    rules.push(b'\n');
    rules.extend_from_slice(include_bytes!(
        "../../../../../content/scenarios/national/county-review-cycle.bsl"
    ));
    rules
}

pub(super) const COMPANY_STRUCTURE: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/structure-companies.bscn");
/// The company declarations with the class hypergraph's types and fields (ADR342).
pub(super) const CLASS_STRUCTURE: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/structure-companies-class.bscn");
/// The fields of the adjusted economy (PER-371): what the stop rule remembers of a workplace, on its node.
/// They are lines of a scenario form, added inside whichever company declarations the campaign uses, so the
/// two settings need no file for each pair.
const ADJUSTMENT_FIELDS: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/structure-adjustment-fields.bscn");
/// The fields of a county's homes and landlords (ADR430), added the same way where the policy writes `[homes]`,
/// which only a policy with both other settings may.
const HOMES_FIELDS: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/structure-homes-fields.bscn");
/// The fields of a county's nations (ADR480), added the same way where the policy writes `[nations]`.
const NATIONS_FIELDS: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/structure-nations-fields.bscn");
/// The fields of a county's street economy (ADR490), added the same way where the policy writes `[street]`, which only a
/// policy with homes may.
const STREET_FIELDS: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/structure-street-fields.bscn");
/// The company graph's declarations: with the class hypergraph's exactly when that setting is on, and with
/// the adjusted economy's fields exactly when that one is. `None` reads as a policy with both off.
pub(super) fn company_structure(policy: Option<&NationalGamePolicy>) -> Vec<u8> {
    let base = if policy.is_some_and(|policy| policy.class_hypergraph) {
        CLASS_STRUCTURE
    } else {
        COMPANY_STRUCTURE
    };
    if !policy.is_some_and(|policy| policy.economy_adjustment) {
        return base.to_vec();
    }
    // A declarations file is one scenario form that ends ")\n": the fields go before that last parenthesis.
    let body = base.strip_suffix(b")\n").unwrap_or(base);
    let mut text = body.to_vec();
    text.push(b'\n');
    text.extend_from_slice(ADJUSTMENT_FIELDS.trim_ascii_end());
    if policy.is_some_and(|policy| policy.homes.is_some()) {
        text.push(b'\n');
        text.extend_from_slice(HOMES_FIELDS.trim_ascii_end());
    }
    if policy.is_some_and(|policy| policy.nations.is_some()) {
        text.push(b'\n');
        text.extend_from_slice(NATIONS_FIELDS.trim_ascii_end());
    }
    if policy.is_some_and(|policy| policy.street.is_some()) {
        text.push(b'\n');
        text.extend_from_slice(STREET_FIELDS.trim_ascii_end());
    }
    text.extend_from_slice(b")\n");
    text
}
const NATIONAL_STRUCTURE: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/structure.bscn");
/// Which theory rules the national roster holds: those on the class bodies, and with them those on the regions
/// abroad, on the soil and on the jails and prisons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClassTheory {
    Left,
    /// The theory rules on the class bodies, with the rules by which a region abroad breaks away (ADR392), the
    /// soil's (ADR440), the landlords' own (ADR430), the nations' (ADR480) and those of the jails and prisons (ADR450
    /// to ADR452), each where the defines ask for it.
    Included {
        abroad: bool,
        land: bool,
        homes: bool,
        /// The rules of the street economy (ADR490).
        street: bool,
        prisons: bool,
        nations: bool,
    },
}

/// Which of the shipped rules a campaign's roster holds beside those every campaign has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Roster {
    pub(super) classes: ClassTheory,
    /// Whether companies rank their workplaces for machines (ADR421). They don't where growth out of surplus is in
    /// force (ADR463): then each business judges for itself, and a catalog that asks for both is refused.
    pub(super) ranking: bool,
}
impl Roster {
    pub(super) fn of_policy(policy: Option<&NationalGamePolicy>) -> Self {
        Self {
            classes: ClassTheory::of_policy(policy),
            ranking: policy.is_none_or(|policy| policy.growth.is_none()),
        }
    }
}
impl From<ClassTheory> for Roster {
    fn from(classes: ClassTheory) -> Self {
        Self {
            classes,
            ranking: true,
        }
    }
}
impl ClassTheory {
    pub(super) fn of_policy(policy: Option<&NationalGamePolicy>) -> Self {
        policy.map_or(Self::Left, |policy| {
            Self::Included {
                abroad: policy.abroad_politics.is_some(),
                land: policy.land.is_some(),
                homes: policy.homes.is_some(),
                street: policy.street.is_some(),
                prisons: policy.prisons.is_some(),
                nations: policy.nations.is_some(),
            }
            .beside(policy.class_hypergraph)
        })
    }

    /// These rules exactly beside the class hypergraph of ADR342, since only then the bodies stand; the soil's only
    /// beside a politics of the regions (ADR392), which the settings ask for it too (ADR440). A world without that
    /// politics may hold no region, so it has none of the regions' rules.
    pub(super) const fn beside(self, class_hypergraph: bool) -> Self {
        match self {
            Self::Included {
                abroad,
                land,
                homes,
                street,
                prisons,
                nations,
            } if class_hypergraph => Self::Included {
                abroad,
                // The regions' file declares the rounding that the soil's rule uses, and a roster declares it once.
                land: abroad && land,
                homes,
                street,
                prisons,
                nations,
            },
            _ => Self::Left,
        }
    }
}

/// The theory rules on the class bodies, in the roster exactly when the class hypergraph is on.
pub(super) const CLASS_THEORY: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/class-theory.bsl");

/// The rules by which the organization founds and dissolves its locals (ADR423), in the roster with the organizer's
/// own on the company graph, whose declarations hold their fields and ties.
pub(super) const ORGANIZATION_LOCALS: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/organization-locals.bsl");

/// The rule that keeps the organization and the partners whose agreements hold as one coalition (ADR423).
pub(super) const ORGANIZATION_COALITION: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/organization-coalition.bsl");

/// The rules by which a region abroad breaks away (ADR392), in the roster where the defines give the regions a
/// politics.
pub(super) const LABOUR_ACCESS: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/labour-access.bsl");
/// The landlords' rules (ADR430), in the roster exactly when the policy writes `[homes]`.
const HOMES_RULES: &[u8] = include_bytes!("../../../../../content/scenarios/national/homes.bsl");
/// The nationalism guard and the settler program (ADR480), in the roster exactly when the policy writes `[nations]`.
const NATIONS_RULES: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/nations.bsl");
/// The rules of the street economy (ADR490), in the roster exactly when the policy writes `[street]`.
const STREET_RULES: &[u8] = include_bytes!("../../../../../content/scenarios/national/street.bsl");

/// The rule by which farming wears the soil (ADR440), in the roster where the defines give the places land.
pub(super) const SOIL: &[u8] = include_bytes!("../../../../../content/scenarios/national/soil.bsl");

/// The rule that decides who is owed food stamps (ADR404), in the roster with the theory rules on the class bodies.
pub(super) const FOOD_STAMPS: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/food-stamps.bsl");

/// The rules of the jails and prisons (ADR450 to ADR452), in the roster where the defines hold any.
pub(super) const PRISONS: &[u8] =
    include_bytes!("../../../../../content/scenarios/national/prisons.bsl");

/// The one intrinsic that both the regions' and the prisons' rules declare. A roster declares it once.
const FLOOR: &str = "(intrinsic floor :params (real) :returns int :cost 5)\n";

/// `rules` without the declaration of [`FLOOR`], for a roster that declares it already.
fn beside_floor(rules: &[u8]) -> Vec<u8> {
    String::from_utf8_lossy(rules)
        .replacen(FLOOR, "", 1)
        .into_bytes()
}

/// The material rules: the period, the companies' ranking of their workplaces on the company graph where nothing else
/// decides who buys machines, and the theory
/// rules on the class bodies and food stamps when `classes` includes them (the class hypergraph of ADR342, declared only on the company
/// graph).
pub(super) fn national_material_rules(graph: NationalGraph, roster: impl Into<Roster>) -> Vec<u8> {
    let Roster { classes, ranking } = roster.into();
    let mut rules =
        include_bytes!("../../../../../content/scenarios/national/material-cycle.bsl").to_vec();
    if graph == NationalGraph::Companies {
        if ranking {
            rules.push(b'\n');
            rules.extend_from_slice(include_bytes!(
                "../../../../../content/scenarios/national/company-portfolio.bsl"
            ));
        }
        if let ClassTheory::Included {
            abroad,
            land,
            homes,
            nations,
            street,
            prisons,
        } = classes
        {
            let prison_rules = if abroad {
                beside_floor(PRISONS)
            } else {
                PRISONS.to_vec()
            };
            let parts = [
                (true, CLASS_THEORY),
                (true, FOOD_STAMPS),
                (abroad, LABOUR_ACCESS),
                (land, SOIL),
                (homes, HOMES_RULES),
                (street, STREET_RULES),
                (prisons, &prison_rules),
                (nations, NATIONS_RULES),
            ];
            for (_, part) in parts.iter().filter(|(asked, _)| *asked) {
                rules.push(b'\n');
                rules.extend_from_slice(part);
            }
        }
    }
    rules
}

/// When a new national input opts into companies, couple its unchanged base graph
/// sources to the matching v8 declarations and rules. Reopening verifies canonical bytes.
pub(super) fn capture_company_graph(input: &mut EconomicCatalogInput) {
    if input.organizer.is_some() || input.city_pd.is_some() || input.county_review.is_some() {
        return;
    }
    let matches = |kind, expected: &[u8]| {
        input
            .sources
            .iter()
            .any(|r| r.kind() == kind && r.bytes() == expected)
    };
    // The settings live in the policy; an unreadable policy is refused at admission.
    let policy = input
        .sources
        .iter()
        .find(|r| r.kind() == Kind::NationalGamePolicy)
        .and_then(|r| NationalGamePolicy::from_captured_bytes(r.bytes()).ok());
    if matches(Kind::GraphDeclarations, NATIONAL_STRUCTURE)
        && matches(
            Kind::Rules,
            &national_material_rules(NationalGraph::OperatingSites, ClassTheory::Left),
        )
    {
        for source in &mut input.sources {
            match source.kind() {
                Kind::GraphDeclarations => {
                    *source = SourceArtifact::capture(
                        Kind::GraphDeclarations,
                        company_structure(policy.as_ref()),
                    );
                }
                Kind::Rules => {
                    *source = SourceArtifact::capture(
                        Kind::Rules,
                        national_material_rules(
                            NationalGraph::Companies,
                            Roster::of_policy(policy.as_ref()),
                        ),
                    );
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// `tools/postgres_national_lifecycle.sh` (`national_input_paths`) reads this file by its
    /// shape: every block from a line that opens `let rows` as a borrowed array, at the indentation
    /// of a function's body, to that block's closing line, and in it one path for each
    /// `include_bytes!` row. It expects 21: the fifteen of the shipped world and the six
    /// of the game's defines. Python tests of the PostgreSQL lane check the
    /// tool; this test lets a Rust gate see a change of the shape first.
    #[test]
    fn the_release_tool_can_read_the_national_rows() {
        let opens = |line: &str| line.starts_with("    let rows: ") && line.contains(" = &[");
        let mut inside = false;
        let mut rows = 0_usize;
        for line in include_str!("preset.rs").lines() {
            if inside && line.starts_with("    ];") {
                inside = false;
            } else if inside {
                rows += usize::from(line.contains("include_bytes!(\""));
            } else {
                inside = opens(line);
            }
        }
        assert_eq!(rows, 21, "the rows that `national_input_paths` reads");
    }
}
